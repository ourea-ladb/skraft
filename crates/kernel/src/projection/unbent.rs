//! A bent sheet seen as it was before it was bent (docs/model/projection.md#bent-sheets): its faces
//! laid flat by its mesh, each at its depth in the sheet, the holes drilled square to it by their
//! exact circles. What is read on them is then as on any flat part, but for the walls that lean once
//! laid flat ([`Leaning`]).

use std::collections::{BTreeMap, HashMap};
use std::f64::consts::{PI, TAU};
use std::rc::Rc;

use glam::{DAffine3, DVec2, DVec3};
use solidcore_record::brep::Surface;
use solidcore_record::{Loop2, Region2, Seg2};

use super::curved::straight_cone;
use super::flat::at;
use super::read::{Face, Seen, err, round_holes, unclosed, undercut};
use super::slanted::Height;
use super::tiling::{Tiling, area, covers, facets};
use super::{Border, CrossBore, STEEP, loop_points, polygon};
use crate::bent::{Place, Section};
use crate::clip::{self, Fill, Path, Paths};
use crate::profile::Side;
use crate::snaps::plane_of;
use crate::{Quality, Result, Solid};

/// The mesh read: a chord of a fortieth of a millimetre.
const TIER: u8 = 2;
/// Places nearer than this along one axis are one (mm): the mesh is in single precision.
const NEAR: f64 = 1e-3;
/// A face whose depth changes by less is a floor (mm): a groove milled flat across a bend.
const FLOOR: f64 = 0.5;
/// A face covering less than this share of its own area, laid flat, is a wall: square to the sheet
/// before or after the bend.
const WALL: f64 = 0.2;
/// How far from square to the sheet a hole may be drilled: the cosine (2.5°).
const SQUARE: f64 = 0.999;
/// A wall whose two edges stand farther apart, laid flat, leans (mm).
const LEANS: f64 = 0.5;
/// What is hidden under the side seen is an undercut from this width (mm): laid flat, a hole's
/// bottom is some tenths wider than its mouth.
const OVERHANG: f64 = 1.0;
/// How near a border runs along a wall (mm).
const ALONG: f64 = 0.05;
/// The share of its border a machining has along leaning walls to be askew: more than a corner.
const ASKEW: f64 = 0.1;
/// A round hole leaning more to the sheet than square to it runs in it (the cosine).
const IN_SHEET: f64 = 0.5;
/// Pieces smaller than this (mm²) are where two borders did not quite meet.
const CRUMB: f64 = 0.05;

/// A hole drilled square to the sheet, laid flat.
struct Drilled {
    centre: DVec2,
    radius: f64,
    /// Its walls, by their rank in the solid.
    faces: Vec<u32>,
}

/// The walls of a sheet laid flat that lean: what was cut straight in it, bent.
#[derive(Default)]
pub(super) struct Leaning {
    /// What each covers, narrow.
    walls: Paths,
    /// The mitres turned away from the view: they lean at the outline only.
    mitres: Paths,
}

impl Leaning {
    /// Does a machining of this trace stand between such walls?
    pub fn walls(&self, trace: &[Region2]) -> bool {
        if self.walls.is_empty() {
            return false;
        }
        let (mut round, mut leaning) = (0.0, 0.0);
        for (a, b) in trace.iter().flat_map(Region2::loops).flat_map(chords) {
            round += a.distance(b);
            if along(&self.walls, a.midpoint(b)) {
                leaning += a.distance(b);
            }
        }
        leaning > ASKEW * round
    }

    /// The outline's borders where they lean or not; none when none does.
    pub fn borders(&self, outline: &[Region2]) -> Vec<Border> {
        let all: Paths = self.walls.iter().chain(&self.mitres).cloned().collect();
        let mut out: Vec<Border> = Vec::new();
        for l in outline.iter().flat_map(Region2::loops).filter(|_| !all.is_empty()) {
            let mut last: Option<bool> = None;
            for (a, b) in chords(l) {
                let askew = along(&all, a.midpoint(b));
                match out.last_mut() {
                    Some(border) if last == Some(askew) => border.points.push(b),
                    _ => out.push(Border { points: vec![a, b], askew }),
                }
                last = Some(askew);
            }
        }
        if out.iter().any(|b| b.askew) { out } else { vec![] }
    }
}

fn chords(l: &Loop2) -> Vec<(DVec2, DVec2)> {
    let points = loop_points(l, ALONG);
    (0..points.len()).map(|i| (points[i], points[(i + 1) % points.len()])).collect()
}

/// Is `p` on one of `walls`, or at its edge?
fn along(walls: &Paths, p: DVec2) -> bool {
    let near = |w: &Path| (0..w.len()).any(|i| Side::Line { a: w[i].into(), b: w[(i + 1) % w.len()].into() }.distance(p) < ALONG);
    covers(walls, p) || walls.iter().any(near)
}

impl Drilled {
    fn circle(&self, sweep: f64) -> Loop2 {
        Loop2 { segs: vec![Seg2::Arc { center: at(self.centre), radius: self.radius, start: 0.0, sweep }] }
    }

    /// Is `path` its border, a little out of round as the bend leaves it?
    fn goes_round(&self, path: &Path) -> bool {
        let near = 0.15 * self.radius + 0.05;
        path.iter().all(|q| (DVec2::from(*q).distance(self.centre) - self.radius).abs() < near)
            && clip::area(path).abs() > 0.5 * PI * self.radius * self.radius
    }
}

/// A face laid flat.
#[derive(Default)]
struct Laid {
    triangles: Vec<[DVec3; 3]>,
    /// Its area before.
    area: f64,
    up: f64,
    down: f64,
    lo: f64,
    hi: f64,
    /// Its area seen from the sheet's sides.
    upright: f64,
}

impl Laid {
    /// Does it cover next to nothing?
    fn is_wall(&self) -> bool {
        self.up.max(self.down) <= WALL * self.area
    }

    /// How far apart its two edges stand, seen flat.
    fn lean(&self) -> f64 {
        if self.upright > 0.0 { (self.up + self.down) * (self.hi - self.lo) / self.upright } else { 0.0 }
    }
}

/// How the sheet lies on the view: along X and Y, and up.
struct View {
    length_along_bend: bool,
    /// The way of X and of Y along the sheet.
    turn: DVec2,
    outer_up: bool,
    thickness: f64,
}

impl View {
    fn flat(&self, p: &Place) -> DVec3 {
        let xy = if self.length_along_bend { DVec2::new(p.along, p.at) } else { DVec2::new(p.at, p.along) };
        (xy * self.turn).extend(if self.outer_up { -p.depth } else { p.depth - self.thickness })
    }
}

fn no_place() -> crate::Error {
    err("a bent sheet that cannot be laid flat")
}

/// The first of `ways` that `v` leans along, and which way: 1 along it.
fn way(v: DVec3, ways: [DVec3; 3]) -> f64 {
    let least = 0.05 * v.length();
    ways.iter().map(|w| v.dot(*w)).find(|d| d.abs() > least).map_or(1.0, f64::signum)
}

/// What is seen of the bent sheet `solid` laid flat, from the Z of `frame`: the side the most turned to
/// it, or for one standing on its edge to its Y, then its X.
pub(super) fn seen(solid: &Solid, frame: &DAffine3) -> Result<Seen> {
    let mesh = solid.display_at(Quality::Tier(TIER))?.mesh;
    let skins = mesh.skins().ok_or_else(no_place)?;
    let section = mesh.section(&skins).ok_or_else(no_place)?;
    // Its mesh's box: the exact one takes a second on a sheet cut all over.
    let corners = mesh.positions.iter().map(|p| DVec3::from_array(p.map(f64::from)));
    let (lo, hi) = corners.fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| (lo.min(p), hi.max(p)));

    let mut outward = DVec3::ZERO;
    for (t, f) in mesh.tri_face.iter().enumerate() {
        if skins.side.get(f) == Some(&true) {
            let [(a, _), (b, _), (c, _)] = mesh.corners(t);
            outward += (b - a).cross(c - a);
        }
    }
    let [x, y, z] = [frame.matrix3.x_axis, frame.matrix3.y_axis, frame.matrix3.z_axis];
    let outer_up = way(outward, [z, y, x * z.element_sum().signum()]) > 0.0;
    let length_along_bend = crate::Flat { axis: section.axis, developed: 0.0, along: 0.0 }.length_along_bend((hi - lo).to_array());

    // Every point once: what two faces share goes to one place.
    let mut places: HashMap<[u32; 3], Option<Place>> = HashMap::new();
    let mut corners: Vec<[[u32; 3]; 3]> = Vec::with_capacity(mesh.tri_face.len());
    for t in mesh.indices.chunks_exact(3) {
        corners.push([t[0], t[1], t[2]].map(|i| {
            let p = mesh.positions[i as usize];
            let key = p.map(|v| (v + 0.0).to_bits());
            places.entry(key).or_insert_with(|| section.place(DVec3::from_array(p.map(f64::from))));
            key
        }));
    }
    if places.values().any(Option::is_none) {
        return Err(no_place());
    }
    let mut places: HashMap<[u32; 3], Place> = places.into_iter().filter_map(|(k, p)| Some((k, p?))).collect();
    gather(&mut places, |p| &mut p.at);
    gather(&mut places, |p| &mut p.along);

    // X the way the part's length goes; Y for the side seen not to be mirrored.
    let mut view = View { length_along_bend, turn: DVec2::ONE, outer_up, thickness: section.thickness };
    let axes = [x, DVec3::X, DVec3::Y];
    let along = way(section.axis, [x, DVec3::Y, DVec3::Z]);
    let developed = way(chord(&section, places.values()), axes);
    view.turn.x = if length_along_bend { along } else { developed };
    let top = |f: &u32| skins.side.get(f) == Some(&outer_up);
    let facing: f64 =
        (corners.iter().zip(&mesh.tri_face).filter(|(_, f)| top(f))).map(|(t, _)| flat_area(&t.map(|k| view.flat(&places[&k])))).sum();
    view.turn.y = facing.signum();

    let mut faces: BTreeMap<u32, Laid> = BTreeMap::new();
    for (i, (t, f)) in corners.iter().zip(&mesh.tri_face).enumerate() {
        let laid = faces.entry(*f).or_insert_with(|| Laid { lo: f64::INFINITY, hi: f64::NEG_INFINITY, ..Laid::default() });
        let [(a, _), (b, _), (c, _)] = mesh.corners(i);
        laid.area += (b - a).cross(c - a).length() / 2.0;
        let t = t.map(|k| view.flat(&places[&k]));
        let flat = flat_area(&t);
        if flat > 0.0 {
            laid.up += flat
        } else {
            laid.down -= flat
        }
        laid.upright += (t[1] - t[0]).cross(t[2] - t[0]).truncate().length() / 2.0;
        for p in t {
            (laid.lo, laid.hi) = (laid.lo.min(p.z), laid.hi.max(p.z));
        }
        laid.triangles.push(t);
    }

    let covered = cover(faces.values().flat_map(|l| &l.triangles));
    let drilled = drilled(solid, &section, &view, mesh.origin);
    let under = cover(faces.values().flat_map(|l| &l.triangles).filter(|t| flat_area(t) < 0.0));
    let (cross_bores, in_sheet, untold) = in_the_sheet(solid, &section, &view, mesh.origin)?;
    // Before a bend, a hole through is as wide on both sides.
    let through = drilled.iter().filter(|d| !covers(&covered, d.centre)).map(|d| facets(&d.circle(TAU)));
    let under = clip::difference(Fill::NonZero, &under, &through.collect());
    // What is cut in the side seen, the deepest first; that side is all the rest.
    let mut cuts: Vec<(&Laid, Height)> = (faces.iter())
        .filter(|(f, l)| !skins.side.contains_key(f) && !in_sheet.contains(f) && l.up > l.down && !l.is_wall())
        .map(|(f, l)| {
            // Flat, a hole's bottom is no more at one depth in the sheet: it has its middle's.
            let bottom = || {
                let planar = plane_of(&solid.record().faces[*f as usize].surface).is_some();
                let own =
                    drilled.iter().find(|d| planar && cover(l.triangles.iter()).iter().any(|p| clip::is_positive(p) && d.goes_round(p)))?;
                let off = |p: &DVec3| (p.truncate() - own.centre).dot(if length_along_bend { DVec2::Y } else { DVec2::X }).abs();
                l.triangles.iter().flatten().min_by(|a, b| off(a).total_cmp(&off(b))).map(|p| p.z)
            };
            let floor = bottom().or_else(|| (l.hi - l.lo <= FLOOR).then(|| l.lo.midpoint(l.hi)));
            let round = || Height::Round(Rc::new(l.triangles.clone()));
            (l, floor.map_or_else(round, |z| Height::Flat((z / NEAR).round() * NEAR)))
        })
        .collect();
    cuts.sort_by(|a, b| a.0.lo.total_cmp(&b.0.lo));
    let mut leaning = Leaning::default();
    for (f, l) in &faces {
        let apart = skins.side.contains_key(f) || in_sheet.contains(f) || drilled.iter().any(|d| d.faces.contains(f));
        if !apart && l.up.max(l.down) < STEEP * l.area && l.lean() > LEANS {
            leaning.walls.extend(cover(l.triangles.iter()));
        } else if !apart && l.down > l.up && !l.is_wall() && l.hi - l.lo > FLOOR {
            leaning.mitres.extend(cover(l.triangles.iter()));
        }
    }
    // What stands under the side seen is hidden, as in a flat part.
    let over = cover(faces.iter().filter(|(f, _)| top(f)).flat_map(|(_, l)| &l.triangles));
    let mut undercuts = Vec::new();
    let mut out: Vec<Face> = Vec::new();
    let mut taken = Paths::new();
    for (l, height) in cuts {
        let own = cover(l.triangles.iter());
        let hidden = undercut(&clip::intersection(Fill::NonZero, &own, &over), &height, 0.0, OVERHANG);
        let own = if hidden.is_empty() && !height.is_wall() { own } else { clip::difference(Fill::NonZero, &own, &over) };
        undercuts.extend(hidden);
        let left = whole(clip::difference(Fill::NonZero, &own, &taken));
        taken = clip::union(Fill::NonZero, &taken.iter().chain(&own).cloned().collect());
        out.extend(regions(&left, &drilled)?.into_iter().map(|region| Face { region, height: height.clone() }));
    }
    let side = whole(clip::difference(Fill::NonZero, &covered, &taken));
    let mut faces: Vec<Face> = regions(&side, &drilled)?.into_iter().map(|region| Face { region, height: Height::Flat(0.0) }).collect();
    out.sort_by(|a, b| b.height.is_flat().cmp(&a.height.is_flat()).then(b.height_or_low().total_cmp(&a.height_or_low())));
    faces.extend(out);
    if faces.is_empty() {
        return Err(no_place());
    }
    Ok(Seen { top: 0.0, bottom: -section.thickness, faces, under, other: untold, hidden: 0.0, undercuts, cross_bores, leaning })
}

impl Face {
    fn height_or_low(&self) -> f64 {
        if let Height::Flat(at) = self.height { at } else { f64::NEG_INFINITY }
    }
}

/// From one end of the sheet to the other, as it stands bent.
fn chord<'a>(section: &Section, places: impl Iterator<Item = &'a Place>) -> DVec3 {
    // The way it develops at each place, about which its normal turns.
    let middle = section.across[0].midpoint(section.across[1]);
    let nearest = places.min_by(|a, b| (a.at - middle).abs().total_cmp(&(b.at - middle).abs()));
    nearest.map_or(DVec3::X, |p| section.onward(p))
}

fn flat_area(t: &[DVec3; 3]) -> f64 {
    (t[1] - t[0]).truncate().perp_dot((t[2] - t[0]).truncate()) / 2.0
}

/// What the triangles cover, whichever way they are turned.
fn cover<'a>(triangles: impl Iterator<Item = &'a [DVec3; 3]>) -> Paths {
    let turned = triangles.filter_map(|t| {
        let flat = flat_area(t);
        let path: Path = if flat > 0.0 { t.map(|p| [p.x, p.y]).to_vec() } else { [t[0], t[2], t[1]].map(|p| [p.x, p.y]).to_vec() };
        (flat != 0.0).then_some(path)
    });
    clip::union(Fill::NonZero, &turned.collect())
}

/// The loops worth keeping.
fn whole(paths: Paths) -> Paths {
    paths.into_iter().filter(|p| clip::area(p).abs() > CRUMB).collect()
}

/// The paths as regions, a loop round a hole drilled being its circle.
fn regions(paths: &Paths, drilled: &[Drilled]) -> Result<Vec<Region2>> {
    if paths.is_empty() || area(paths) <= CRUMB {
        return Ok(vec![]);
    }
    let of = |p: &Path| match drilled.iter().find(|d| d.goes_round(p)) {
        Some(d) => d.circle(if clip::is_positive(p) { TAU } else { -TAU }),
        None => polygon(&p.iter().map(|q| (*q).into()).collect::<Vec<DVec2>>()),
    };
    Tiling::sorted(paths.iter().map(of).collect()).ok_or_else(unclosed)
}

/// The holes drilled square to the sheet, by their walls.
fn drilled(solid: &Solid, section: &Section, view: &View, origin: DVec3) -> Vec<Drilled> {
    let mut out: Vec<Drilled> = Vec::new();
    for (rank, f) in solid.record().faces.iter().enumerate() {
        let straight = straight_cone(&f.surface);
        let Some(Surface::Cylinder { frame, radius }) = Some(straight.as_ref().unwrap_or(&f.surface)) else { continue };
        let axis = DVec3::from(frame.x_axis).cross(DVec3::from(frame.y_axis)).normalize_or_zero();
        // Where its axis meets the sheet.
        let from = DVec3::from(frame.origin) - origin;
        let Some(place) = section.met(from, axis) else { continue };
        if place.normal.dot(axis).abs() < SQUARE {
            continue;
        }
        let centre = view.flat(&place).truncate();
        match out.iter_mut().find(|d| d.centre.distance(centre) < NEAR && (d.radius - radius).abs() < NEAR) {
            Some(d) => d.faces.push(rank as u32),
            None => out.push(Drilled { centre, radius: *radius, faces: vec![rank as u32] }),
        }
    }
    out
}

/// The round holes running in the sheet (a dowel's in its edge) laid flat, straight from one end to
/// the other, their faces, and those of the holes that could not be placed.
fn in_the_sheet(solid: &Solid, section: &Section, view: &View, origin: DVec3) -> Result<(Vec<CrossBore>, Vec<u32>, Vec<u32>)> {
    let (mut out, mut all, mut untold) = (Vec::new(), Vec::new(), Vec::new());
    for (bore, faces) in round_holes(solid)? {
        let axis = bore.axis.normalize_or_zero();
        let from = bore.from - origin;
        let faces = faces.into_iter().map(|f| f as u32);
        let ends = [from, from + axis * bore.length].map(|p| section.place(p));
        // Its middle tells which way it runs: an end may stand off the sheet.
        let Some(middle) = section.place(from + axis * (0.5 * bore.length)) else { continue };
        if middle.normal.dot(axis).abs() > IN_SHEET {
            continue;
        }
        if let [Some(a), Some(b)] = &ends {
            let (a, b) = (view.flat(a), view.flat(b));
            out.push(CrossBore { from: a, axis: (b - a).normalize_or_zero(), radius: bore.radius, length: a.distance(b) });
            all.extend(faces);
        } else {
            untold.extend(faces.clone());
            all.extend(faces);
        }
    }
    Ok((out, all, untold))
}

/// Gives the values nearer than [`NEAR`] to one another their mean.
fn gather(places: &mut HashMap<[u32; 3], Place>, value: impl Fn(&mut Place) -> &mut f64) {
    let mut all: Vec<&mut f64> = places.values_mut().map(value).collect();
    all.sort_by(|a, b| a.total_cmp(b));
    let mut i = 0;
    while i < all.len() {
        let first = *all[i];
        let n = all[i..].iter().take_while(|v| ***v - first < NEAR).count();
        let mean = all[i..i + n].iter().map(|v| **v).sum::<f64>() / n as f64;
        all[i..i + n].iter_mut().for_each(|v| **v = mean);
        i += n;
    }
}
