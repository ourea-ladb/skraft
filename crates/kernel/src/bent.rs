//! A bent sheet laid flat: its thickness, and the size of the sheet it is bent from
//! (docs/ui/parts-list.md#bent-parts).

use std::collections::{HashMap, VecDeque};

use glam::{DVec2, DVec3};
use serde::{Deserialize, Serialize};

use crate::Mesh;
use crate::skins::Skins;

/// A bent sheet, as its shape tells.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bent {
    /// The sheet's thickness (mm).
    pub thickness: f64,
    /// The sheet laid flat; none when it is not bent one way about parallel lines (a cone, a
    /// shell), or closes on itself (a tube).
    pub flat: Option<Flat>,
}

/// A bent sheet laid flat, in one sheet: what is in the middle of its thickness keeps its length.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Flat {
    /// The direction of the lines it is bent about (unit).
    pub axis: DVec3,
    /// Its size across them, developed (mm).
    pub developed: f64,
    /// Its size along them (mm).
    pub along: f64,
}

/// How far from square to the bend's lines a skin's normal may be.
const SQUARE: f64 = 1e-3;
/// How far apart (mm) two ways round a skin may give a point's place: past it, it closes on itself.
const SAME_PLACE: f64 = 0.05;
/// From how many points of each piece of a skin the other skin is looked for.
const SAMPLES: usize = 24;

/// A stretch of a skin's section: its ends, with their normals.
struct Arc2 {
    ends: [usize; 2],
    turn: f64,
}

/// A point of a skin's section.
struct Point {
    p: DVec2,
    n: DVec2,
    /// On the side taken for the outer one.
    outer: bool,
    /// Its place along the middle of the thickness, from its piece's own start.
    at: f64,
    piece: usize,
}

impl Mesh {
    /// The bent sheet this mesh is; none when it is none ([`Mesh::bent_skins`]).
    ///
    /// Read on the mesh's vertices, which lie on the exact surfaces, joined by arcs through them
    /// and their normals: exact for flats and cylinders, to the third order for a free curve.
    pub fn bent(&self) -> Option<Bent> {
        let skins = self.skins()?;
        let rough = Bent { thickness: skins.thickness, flat: None };
        Some(self.laid_flat(&skins).unwrap_or(rough))
    }

    fn laid_flat(&self, skins: &Skins) -> Option<Bent> {
        let axis = self.bend_axis(skins)?;
        // The section's plane.
        let x = axis.any_orthonormal_vector();
        let y = axis.cross(x);
        let flat = |v: DVec3| DVec2::new(v.dot(x), v.dot(y));

        // The skins' points in the section, and the stretches joining them: one point per side
        // and place, whatever its height.
        let mut points: Vec<Point> = Vec::new();
        let mut known: HashMap<(bool, [i64; 2]), usize> = HashMap::new();
        let mut arcs: HashMap<[usize; 2], f64> = HashMap::new();
        for (t, f) in self.tri_face.iter().enumerate() {
            let Some(&outer) = skins.side.get(f) else { continue };
            let ids = self.corners(t).map(|(p, n)| {
                let (p, n) = (flat(p), flat(n).normalize_or_zero());
                *known.entry((outer, (p * 1e3).round().as_i64vec2().to_array())).or_insert_with(|| {
                    points.push(Point { p, n, outer, at: 0.0, piece: usize::MAX });
                    points.len() - 1
                })
            });
            for (a, b) in [(ids[0], ids[1]), (ids[1], ids[2]), (ids[2], ids[0])] {
                if a != b {
                    arcs.entry([a.min(b), a.max(b)]).or_insert_with(|| points[a.min(b)].n.angle_to(points[a.max(b)].n));
                }
            }
        }
        let arcs: Vec<Arc2> = arcs.into_iter().map(|(ends, turn)| Arc2 { ends, turn }).collect();
        let half = 0.5 * exact_thickness(&points, &arcs, skins.thickness)?;

        // Each piece laid out from one of its points.
        let mut next: Vec<Vec<(usize, f64)>> = vec![Vec::new(); points.len()];
        for arc in &arcs {
            let [a, b] = arc.ends;
            let d = step(&points[a], &points[b], arc.turn, half);
            next[a].push((b, d));
            next[b].push((a, -d));
        }
        let mut pieces = 0;
        for start in 0..points.len() {
            if points[start].piece != usize::MAX {
                continue;
            }
            points[start].piece = pieces;
            let mut queue = VecDeque::from([start]);
            while let Some(a) = queue.pop_front() {
                for &(b, d) in &next[a] {
                    let at = points[a].at + d;
                    if points[b].piece == usize::MAX {
                        (points[b].piece, points[b].at) = (pieces, at);
                        queue.push_back(b);
                    } else if (points[b].at - at).abs() > SAME_PLACE {
                        return None;
                    }
                }
            }
            pieces += 1;
        }

        // The pieces put in place by what they have across: a skin cut through by a groove goes
        // on past it.
        let mut links: Vec<Vec<(usize, f64)>> = vec![Vec::new(); pieces];
        for piece in 0..pieces {
            let of: Vec<&Point> = points.iter().filter(|p| p.piece == piece).collect();
            for p in of.iter().step_by(of.len().div_ceil(SAMPLES)) {
                if let Some((_, q)) = across(&points, &arcs, p, 2.0 * half) {
                    let at = points[q.a].at + step(&points[q.a], &points[q.b], q.turn, half) * q.share;
                    let other = points[q.a].piece;
                    links[piece].push((other, p.at - at));
                    links[other].push((piece, at - p.at));
                }
            }
        }
        let mut offset: Vec<Option<f64>> = vec![None; pieces];
        *offset.first_mut()? = Some(0.0);
        let mut queue = VecDeque::from([0]);
        while let Some(a) = queue.pop_front() {
            let from = offset[a]?;
            for &(b, d) in &links[a] {
                match offset[b] {
                    Some(known) if (known - from - d).abs() > SAME_PLACE => return None,
                    Some(_) => {}
                    None => {
                        offset[b] = Some(from + d);
                        queue.push_back(b);
                    }
                }
            }
        }
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for p in &points {
            let at = p.at + offset[p.piece]?;
            (lo, hi) = (lo.min(at), hi.max(at));
        }
        let heights = self.positions.iter().map(|p| DVec3::from_array(p.map(f64::from)).dot(axis));
        let (down, up) = heights.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), h| (lo.min(h), hi.max(h)));
        Some(Bent { thickness: 2.0 * half, flat: Some(Flat { axis, developed: hi - lo, along: up - down }) })
    }

    /// The direction every normal of the skins is square to; none when there is none.
    fn bend_axis(&self, skins: &Skins) -> Option<DVec3> {
        let normals = || {
            let of_skins = self.tri_face.iter().enumerate().filter(|(_, f)| skins.side.contains_key(f));
            of_skins.flat_map(|(t, _)| self.corners(t).map(|(_, n)| n))
        };
        let first = normals().next()?;
        let axis = normals().map(|n| first.cross(n)).max_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))?.try_normalize()?;
        normals().all(|n| n.dot(axis).abs() < SQUARE).then(|| {
            // Along one of the part's axes, it is that axis: single precision's noise left out.
            DVec3::AXES.into_iter().find(|a| a.dot(axis).abs() > 1.0 - 1e-9).unwrap_or(axis)
        })
    }
}

/// How far along the middle of the thickness `b` is from `a`, `half` a thickness inside both:
/// along the arc through them, `turn` between their normals.
fn step(a: &Point, b: &Point, turn: f64, half: f64) -> f64 {
    // One way round for both sides, whose normals are opposite.
    let sign = if a.outer { 1.0 } else { -1.0 };
    let chord = b.p - a.p;
    let along = chord.dot((a.n + b.n).perp()).signum();
    let h = 0.5 * turn;
    let arc = if h.abs() < 1e-9 { chord.length() } else { chord.length() * h / h.sin() };
    // The normal turning as the point goes on: bulging outwards, shorter inside.
    sign * (along * arc - half * turn)
}

/// Where a point looks at the other skin: `share` of the way from `a` to `b`.
struct Across {
    a: usize,
    b: usize,
    turn: f64,
    share: f64,
}

/// The other skin straight behind `p`, at about `thickness`: how far, and where.
fn across(points: &[Point], arcs: &[Arc2], p: &Point, thickness: f64) -> Option<(f64, Across)> {
    let dir = -p.n;
    let near = 0.05 * thickness + 0.1;
    arcs.iter()
        .filter_map(|arc| {
            let [a, b] = arc.ends;
            let (pa, pb) = (&points[a], &points[b]);
            if pa.outer == p.outer || (pa.p - p.p).dot(dir) < 0.0 {
                return None;
            }
            // Which side of the ray its ends are on.
            let (u, v) = (dir.perp_dot(pa.p - p.p), dir.perp_dot(pb.p - p.p));
            if u * v > 0.0 || u == v {
                return None;
            }
            let share = u / (u - v);
            let chord = pb.p - pa.p;
            let on_chord = (pa.p + chord * share - p.p).dot(dir);
            let facing = (pa.n + pb.n).normalize_or_zero();
            let h = 0.5 * arc.turn;
            // The arc's circle, on the side its normals come together; a straight one, its chord.
            let (d, share) = if h.abs() < 1e-9 {
                (on_chord, share)
            } else {
                let r = 0.5 * chord.length() / h.sin().abs();
                let bulge = (pb.n - pa.n).dot(chord).signum();
                let centre = pa.p + chord * 0.5 - facing * (bulge * r * h.cos());
                let to = centre - p.p;
                let (mid, off) = (to.dot(dir), to.perp_dot(dir));
                let half = (r * r - off * off).max(0.0).sqrt();
                let d = if (mid - half - on_chord).abs() < (mid + half - on_chord).abs() { mid - half } else { mid + half };
                (d, (pa.p - centre).angle_to(p.p + dir * d - centre) / arc.turn)
            };
            (facing.dot(dir) > 0.9 && (d - thickness).abs() < near).then_some((d, Across { a, b, turn: arc.turn, share }))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
}

/// The thickness on the section's arcs, about `rough`: the median of what its points have behind.
fn exact_thickness(points: &[Point], arcs: &[Arc2], rough: f64) -> Option<f64> {
    let mut found: Vec<f64> =
        points.iter().step_by(points.len().div_ceil(4 * SAMPLES)).filter_map(|p| Some(across(points, arcs, p, rough)?.0)).collect();
    found.sort_by(f64::total_cmp);
    found.get(found.len() / 2).copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::{Corner, bulge_of};
    use crate::skins::tests::bent;
    use crate::{BooleanOp, Solid};

    fn read(s: &Solid) -> Option<Bent> {
        s.mesh().unwrap().bent()
    }

    /// `s`'s thickness, developed length and height, to a thousandth.
    fn is(s: &Solid, thickness: f64, developed: f64, along: f64) {
        let b = read(s).expect("bent");
        let f = b.flat.unwrap_or_else(|| panic!("laid flat: {b:?}"));
        let near = |a: f64, b: f64| (a - b).abs() < 1e-3;
        assert!(
            near(b.thickness, thickness) && near(f.developed, developed) && near(f.along, along),
            "{b:?}: {thickness} {developed} {along}"
        );
        assert_eq!(f.axis.abs(), DVec3::Z);
    }

    #[test]
    fn a_bent_sheet_is_as_long_as_its_middle() {
        for (r, t, sweep, flat) in [
            (2000.0, 19.0, 0.3, 0.0),
            (400.0, 19.0, 1.7, 0.0),
            (300.0, 18.0, 1.57, 200.0),
            (30.0, 6.0, 1.57, 150.0),
            (400.0, 19.0, 4.0, 0.0),
        ] {
            is(&bent(r, t, sweep, flat), t, (r - t / 2.0) * sweep + 2.0 * flat, 500.0);
        }
    }

    /// Bent one way, then the other: outside on one half, inside on the next.
    #[test]
    fn an_s_adds_its_two_bends() {
        // About the origin from the angle 0 to 1, 200 to 218; then about a centre past it.
        let u = DVec2::from_angle(1.0);
        let c = u * 418.0;
        let end = |r: f64| c + DVec2::from_angle(1.0 + std::f64::consts::PI - 1.0) * r;
        let b = bulge_of(1.0);
        let p = [
            Corner::arc(DVec2::new(218.0, 0.0), b),
            Corner::arc(u * 218.0, -b),
            Corner::new(end(200.0)),
            Corner::arc(end(218.0), b),
            Corner::arc(u * 200.0, -b),
            Corner::new(DVec2::new(200.0, 0.0)),
        ];
        is(&Solid::new_prism(DVec3::ZERO, &p, 300.0).unwrap(), 18.0, 2.0 * 209.0, 300.0);
    }

    /// A slot across the whole height cuts the outer skin in two: the sheet is as long as before.
    /// A hole and a notch change nothing either.
    #[test]
    fn what_is_cut_in_it_leaves_its_size() {
        let s = bent(400.0, 19.0, 1.7, 0.0);
        let groove = Solid::new_box(DVec3::new(390.0, 150.0, -10.0), DVec3::new(20.0, 20.0, 600.0)).unwrap();
        let groove =
            groove.boolean(&Solid::new_cylinder(DVec3::new(0.0, 0.0, -20.0), 392.0, 700.0).unwrap(), BooleanOp::Difference).unwrap();
        let turned = groove.transformed(&glam::DAffine3::from_rotation_z(0.3)).unwrap();
        let s = s.boolean(&turned, BooleanOp::Difference).unwrap();
        let hole = Solid::new_box(DVec3::new(300.0, 30.0, 200.0), DVec3::new(200.0, 60.0, 60.0)).unwrap();
        let s = s.boolean(&hole, BooleanOp::Difference).unwrap();
        is(&s, 19.0, 390.5 * 1.7, 500.0);
    }

    #[test]
    fn a_tube_or_a_cone_is_bent_but_not_laid_flat() {
        let tube = Solid::new_cylinder(DVec3::ZERO, 200.0, 500.0).unwrap();
        let tube = tube.boolean(&Solid::new_cylinder(DVec3::new(0.0, 0.0, -5.0), 190.0, 600.0).unwrap(), BooleanOp::Difference).unwrap();
        let b = read(&tube).unwrap();
        assert!((b.thickness - 10.0).abs() < 0.1 && b.flat.is_none(), "{b:?}");
        let cone = Solid::new_cone(DVec3::ZERO, 200.0, 100.0, 300.0).unwrap();
        let cone = cone.boolean(&Solid::new_cone(DVec3::ZERO, 189.0, 89.0, 300.0).unwrap(), BooleanOp::Difference).unwrap();
        let b = read(&cone).unwrap();
        assert!(b.flat.is_none(), "{b:?}");
        assert_eq!(read(&Solid::new_box(DVec3::ZERO, DVec3::new(600.0, 400.0, 19.0)).unwrap()), None);
    }
}
