//! Reads a solid's faces across a view as regions, and what is seen of them.

use std::borrow::Cow;
use std::collections::HashMap;

use glam::{DAffine3, DVec2, DVec3};
use solidcore_ops::body::Body;
use solidcore_ops::boolean::BooleanOp;
use solidcore_ops::prism::{RegionPlace, parallel_faces, planar_regions_boolean, region_place, segment_point};
use solidcore_record::{Plane, Region2, Seg2, Vec3};

use super::curved::{curved, straight_cone};
use super::flat::{at, side, v};
use super::machinings::{Depth, Filled, Tool, machinings, stop};
use super::slanted::{Height, LEAN, Laying, slanted};
use super::tiling::{Cover, Tiling, area, bounds, covers, facets, inside, polygons, slack};
use super::unbent::Leaning;
use super::{Cone, CrossBore, Level, Missed, Projection, ProjectionTask, Round, Shaped, Slope};
use crate::clip::{self, Paths};
use crate::engine::guarded;
use crate::profile::Side;
use crate::{Error, Result, Solid};

const CALL: &str = "projection";
/// Levels nearer than this are one (mm).
pub(super) const LEVEL: f64 = 1e-5;
/// How near a mesh's heights are (mm).
const ROUGH: f64 = 1e-3;
/// Hidden faces of less than this in all are none (mm²).
const HIDDEN: f64 = 0.01;
/// A hidden place narrower is two borders that do not quite meet (mm).
const THIN: f64 = 0.1;

pub(super) fn err(message: impl std::fmt::Display) -> Error {
    Error::Kernel { call: CALL.into(), message: message.to_string() }
}

pub(super) fn unclosed() -> Error {
    err("a border does not close")
}

pub(super) fn v3(a: DVec3) -> Vec3 {
    Vec3 { x: a.x, y: a.y, z: a.z }
}

/// A planar face's region laid on the view, and how high it is.
pub(super) struct Face {
    pub region: Region2,
    pub height: Height,
}

/// What is seen of a solid along the Z of a frame.
pub(super) struct Seen {
    pub top: f64,
    pub bottom: f64,
    /// The flat ones first, the highest first, then the slanted.
    pub faces: Vec<Face>,
    /// The faces turned away, those hidden from below with them.
    pub under: Paths,
    /// Faces not along the view that could not be laid on it, the cross bores' apart.
    pub other: Vec<u32>,
    pub hidden: f64,
    /// The faces hidden, where they are.
    pub undercuts: Vec<Shaped>,
    pub cross_bores: Vec<CrossBore>,
    /// The walls that lean, of a sheet laid flat.
    pub leaning: Leaning,
}

/// The plane a frame's view is laid on.
pub(super) fn view(frame: &DAffine3) -> Plane {
    Plane { origin: v3(frame.translation), x: v3(frame.matrix3.x_axis), y: v3(frame.matrix3.y_axis) }
}

pub(super) fn seen(solid: &Solid, frame: &DAffine3) -> Result<Seen> {
    if frame.matrix3.determinant() < 0.0 {
        // The solid stands mirrored: its twin, seen from a frame no longer so.
        return seen(&solid.transformed(&crate::MIRROR)?, &(crate::MIRROR * *frame));
    }
    let (body, _) = Body::from_record(solid.record(), true).map_err(err)?;
    let read = parallel_faces(&body, &view(frame)).map_err(err)?;
    let mut top = read.faces.iter().filter(|f| f.up).map(|f| f.level).fold(f64::NEG_INFINITY, f64::max);
    let mut bottom = read.faces.iter().filter(|f| !f.up).map(|f| f.level).fold(f64::INFINITY, f64::min);
    if read.other > 0 {
        // A slanted or curved face may stand past the flat ones.
        let (lo, hi) = solid.bounds_in(frame)?;
        if hi.z > top + LEVEL {
            top = hi.z;
        }
        if lo.z < bottom - LEVEL {
            bottom = lo.z;
        }
    }
    let (mut faces, mut under) = (Vec::new(), Paths::new());
    let mut add = |up: bool, region: Region2, height: Height| {
        if up {
            faces.push(Face { region, height });
        } else {
            under.extend(polygons([&region]));
        }
    };
    for f in read.faces {
        f.regions.into_iter().for_each(|r| add(f.up, r, Height::Flat(f.level)));
    }
    let (cross_bores, theirs) = cross_bores(solid, frame)?;
    let mut other = Vec::new();
    if read.other > 0 {
        let slanted = slanted(solid, frame);
        let total = slanted.all.len();
        other = slanted.empty;
        for (up, region, height) in slanted.straight {
            add(up, region, height);
        }
        for normal in slanted.directions {
            let laying = Laying::new(frame, normal);
            let Ok(read) = parallel_faces(&body, &laying.plane) else {
                // An edge the kernel cannot read exactly.
                other.extend(slanted.all.iter().filter(|(_, n)| n.dot(normal) >= 1.0 - LEAN).map(|f| f.0));
                continue;
            };
            for f in read.faces {
                for r in &f.regions {
                    let (region, height) = laying.lay(r, f.level);
                    add(f.up, region, height);
                }
            }
        }
        if read.other > total {
            let curved = curved(solid, frame, &theirs)?;
            other.extend(curved.left);
            for (up, regions, height) in curved.faces {
                regions.into_iter().for_each(|r| add(up, r, height.clone()));
            }
        }
    }
    if faces.is_empty() {
        return Err(err("no face to project turned to the view"));
    }
    let level = |f: &Face| if let Height::Flat(at) = &f.height { *at } else { f64::NEG_INFINITY };
    faces.sort_by(|a, b| level(b).total_cmp(&level(a)));
    let (faces, hidden, undercuts) = uncovered(faces, top)?;
    Ok(Seen { top, bottom, faces, under, other, hidden, undercuts, cross_bores, leaning: Leaning::default() })
}

/// The faces less what lies under a higher one, and the area hidden so, with where. Decided on polygons; only
/// the regions really under another are cut, exactly.
fn uncovered(faces: Vec<Face>, top: f64) -> Result<(Vec<Face>, f64, Vec<Shaped>)> {
    let paths: Vec<Paths> = faces.iter().map(|f| polygons([&f.region])).collect();
    let all: Paths = paths.iter().flatten().cloned().collect();
    if area(&all) - area(&clip::union(clip::Fill::NonZero, &all)) < HIDDEN {
        return Ok((faces, 0.0, vec![]));
    }
    let boxes: Vec<_> = paths.iter().map(bounds).collect();
    let mut over: Vec<Vec<usize>> = vec![Vec::new(); faces.len()];
    for i in 0..faces.len() {
        for j in 0..i {
            let apart = boxes[j].0.cmpge(boxes[i].1).any() || boxes[j].1.cmple(boxes[i].0).any();
            if apart {
                continue;
            }
            let common = clip::intersection(clip::Fill::NonZero, &paths[i], &paths[j]);
            if area(&common) <= slack(&paths[i]).min(slack(&paths[j])) {
                continue;
            }
            // A solid's faces do not cross: the one higher at a point is so over all they share.
            let Some(p) = inside(&common) else { continue };
            if faces[j].height.over(p) >= faces[i].height.over(p) {
                over[i].push(j);
            } else {
                over[j].push(i);
            }
        }
    }
    let (mut out, mut hidden, mut undercuts) = (Vec::new(), 0.0, Vec::new());
    for (i, face) in faces.iter().enumerate() {
        if over[i].is_empty() {
            out.push(Face { region: face.region.clone(), height: face.height.clone() });
            continue;
        }
        let above: Paths = over[i].iter().flat_map(|&j| paths[j].iter().cloned()).collect();
        undercuts.extend(undercut(&clip::intersection(clip::Fill::NonZero, &paths[i], &above), &face.height, top, THIN));
        let over: Vec<Region2> = over[i].iter().map(|&j| faces[j].region.clone()).collect();
        let left = less(&face.region, &over)?;
        hidden += area(&paths[i]) - area(&polygons(&left));
        out.extend(left.into_iter().filter(|r| area(&polygons([r])) > HIDDEN).map(|region| Face { region, height: face.height.clone() }));
    }
    Ok((out, hidden, undercuts))
}

/// The pieces `hidden` of a face at `height`, those not `wide` (mm) left out; none of a
/// wall: it is of the place it goes round, made from another side.
pub(super) fn undercut(hidden: &Paths, height: &Height, top: f64, wide: f64) -> Vec<Shaped> {
    if height.is_wall() {
        return vec![];
    }
    let round = |p: &clip::Path| (0..p.len()).map(|i| DVec2::from(p[i]).distance(p[(i + 1) % p.len()].into())).sum::<f64>();
    // A ring as thin is one: its hole counted with it.
    let (outer, holes): (Vec<&clip::Path>, Vec<&clip::Path>) = hidden.iter().partition(|p| clip::is_positive(p));
    let mut kept = Vec::new();
    for p in outer {
        let own = vec![p.clone()];
        let within: Vec<&clip::Path> = holes.iter().copied().filter(|h| h.first().is_some_and(|q| covers(&own, (*q).into()))).collect();
        let all = || std::iter::once(p).chain(within.iter().copied());
        if 2.0 * all().map(clip::area).sum::<f64>() > wide * all().map(round).sum::<f64>() {
            kept.extend(all());
        }
    }
    let loops = kept.into_iter().map(|p| super::polygon(&p.iter().map(|q| (*q).into()).collect::<Vec<DVec2>>()));
    let regions = Tiling::sorted(loops.collect()).unwrap_or_default();
    let depths = |r: &Region2| match height {
        Height::Round(mesh) => heights(mesh).map(|z| top - z),
        Height::Flat(at) => [top - at; 2],
        _ => facets(&r.outer)
            .into_iter()
            .map(|p| top - height.over(p.into()))
            .fold([f64::INFINITY, 0.0], |[lo, hi], d| [lo.min(d), hi.max(d)]),
    };
    let sorted = |[a, b]: [f64; 2]| [a.min(b).max(0.0), a.max(b)];
    regions.into_iter().map(|region| Shaped { depths: sorted(depths(&region)), region, tip: false, steep: false }).collect()
}

/// The region less the others.
fn less(region: &Region2, others: &[Region2]) -> Result<Vec<Region2>> {
    combined(std::slice::from_ref(region), others, BooleanOp::Subtract)
}

/// The regions less the others, or what they share: exactly by SolidCore, but by polygons (to
/// their grid, a nanometre) when all is straight.
pub(super) fn combined(regions: &[Region2], others: &[Region2], op: BooleanOp) -> Result<Vec<Region2>> {
    let straight = |r: &Region2| r.loops().flat_map(|l| &l.segs).all(|s| matches!(s, Seg2::Line { .. }));
    if !regions.iter().chain(others).all(straight) {
        return planar_regions_boolean(regions, others, op, 1e-6).map_err(err);
    }
    let (a, b) = (polygons(regions), polygons(others));
    let left = match op {
        BooleanOp::Intersect => clip::intersection(clip::Fill::NonZero, &a, &b),
        BooleanOp::Subtract => clip::difference(clip::Fill::NonZero, &a, &b),
        _ => return planar_regions_boolean(regions, others, op, 1e-6).map_err(err),
    };
    if left.is_empty() {
        return Ok(vec![]);
    }
    let loops = left.iter().map(|p| {
        let p: Vec<DVec2> = p.iter().map(|q| (*q).into()).collect();
        super::polygon(&p)
    });
    Tiling::sorted(loops.collect()).ok_or_else(unclosed)
}

/// A machining body along the view, by its pieces; none when it is not read. Only a plain
/// prism's tell what a tool runs over ([`Tool::prism`]).
fn tool(rank: u32, solid: &Solid, placed: &DAffine3, frame: &DAffine3) -> Result<Option<Vec<Tool>>> {
    let turned;
    // A mirrored placement is no frame: the body itself is mirrored.
    let (solid, frame) = if placed.matrix3.determinant() > 0.0 {
        (solid, placed.inverse() * *frame)
    } else {
        turned = solid.transformed(placed)?;
        (&turned, *frame)
    };
    // One without a flat face turned to the view, or not read, leaves no trace of its own.
    let Ok(s) = seen(solid, &frame) else { return Ok(None) };
    if !s.other.is_empty() {
        return Ok(None);
    }
    let prism = s.hidden <= 0.0 && s.faces.iter().all(|f| f.height.is_flat());
    let regions: Vec<Region2> = s.faces.into_iter().map(|f| f.region).collect();
    let tiling = Tiling::new(&regions);
    let Some(cover) = tiling.cover(&vec![true; tiling.regions]) else { return Ok(None) };
    let piece = |c: Cover| Tool { rank, top: s.top, bottom: s.bottom, footprint: c.region, limited: false, prism };
    Ok(Some(cover.into_iter().map(piece).collect()))
}

impl Solid {
    /// This solid seen flat, and its machinings (docs/model/projection.md); `tools`, the task's
    /// bodies, in its order ([`ProjectionTask::bodies`]).
    ///
    /// # Errors
    /// A solid without a planar face turned to the view, or one the kernel cannot read.
    pub fn project(&self, task: &ProjectionTask, tools: &[&Solid]) -> Result<Projection> {
        guarded(CALL, || {
            let unbent;
            let (s, task, tools) = if task.laid_flat {
                unbent = ProjectionTask { tools: vec![], limited: vec![], blank: None, ..task.clone() };
                (super::unbent::seen(self, &task.frame)?, &unbent, &[][..])
            } else {
                (seen(self, &task.frame)?, task, tools)
            };
            let mut regions: Vec<Region2> = s.faces.iter().map(|f| f.region.clone()).collect();
            let mut tiling = Tiling::new(&regions);
            let mut holes = tiling.fill_holes().ok_or_else(unclosed)?;
            // The machining bodies, and are they all read?
            let read_bodies = || -> Result<(Vec<Tool>, bool)> {
                let (mut out, mut read) = (Vec::new(), true);
                for ((_, placed), (rank, solid)) in task.tools.iter().zip(tools.iter().enumerate()) {
                    let limited = task.limited.contains(&(rank as u32));
                    let pieces = tool(rank as u32, solid, placed, &task.frame)?;
                    read &= pieces.is_some();
                    out.extend(pieces.into_iter().flatten().map(|t| Tool { limited, ..t }));
                }
                Ok((out, read))
            };
            // Read once, for the blank and for the machinings.
            let kept = std::cell::OnceCell::new();
            let bodies = || -> Result<&(Vec<Tool>, bool)> {
                match kept.get() {
                    Some(b) => Ok(b),
                    None => read_bodies().map(|b| kept.get_or_init(|| b)),
                }
            };
            // What the blanks had past the part's edge: tiles too, cut right through as a hole is.
            let mut cut_away = 0;
            let mut unread = false;
            let mut blank_outline = Vec::new();
            if let Some(asked) = &task.blank {
                let filled = tiling.cover(&vec![true; tiling.regions]).ok_or_else(unclosed)?;
                let filled: Vec<Region2> = filled.into_iter().map(|c| c.region).collect();
                // Beside a face not read, the edge may be wrong: nothing is told of it.
                let away = if s.other.is_empty() {
                    bodies().and_then(|(machined, read)| {
                        let blanks = tools.get(task.tools.len()..).unwrap_or_default();
                        super::blank::cut_away(self, &filled, asked, blanks, machined, *read, &task.frame)
                    })
                } else {
                    Err(unclosed())
                };
                let with = away.and_then(|(away, own)| {
                    let all: Vec<Region2> = regions.iter().cloned().chain(away.iter().cloned()).collect();
                    let mut tiling = Tiling::new(&all);
                    let holes = tiling.fill_holes().ok_or_else(unclosed)?;
                    // Its borders are the part's: else some run twice.
                    let whole = tiling.cover(&vec![true; tiling.regions]).ok_or_else(unclosed)?;
                    let sum = |r: &[Region2]| area(&polygons(r));
                    let covers = area(&polygons(whole.iter().map(|c| &c.region)));
                    let apart = (sum(&filled) + sum(&away) - covers).abs() > slack(&polygons(&all));
                    if apart { Err(unclosed()) } else { Ok((away.len(), own, all, tiling, holes)) }
                });
                match with {
                    Ok(with) => (cut_away, blank_outline, regions, tiling, holes) = with,
                    Err(_) => unread = true,
                }
            }
            let thickness = s.top - s.bottom;
            let mut depths: Vec<Depth> = s.faces.iter().map(|f| depth(f, s.top)).collect();
            // A round starting at a floor, or at the top, is there: its mesh is only near.
            let flat: Vec<f64> = s.faces.iter().zip(&depths).filter(|f| f.0.height.is_flat()).map(|f| f.1.from).chain([0.0]).collect();
            for (_, d) in s.faces.iter().zip(&mut depths).filter(|f| matches!(f.0.height, Height::Round(_))) {
                if let Some(floor) = flat.iter().find(|l| (*l - d.from).abs() <= ROUGH) {
                    d.from = *floor;
                }
            }
            depths.extend(std::iter::repeat_n(Depth { from: thickness, floor: true }, cut_away));
            for hole in regions.len()..regions.len() + holes {
                // Something of the solid under it: a face not projected hides there.
                let alone: Vec<bool> = (0..tiling.regions).map(|i| i == hole).collect();
                let hole = tiling.cover(&alone).ok_or_else(unclosed)?;
                let hole = polygons(hole.iter().map(|c| &c.region));
                let through = area(&hole) > HIDDEN && area(&clip::intersection(clip::Fill::NonZero, &hole, &s.under)) <= slack(&hole);
                depths.push(if through { Depth { from: thickness, floor: true } } else { Depth { from: 0.0, floor: false } });
            }
            let through = |d: &Depth| d.floor && d.from >= thickness - LEVEL;
            let covered: Vec<bool> = depths.iter().map(|d| !through(d)).collect();
            let outline: Vec<Region2> = tiling.cover(&covered).ok_or_else(unclosed)?.into_iter().map(|c| c.region).collect();
            let filled = tiling.cover(&vec![true; tiling.regions]).ok_or_else(unclosed)?;
            let filled: Vec<Region2> = filled.into_iter().map(|c| c.region).collect();

            let prisms = || Ok(bodies()?.0.iter().filter(|t| t.prism).cloned().collect());
            let mut machinings =
                machinings(&tiling, &Filled::new(&filled, &blank_outline), &depths, thickness, s.top, task.overflow, prisms)?
                    .ok_or_else(unclosed)?;

            for m in &mut machinings {
                m.askew = s.leaning.walls(&m.trace);
            }
            let borders = s.leaning.borders(&outline);

            let mut levels: Vec<Level> = Vec::new();
            let (mut slopes, mut cones, mut rounds) = (Vec::new(), Vec::new(), Vec::new());
            for Face { region, height } in s.faces {
                let depth = match height {
                    Height::Flat(at) => (s.top - at).max(0.0),
                    Height::Slope { at, grade } => {
                        slopes.push(Slope { region, depth: s.top - at, grade: -grade });
                        continue;
                    }
                    Height::Round(mesh) => {
                        let [low, high] = heights(&mesh);
                        let mesh = mesh.iter().map(|t| t.map(|p| p.truncate().extend(s.top - p.z))).collect();
                        rounds.push(Round { region, depths: [(s.top - high).max(0.0), s.top - low], mesh });
                        continue;
                    }
                    Height::Cone { centre, apex, rise } => {
                        cones.push(Cone { radii: reach(&region, centre), region, centre, apex: s.top - apex, grade: -rise });
                        continue;
                    }
                };
                match levels.last_mut() {
                    Some(l) if depth - l.depth <= LEVEL => l.regions.push(region),
                    _ => levels.push(Level { depth, regions: vec![region] }),
                }
            }
            let missed = Missed { faces: s.other, hidden: s.hidden, blank: unread };
            let blank = if cut_away > 0 { filled } else { Vec::new() };
            let mut seen = Projection {
                outline,
                blank,
                top: s.top,
                thickness,
                levels,
                slopes,
                cones,
                rounds,
                machinings,
                cross_bores: s.cross_bores,
                undercuts: s.undercuts,
                borders,
                missed,
            };
            if let (Some(reach), Some(bounds)) = (task.reach, seen.bounds()) {
                stop(&mut seen.machinings, bounds, reach);
            }
            Ok(seen)
        })
    }
}

/// A face's shallowest depth. A drill's tip, a cone down to its apex, is a floor: a bore's depth is
/// where its tip starts.
fn depth(f: &Face, top: f64) -> Depth {
    let corners = || facets(&f.region.outer).into_iter().map(|p| f.height.over(p.into())).fold(f64::NEG_INFINITY, f64::max);
    let (highest, floor) = match &f.height {
        &Height::Flat(at) => (at, true),
        Height::Slope { .. } => (corners(), false),
        &Height::Cone { centre, apex, rise } => {
            let [near, far] = reach(&f.region, centre);
            (apex + rise * if rise > 0.0 { far } else { near }, rise > 0.0 && near == 0.0)
        }
        Height::Round(mesh) => {
            let [low, high] = heights(mesh);
            // A bowl, its rim its highest all round: a ball-nosed bore's end, a floor as a drill's tip.
            (high, f.region.holes.is_empty() && rim(mesh) > high - 0.05 * (high - low))
        }
    };
    Depth { from: (top - highest).max(0.0), floor }
}

/// The lowest of a mesh's border: its edges on one triangle only.
fn rim(mesh: &[[DVec3; 3]]) -> f64 {
    let key = |p: DVec3| p.to_array().map(|x| (x / LEVEL).round() as i64);
    let mut edges: HashMap<_, (u32, f64)> = HashMap::new();
    for t in mesh {
        for i in 0..3 {
            let (a, b) = (t[i], t[(i + 1) % 3]);
            let (m, n) = (key(a), key(b));
            edges.entry((m.min(n), m.max(n))).or_insert((0, a.z.min(b.z))).0 += 1;
        }
    }
    edges.values().filter(|e| e.0 == 1).map(|e| e.1).fold(f64::INFINITY, f64::min)
}

/// A mesh's lowest and highest.
fn heights(mesh: &[[DVec3; 3]]) -> [f64; 2] {
    mesh.iter().flatten().fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], p| [lo.min(p.z), hi.max(p.z)])
}

/// The nearest and the farthest a cone's region gets from its axis.
fn reach(region: &Region2, centre: DVec2) -> [f64; 2] {
    let near = |s: &Seg2| match side(s) {
        Some(Side::Arc { c, r, .. }) if c.distance(centre) <= LEVEL => r,
        Some(s) => s.distance(centre),
        None => 0.0,
    };
    let nearest = region.loops().flat_map(|l| &l.segs).map(near).fold(f64::INFINITY, f64::min);
    let farthest = region.outer.segs.iter().map(|s| v(segment_point(s, 0.0)).distance(centre)).fold(0.0, f64::max);
    let over_apex = matches!(region_place(region, at(centre)), Ok(RegionPlace::Inside));
    [if over_apex { 0.0 } else { nearest }, farthest]
}

/// The whole round holes not along the view, in the frame, and their faces.
pub(super) fn cross_bores(solid: &Solid, frame: &DAffine3) -> Result<(Vec<CrossBore>, Vec<usize>)> {
    let inverse = frame.inverse();
    let (mut out, mut faces) = (Vec::new(), Vec::new());
    for (bore, of) in round_holes(solid)? {
        let axis = inverse.transform_vector3(bore.axis);
        if axis.x.hypot(axis.y) < 1e-6 {
            continue;
        }
        faces.extend(of);
        out.push(CrossBore { from: inverse.transform_point3(bore.from), axis, ..bore });
    }
    Ok((out, faces))
}

/// The whole round holes, in the solid's axes, each with its faces.
pub(super) fn round_holes(solid: &Solid) -> Result<Vec<(CrossBore, Vec<usize>)>> {
    let mut record = Cow::Borrowed(solid.record());
    for (i, f) in solid.record().faces.iter().enumerate() {
        if let Some(cylinder) = straight_cone(&f.surface) {
            record.to_mut().faces[i].surface = cylinder;
        }
    }
    let found = solidcore_ops::like_features::like_features(&record).map_err(err)?;
    let inward = found.into_iter().flatten().filter(|f| f.inward);
    let bore = |origin, axis, radius, length| CrossBore { from: DVec3::from_array(origin), axis: DVec3::from_array(axis), radius, length };
    Ok(inward.map(|f| (bore(f.origin, f.axis, f.radius, f.length), f.faces)).collect())
}
