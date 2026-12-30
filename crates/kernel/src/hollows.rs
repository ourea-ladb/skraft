//! What is hollowed out of a solid along a direction, read from its record alone
//! (docs/ui/drawing.md#machining-dimensions): its round holes, its grooves, rabbets and pockets,
//! the openings through it, the notches in its outline. No kernel: a drawing reads them again each time it is drawn.

use std::f64::consts::{PI, TAU};

use glam::{DAffine3, DVec2, DVec3};
use solidcore_record::brep::Loop;

use crate::Solid;
use crate::disjoint::DisjointSets;
use crate::snaps::plane_of;
use crate::stretch::{Span, edge_span, face_span};
use crate::topo::{CONE_FLAT, EdgeShape, Turned, faces_of_edge, outward_faces};

/// Levels, places and radii nearer than this are one (mm).
const SAME: f64 = 1e-4;
/// How far from square to the direction a floor's normal may be, its sine.
const FLAT: f64 = 1e-6;

/// The axes a solid is read along, in its own axes: across, up, and toward the eye.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewAxes {
    pub x: DVec3,
    pub y: DVec3,
    pub toward: DVec3,
}

impl ViewAxes {
    /// `p` along them.
    pub fn at(&self, p: DVec3) -> DVec3 {
        DVec3::new(p.dot(self.x), p.dot(self.y), p.dot(self.toward))
    }

    /// These axes for a shape placed by `t` (rigid, or a mirror).
    pub fn within(&self, t: &DAffine3) -> ViewAxes {
        let back = t.inverse();
        let d = |v: DVec3| back.transform_vector3(v).normalize_or_zero();
        ViewAxes { x: d(self.x), y: d(self.y), toward: d(self.toward) }
    }
}

/// Something hollowed out.
#[derive(Clone, Debug, PartialEq)]
pub struct Hollow {
    pub form: Form,
    /// It opens toward the eye; one through opens both ways.
    pub toward: bool,
    /// From where it opens to its bottom; none: through.
    pub depth: Option<f64>,
    /// The edges around it, by which it is found again: a slot's, around its floor.
    pub edges: Vec<u32>,
    /// A slot's others: around its walls, where it opens and at its corners.
    pub rim: Vec<u32>,
}

impl Hollow {
    /// Which of `all` one of `edges` is of: the one around whose floor it is, else one whose walls
    /// it is around.
    pub fn of<'a>(all: &'a [Hollow], edges: &[u32]) -> Option<&'a Hollow> {
        let has = |l: &[u32]| l.iter().any(|e| edges.contains(e));
        all.iter().find(|h| has(&h.edges)).or_else(|| all.iter().find(|h| has(&h.rim)))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Form {
    /// A round hole: a circle of its rim, its centre (the solid's axes), its radius.
    Round { rim: u32, centre: DVec3, radius: f64 },
    /// Any other, by its box along the axes read.
    Slot(Slot),
}

/// A groove's, a pocket's or an opening's box, across and up.
#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub min: DVec2,
    pub max: DVec2,
    /// Its left, right, lower and upper sides.
    pub sides: [SlotSide; 4],
    /// It fills its box but for rounded corners or ends: its length and width tell its shape.
    pub plain: bool,
}

/// A side of a slot's box.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SlotSide {
    /// The straight edge along it, and its middle (the solid's axes).
    pub edge: Option<(u32, DVec3)>,
    /// No wall there: the slot runs out.
    pub open: bool,
    /// On the solid's own box.
    pub at_end: bool,
}

/// A round hole and its axis, whatever widens it there (a countersink, a wider hole) with it.
#[derive(Clone, Debug, PartialEq)]
pub struct Hole {
    /// Where its axis ends (the solid's axes).
    pub ends: [DVec3; 2],
    /// Its largest.
    pub radius: f64,
    /// The edges around it.
    pub edges: Vec<u32>,
}

/// A face looking along the direction or turned about it, with its extent that way.
struct Wall {
    turned: Turned,
    /// Its axis, across and up.
    axis: DVec2,
    span: Span,
}

/// What the readings of one solid share.
struct Reader<'a> {
    solid: &'a Solid,
    seen: ViewAxes,
    outward: Vec<Option<bool>>,
    /// The solid's extent along each axis.
    whole: [Span; 3],
}

impl Solid {
    /// What is hollowed out of it as `seen` along its axes (unit, square to each other): the
    /// round holes first, then the slots. What goes along another direction is left out.
    pub fn hollows(&self, seen: ViewAxes) -> Vec<Hollow> {
        let r = Reader { solid: self, seen, outward: outward_faces(&self.record), whole: [Span::EMPTY; 3] };
        let faces = 0..self.record.faces.len();
        let whole = [seen.x, seen.y, seen.toward]
            .map(|a| faces.clone().map(|f| r.face_span(a, f)).fold(Span::EMPTY, |s, f| Span { lo: s.lo.min(f.lo), hi: s.hi.max(f.hi) }));
        let r = Reader { whole, ..r };
        let mut out = r.rounds();
        let round: Vec<u32> = out.iter().flat_map(|h| h.edges.iter().copied()).collect();
        out.extend(r.floors(&round));
        out.extend(r.openings(&round));
        out.extend(r.notches());
        out
    }

    /// Its round holes, along any direction (docs/ui/drawing.md#center-lines).
    pub fn round_holes(&self) -> Vec<Hole> {
        let seen = ViewAxes { x: DVec3::X, y: DVec3::Y, toward: DVec3::Z };
        let mut r = Reader { solid: self, seen, outward: outward_faces(&self.record), whole: [Span::EMPTY; 3] };
        let mut ways: Vec<DVec3> = Vec::new();
        for f in 0..self.face_count() as u32 {
            let Some(t) = self.face_turned(f).filter(|_| r.outward.get(f as usize).copied().flatten() == Some(false)) else { continue };
            if !ways.iter().any(|w| w.cross(t.axis).length() < FLAT) {
                ways.push(t.axis);
            }
        }
        let mut out = Vec::new();
        for toward in ways {
            let x = toward.any_orthonormal_vector();
            r.seen = ViewAxes { x, y: toward.cross(x), toward };
            out.extend(r.holes());
        }
        out
    }
}

impl Reader<'_> {
    fn edge_span(&self, a: DVec3, e: u32) -> Span {
        self.solid.record.edges.get(e as usize).map_or(Span::EMPTY, |e| edge_span(a, &self.solid.record, e))
    }

    fn face_span(&self, a: DVec3, f: usize) -> Span {
        face_span(a, &self.solid.record, f, |e| self.edge_span(a, e as u32))
    }

    /// The normal of plane or conical face `f` out of the matter, along the axes read: a cone's
    /// part along its axis alone.
    fn normal(&self, f: u32) -> Option<DVec3> {
        let out = if (*self.outward.get(f as usize)?)? { 1.0 } else { -1.0 };
        if let Some(p) = plane_of(&self.solid.record.faces.get(f as usize)?.surface) {
            return Some(self.seen.at(p.normal * out));
        }
        let t = self.solid.face_turned(f).filter(|t| t.slope.abs() > CONE_FLAT)?;
        Some(self.seen.at(t.axis * (-t.slope * out)))
    }

    /// The edges of loop `l`.
    fn loop_edges(l: &Loop) -> Vec<u32> {
        match l {
            Loop::Edges { edges } => edges.iter().map(|oe| oe.edge).collect(),
            Loop::Vertex { .. } => Vec::new(),
        }
    }

    /// The face on the other side of edge `e` from those `mine` tells.
    fn across(&self, e: u32, mine: impl Fn(u32) -> bool) -> Option<u32> {
        faces_of_edge(self.solid.record.edges.get(e as usize)?).into_iter().find(|f| !mine(*f))
    }

    /// The hollow cylinders and cones about the direction, by face.
    fn walls(&self) -> Vec<(u32, Wall)> {
        let along = |f: u32| {
            let turned = self.solid.face_turned(f)?;
            let inward = self.outward.get(f as usize).copied().flatten() == Some(false);
            let straight = turned.axis.cross(self.seen.toward).length() < FLAT;
            (inward && straight).then(|| {
                let axis = self.seen.at(turned.origin).truncate();
                (f, Wall { turned, axis, span: self.face_span(self.seen.toward, f as usize) })
            })
        };
        (0..self.solid.face_count() as u32).filter_map(along).collect()
    }

    /// The round holes: a cylinder's faces about one axis, more than half a turn together.
    fn rounds(&self) -> Vec<Hollow> {
        let walls = self.walls();
        let meet = |a: &Span, b: &Span| a.lo <= b.hi + SAME && b.lo <= a.hi + SAME;
        let straight = |w: &Wall| w.turned.slope.abs() <= CONE_FLAT;
        let mut sets = DisjointSets::new(walls.len());
        for (i, (_, a)) in walls.iter().enumerate() {
            for (j, (_, b)) in walls.iter().enumerate().skip(i + 1) {
                let one = a.axis.distance(b.axis) < SAME && (a.turned.radius - b.turned.radius).abs() < SAME;
                if one && straight(a) && straight(b) && meet(&a.span, &b.span) {
                    sets.union(i, j);
                }
            }
        }
        let mut out = Vec::new();
        for i in (0..walls.len()).filter(|i| straight(&walls[*i].1)) {
            if sets.find(i) != i {
                continue;
            }
            let group: Vec<usize> = (0..walls.len()).filter(|j| sets.find(*j) == i).collect();
            let turn: f64 = group.iter().map(|j| walls[*j].1.turned.arc.map_or(TAU, |[a, b]| (b - a).abs())).sum();
            if turn < PI + 1e-3 {
                continue;
            }
            let faces: Vec<u32> = group.iter().map(|j| walls[*j].0).collect();
            let span = group.iter().fold(Span::EMPTY, |s, j| {
                let w = walls[*j].1.span;
                Span { lo: s.lo.min(w.lo), hi: s.hi.max(w.hi) }
            });
            out.extend(self.round(&walls, &faces, &walls[i].1, span));
        }
        out
    }

    /// The round holes along the direction, those of one axis that meet being one.
    fn holes(&self) -> Vec<Hole> {
        // Each on its axis, its extent and its radius; the cones widening them last.
        let mut pieces: Vec<(DVec2, Span, f64, Vec<u32>)> = Vec::new();
        for h in self.rounds() {
            let Form::Round { centre, radius, .. } = h.form else { continue };
            let span = h.edges.iter().map(|&e| self.edge_span(self.seen.toward, e));
            let span = span.fold(Span::EMPTY, |s, e| Span { lo: s.lo.min(e.lo), hi: s.hi.max(e.hi) });
            pieces.push((self.seen.at(centre).truncate(), span, radius, h.edges));
        }
        let holes = pieces.len();
        for (_, w) in self.walls().into_iter().filter(|(_, w)| w.turned.slope.abs() > CONE_FLAT) {
            let radius = w.turned.span.map(|v| (w.turned.radius + v * w.turned.slope).abs());
            pieces.push((w.axis, w.span, radius[0].max(radius[1]), Vec::new()));
        }
        let mut sets = DisjointSets::new(pieces.len());
        for (i, a) in pieces.iter().enumerate() {
            for (j, b) in pieces.iter().enumerate().skip(i + 1) {
                if a.0.distance(b.0) < SAME && a.1.lo <= b.1.hi + SAME && b.1.lo <= a.1.hi + SAME {
                    sets.union(i, j);
                }
            }
        }
        let mut out = Vec::new();
        for root in 0..pieces.len() {
            let group: Vec<usize> = (0..pieces.len()).filter(|j| sets.find(*j) == root).collect();
            if !group.iter().any(|j| *j < holes) {
                continue;
            }
            let one = |t: f64| self.seen.x * pieces[root].0.x + self.seen.y * pieces[root].0.y + self.seen.toward * t;
            let span = group.iter().fold(Span::EMPTY, |s, j| Span { lo: s.lo.min(pieces[*j].1.lo), hi: s.hi.max(pieces[*j].1.hi) });
            let radius = group.iter().map(|j| pieces[*j].2).fold(0.0, f64::max);
            let edges = group.iter().flat_map(|j| pieces[*j].3.iter().copied()).collect();
            out.push(Hole { ends: [one(span.lo), one(span.hi)], radius, edges });
        }
        out
    }

    /// The hole the cylinders `faces` make, about `wall`'s axis over `span`.
    fn round(&self, walls: &[(u32, Wall)], faces: &[u32], wall: &Wall, span: Span) -> Option<Hollow> {
        let mut edges: Vec<u32> =
            faces.iter().flat_map(|f| self.solid.record.faces[*f as usize].loops.iter().flat_map(Self::loop_edges)).collect();
        edges.sort_unstable();
        edges.dedup();
        // At each end, is there a bottom: a face looking back into it?
        let middle = (span.lo + span.hi) / 2.0;
        let (mut below, mut above) = (false, false);
        for &e in &edges {
            let Some(n) = self.across(e, |f| faces.contains(&f)).and_then(|g| self.normal(g)) else { continue };
            let s = self.edge_span(self.seen.toward, e);
            if (s.lo + s.hi) / 2.0 < middle {
                below |= n.z > FLAT;
            } else {
                above |= n.z < -FLAT;
            }
        }
        if below && above {
            return None;
        }
        // Where it opens, past what widens it there (a countersink, a wider hole).
        let toward = !above;
        let mut open = if toward { span.hi } else { span.lo };
        while let Some(next) =
            walls.iter().filter(|(f, w)| !faces.contains(f) && w.axis.distance(wall.axis) < SAME).find_map(|(_, w)| match toward {
                true => ((w.span.lo - open).abs() < SAME && w.span.hi > open + SAME).then_some(w.span.hi),
                false => ((w.span.hi - open).abs() < SAME && w.span.lo < open - SAME).then_some(w.span.lo),
            })
        {
            open = next;
        }
        let depth = (below || above).then_some(if toward { open - span.lo } else { span.hi - open });
        // Its circle the nearest where it opens.
        let level = |e: u32| {
            let s = self.edge_span(self.seen.toward, e);
            if toward { -s.hi } else { s.lo }
        };
        let circles = edges.iter().filter_map(|&e| match self.solid.edge_shape(e)? {
            EdgeShape::Circle { centre, normal, .. } => (normal.cross(self.seen.toward).length() < FLAT).then_some((e, centre)),
            _ => None,
        });
        let (rim, centre) = circles.min_by(|a, b| level(a.0).total_cmp(&level(b.0)))?;
        Some(Hollow { form: Form::Round { rim, centre, radius: wall.turned.radius }, toward, depth, edges, rim: Vec::new() })
    }

    /// The slots with a floor, square to the direction, below where the solid ends that way.
    fn floors(&self, round: &[u32]) -> Vec<Hollow> {
        let mut out: Vec<(Hollow, f64)> = Vec::new();
        for (f, face) in self.solid.record.faces.iter().enumerate() {
            let Some(n) = plane_of(&face.surface).and_then(|_| self.normal(f as u32)) else { continue };
            if n.truncate().length() > FLAT {
                continue;
            }
            let toward = n.z > 0.0;
            let level = self.face_span(self.seen.toward, f).lo;
            let end = if toward { self.whole[2].hi } else { self.whole[2].lo };
            if (end - level).abs() < SAME {
                continue;
            }
            let loops: Vec<Vec<u32>> = face.loops.iter().map(Self::loop_edges).collect();
            let Some(edges) = loops.into_iter().max_by(|a, b| self.size(a).total_cmp(&self.size(b))) else { continue };
            // Under something: hollowed from another way.
            if self.covered(&edges, toward, level) {
                continue;
            }
            // A round hole's bottom, or the step around a narrower one.
            if edges.iter().all(|e| round.contains(e)) {
                continue;
            }
            let (slot, depth) = self.slot(&edges, |e| self.wall(e, f as u32, toward, level));
            // Nothing rises around it: a land lower than the rest, no hollow.
            let Some(depth) = depth else { continue };
            let rim = self.walls_edges(&edges, f as u32, |e| self.wall(e, f as u32, toward, level).is_some());
            out.push((Hollow { form: Form::Slot(slot), toward, depth: Some(depth), edges, rim }, level));
        }
        joined(out)
    }

    /// Is there matter over floor `l`, at `level`: a plane face looking back at it?
    fn covered(&self, l: &[u32], toward: bool, level: f64) -> bool {
        let (lo, hi) = self.bounds(l);
        (0..self.solid.record.faces.len()).any(|f| {
            let back = plane_of(&self.solid.record.faces[f].surface).and_then(|_| self.normal(f as u32));
            if !back.is_some_and(|n| if toward { n.z < -FLAT } else { n.z > FLAT }) {
                return false;
            }
            let over = self.face_span(self.seen.toward, f);
            let (x, y) = (self.face_span(self.seen.x, f), self.face_span(self.seen.y, f));
            (if toward { over.lo > level + SAME } else { over.hi < level - SAME })
                && x.lo.max(lo.x) < x.hi.min(hi.x) - SAME
                && y.lo.max(lo.y) < y.hi.min(hi.y) - SAME
        })
    }

    /// The notches through its outline, straight ones: from its box and back to it, around a
    /// rectangle, its corners or its end rounded or not.
    fn notches(&self) -> Vec<Hollow> {
        let [wx, wy, whole] = self.whole;
        let ends = [wx.lo, wx.hi, wy.lo, wy.hi];
        let on_box = |p: DVec2| (0..4).any(|i| (p[i / 2] - ends[i]).abs() < SAME);
        // An edge running along the box.
        let along = |e: u32| {
            let (lo, hi) = self.bounds(&[e]);
            (0..4).any(|i| (lo[i / 2] - ends[i]).abs() < SAME && (hi[i / 2] - ends[i]).abs() < SAME)
        };
        let mut out = Vec::new();
        for (f, face) in self.solid.record.faces.iter().enumerate() {
            let Some(n) = plane_of(&face.surface).and_then(|_| self.normal(f as u32)) else { continue };
            let level = self.face_span(self.seen.toward, f).hi;
            if n.truncate().length() > FLAT || n.z < 0.0 || (whole.hi - level).abs() > SAME {
                continue;
            }
            let loops = face.loops.iter().map(Self::loop_edges);
            let Some(l) = loops.max_by(|a, b| self.size(a).total_cmp(&self.size(b))) else { continue };
            // From an edge along the box, the others in between.
            let Some(first) = l.iter().position(|e| along(*e)) else { continue };
            let turned: Vec<u32> = l[first..].iter().chain(&l[..first]).copied().collect();
            for chain in turned.split(|e| along(*e)).filter(|c| c.len() > 1) {
                let ends_on_box = |e: u32| {
                    let shape = self.solid.edge_shape(e);
                    shape.is_some_and(|s| on_box(self.seen.at(s.ends().0).truncate()) || on_box(self.seen.at(s.ends().1).truncate()))
                };
                let through = |e: &u32| {
                    let wall = self.across(*e, |g| g == f as u32);
                    wall.is_some_and(|g| self.face_span(self.seen.toward, g as usize).lo < whole.lo + SAME)
                };
                if !ends_on_box(chain[0]) || !ends_on_box(chain[chain.len() - 1]) || !chain.iter().all(through) {
                    continue;
                }
                let (mut slot, _) = self.slot(chain, |_| Some(0.0));
                for side in &mut slot.sides {
                    side.open = side.at_end && side.edge.is_none();
                }
                if slot.plain && slot.sides.iter().any(|s| s.open) {
                    out.push(Hollow {
                        form: Form::Slot(slot),
                        toward: true,
                        depth: None,
                        edges: chain.to_vec(),
                        rim: self.walls_edges(chain, f as u32, |_| true),
                    });
                }
            }
        }
        out
    }

    /// The openings through it, neither round nor on its outline.
    fn openings(&self, round: &[u32]) -> Vec<Hollow> {
        let [_, _, whole] = self.whole;
        let mut out = Vec::new();
        for (f, face) in self.solid.record.faces.iter().enumerate() {
            let Some(n) = plane_of(&face.surface).and_then(|_| self.normal(f as u32)) else { continue };
            let level = self.face_span(self.seen.toward, f).hi;
            if n.truncate().length() > FLAT || n.z < 0.0 || (whole.hi - level).abs() > SAME {
                continue;
            }
            let mut loops: Vec<Vec<u32>> = face.loops.iter().map(Self::loop_edges).collect();
            loops.sort_by(|a, b| self.size(b).total_cmp(&self.size(a)));
            for edges in loops.into_iter().skip(1).filter(|l| !l.is_empty() && !l.iter().all(|e| round.contains(e))) {
                let through = |e: &u32| {
                    let wall = self.across(*e, |g| g == f as u32);
                    wall.is_some_and(|g| self.face_span(self.seen.toward, g as usize).lo < whole.lo + SAME)
                };
                if edges.iter().all(through) {
                    let (slot, _) = self.slot(&edges, |_| Some(0.0));
                    let rim = self.walls_edges(&edges, f as u32, |_| true);
                    out.push(Hollow { form: Form::Slot(slot), toward: true, depth: None, edges, rim });
                }
            }
        }
        out
    }

    /// The edges around the walls beside `edges` of face `f`, where `wall` says there is one; not
    /// `edges` themselves.
    fn walls_edges(&self, edges: &[u32], f: u32, wall: impl Fn(u32) -> bool) -> Vec<u32> {
        let walls = edges.iter().filter(|e| wall(**e)).filter_map(|e| self.across(*e, |g| g == f));
        // Not what is drilled in them.
        let around = walls.filter_map(|g| {
            let loops = self.solid.record.faces[g as usize].loops.iter().map(Self::loop_edges);
            loops.max_by(|a, b| self.size3(a).total_cmp(&self.size3(b)))
        });
        let mut out: Vec<u32> = around.flatten().filter(|e| !edges.contains(e)).collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// How large loop `l` is, whichever way it is seen.
    fn size3(&self, l: &[u32]) -> f64 {
        let along = |a: DVec3| {
            let spans = l.iter().map(|&e| self.edge_span(a, e));
            let (lo, hi) = spans.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), s| (lo.min(s.lo), hi.max(s.hi)));
            (hi - lo).max(0.0)
        };
        DVec3::new(along(self.seen.x), along(self.seen.y), along(self.seen.toward)).length()
    }

    /// How high the wall beside edge `e` of floor `f`, at `level`, rises over it; none when the
    /// floor runs out there.
    fn wall(&self, e: u32, f: u32, toward: bool, level: f64) -> Option<f64> {
        let g = self.across(e, |g| g == f)?;
        let span = self.face_span(self.seen.toward, g as usize);
        let rise = if toward { span.hi - level } else { level - span.lo };
        let flat = plane_of(&self.solid.record.faces[g as usize].surface).and_then(|_| self.normal(g));
        let rises = match flat {
            // A plane face: it looks back over the floor.
            Some(n) => {
                let over = self.inside(f, e)?;
                n.truncate().dot(over) > FLAT
            }
            None => rise > SAME,
        };
        (rises && rise > SAME).then_some(rise)
    }

    /// The way from straight edge `e` of floor `f` over it, across and up.
    fn inside(&self, f: u32, e: u32) -> Option<DVec2> {
        let used = self.solid.record.faces[f as usize].loops.iter().find_map(|l| match l {
            Loop::Edges { edges } => edges.iter().find(|oe| oe.edge == e),
            Loop::Vertex { .. } => None,
        })?;
        let (a, b) = self.solid.edge_shape(e)?.ends();
        let along = if used.forward { b - a } else { a - b };
        // A loop has its face on its left about the surface's own normal.
        let own = plane_of(&self.solid.record.faces[f as usize].surface)?.normal;
        Some(self.seen.at(own.cross(along)).truncate().normalize_or_zero())
    }

    /// How large loop `l` is, across and up.
    fn size(&self, l: &[u32]) -> f64 {
        let (lo, hi) = self.bounds(l);
        if lo.x > hi.x { 0.0 } else { (hi - lo).length() }
    }

    fn bounds(&self, l: &[u32]) -> (DVec2, DVec2) {
        l.iter().fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), &e| {
            let (x, y) = (self.edge_span(self.seen.x, e), self.edge_span(self.seen.y, e));
            (lo.min(DVec2::new(x.lo, y.lo)), hi.max(DVec2::new(x.hi, y.hi)))
        })
    }

    /// The slot loop `l` goes around, `wall` telling how high each edge's rises: and its highest,
    /// none without any.
    fn slot(&self, l: &[u32], wall: impl Fn(u32) -> Option<f64>) -> (Slot, Option<f64>) {
        let (min, max) = self.bounds(l);
        let places = [min.x, max.x, min.y, max.y];
        let ends = [self.whole[0].lo, self.whole[0].hi, self.whole[1].lo, self.whole[1].hi];
        let mut sides = [SlotSide::default(); 4];
        let mut longest = [0.0; 4];
        let (mut walls, mut opens) = ([false; 4], [false; 4]);
        let (mut depth, mut lines, mut plain) = (None::<f64>, 0, true);
        for &e in l {
            let rise = wall(e);
            depth = match (depth, rise) {
                (Some(d), Some(r)) => Some(d.max(r)),
                (d, r) => d.or(r),
            };
            match self.solid.edge_shape(e) {
                Some(EdgeShape::Line { a, b }) => {
                    lines += 1;
                    let (p, q) = (self.seen.at(a).truncate(), self.seen.at(b).truncate());
                    let on = |i: usize| (p[i / 2] - places[i]).abs() < SAME && (q[i / 2] - places[i]).abs() < SAME;
                    let Some(i) = (0..4).find(|i| on(*i)) else {
                        plain = false;
                        continue;
                    };
                    walls[i] |= rise.is_some();
                    opens[i] |= rise.is_none();
                    if p.distance(q) > longest[i] {
                        longest[i] = p.distance(q);
                        sides[i].edge = Some((e, (a + b) / 2.0));
                    }
                }
                Some(EdgeShape::Circle { radius, .. }) => plain &= 2.0 * radius <= (max - min).min_element() + SAME,
                _ => plain = false,
            }
        }
        for i in 0..4 {
            sides[i].open = opens[i] && !walls[i];
            sides[i].at_end = (places[i] - ends[i]).abs() < SAME;
        }
        (Slot { min, max, sides, plain: plain && lines >= 2 }, depth)
    }
}

/// The slots of `floors` (each with its level) cut in two by a deeper one, made one again: at one
/// level, between the same sides, open where they face each other.
fn joined(mut floors: Vec<(Hollow, f64)>) -> Vec<Hollow> {
    let joins = |(a, la): &(Hollow, f64), (b, lb): &(Hollow, f64)| -> Option<usize> {
        let (Form::Slot(s), Form::Slot(t)) = (&a.form, &b.form) else { return None };
        if a.toward != b.toward || (la - lb).abs() > SAME {
            return None;
        }
        // Along each axis: `a` before `b`, level across.
        (0..2).find(|&k| {
            let o = 1 - k;
            let level = (s.min[o] - t.min[o]).abs() < SAME && (s.max[o] - t.max[o]).abs() < SAME;
            level && s.max[k] < t.min[k] + SAME && s.sides[2 * k + 1].open && t.sides[2 * k].open
        })
    };
    let pair = |l: &[(Hollow, f64)]| {
        let mut all = (0..l.len()).flat_map(|i| (0..l.len()).map(move |j| (i, j))).filter(|(i, j)| i != j);
        all.find_map(|(i, j)| joins(&l[i], &l[j]).map(|k| (i, j, k)))
    };
    while let Some((i, j, k)) = pair(&floors) {
        let (b, _) = floors[j].clone();
        let (a, _) = &mut floors[i];
        if let (Form::Slot(s), Form::Slot(t)) = (&mut a.form, &b.form) {
            s.max[k] = t.max[k];
            s.sides[2 * k + 1] = t.sides[2 * k + 1];
            s.plain &= t.plain;
        }
        a.depth = a.depth.zip(b.depth).map(|(x, y)| x.max(y));
        a.edges.extend(&b.edges);
        a.rim.extend(&b.rim);
        floors.remove(j);
    }
    floors.into_iter().map(|(h, _)| h).collect()
}

#[cfg(all(test, feature = "engine"))]
mod tests {
    use super::*;
    use crate::BooleanOp;

    const ABOVE: ViewAxes = ViewAxes { x: DVec3::X, y: DVec3::Y, toward: DVec3::Z };

    /// A board 600 × 300 × 18 less `tools`.
    fn board(tools: &[Solid]) -> Solid {
        let board = Solid::new_box(DVec3::ZERO, DVec3::new(600.0, 300.0, 18.0)).unwrap();
        tools.iter().fold(board, |b, t| b.boolean(t, BooleanOp::Difference).unwrap())
    }

    fn hole(x: f64, y: f64, d: f64, from: f64, to: f64) -> Solid {
        Solid::new_cylinder(DVec3::new(x, y, from), d / 2.0, to - from).unwrap()
    }

    fn cut(lo: [f64; 3], hi: [f64; 3]) -> Solid {
        let (lo, hi) = (DVec3::from_array(lo), DVec3::from_array(hi));
        Solid::new_box(lo, hi - lo).unwrap()
    }

    fn slots(s: &Solid) -> Vec<(Hollow, Slot)> {
        let of = |h: Hollow| match h.form.clone() {
            Form::Slot(s) => Some((h, s)),
            Form::Round { .. } => None,
        };
        s.hollows(ABOVE).into_iter().filter_map(of).collect()
    }

    /// Centre, diameter, depth, way, sorted along x.
    fn rounds(s: &Solid) -> Vec<(DVec2, f64, Option<f64>, bool)> {
        let of = |h: Hollow| match h.form {
            Form::Round { centre, radius, .. } => Some((centre.truncate(), 2.0 * radius, h.depth, h.toward)),
            Form::Slot(_) => None,
        };
        let mut out: Vec<_> = s.hollows(ABOVE).into_iter().filter_map(of).collect();
        out.sort_by(|a, b| a.0.x.total_cmp(&b.0.x).then(b.1.total_cmp(&a.1)));
        out
    }

    fn near(a: Option<f64>, b: Option<f64>) -> bool {
        a.is_none() == b.is_none() && (a.unwrap_or(0.0) - b.unwrap_or(0.0)).abs() < 1e-6
    }

    #[test]
    fn round_holes_have_their_depth_and_their_way() {
        let s = board(&[
            hole(50.0, 60.0, 5.0, 6.0, 30.0),
            hole(100.0, 60.0, 8.0, -5.0, 30.0),
            hole(150.0, 60.0, 10.0, -5.0, 7.0),
            // A step: the narrow one goes on from the wide one's bottom.
            hole(200.0, 60.0, 20.0, 12.0, 30.0),
            hole(200.0, 60.0, 6.0, 4.0, 30.0),
        ]);
        let got = rounds(&s);
        let want = [
            (50.0, 5.0, Some(12.0), true),
            (100.0, 8.0, None, true),
            (150.0, 10.0, Some(7.0), false),
            (200.0, 20.0, Some(6.0), true),
            (200.0, 6.0, Some(14.0), true),
        ];
        assert_eq!(got.len(), want.len(), "{got:?}");
        for (g, w) in got.iter().zip(want) {
            assert!(
                g.0.distance(DVec2::new(w.0, 60.0)) < 1e-6 && (g.1 - w.1).abs() < 1e-6 && near(g.2, w.2) && g.3 == w.3,
                "{g:?}, not {w:?}"
            );
        }
        assert!(slots(&s).is_empty(), "their bottoms are no pockets");
        // ViewAxes from the other side, the ways change.
        let under = ViewAxes { x: DVec3::X, y: -DVec3::Y, toward: -DVec3::Z };
        assert_eq!(s.hollows(under).iter().filter(|h| h.toward).count(), 2);
        // ViewAxes from the edge: none goes that way.
        let edge = ViewAxes { x: DVec3::X, y: DVec3::Z, toward: -DVec3::Y };
        assert!(s.hollows(edge).is_empty(), "{:?}", s.hollows(edge));
    }

    #[test]
    fn a_boss_and_a_plain_board_have_none() {
        assert!(board(&[]).hollows(ABOVE).is_empty());
        let boss = board(&[]).boolean(&hole(100.0, 100.0, 40.0, 10.0, 30.0), BooleanOp::Union).unwrap();
        assert!(boss.hollows(ABOVE).is_empty(), "{:?}", boss.hollows(ABOVE));
        let land = board(&[]).boolean(&cut([50.0, 50.0, 10.0], [90.0, 90.0, 30.0]), BooleanOp::Union).unwrap();
        assert!(land.hollows(ABOVE).is_empty(), "{:?}", land.hollows(ABOVE));
    }

    #[test]
    fn a_groove_runs_out_a_pocket_has_its_walls_a_rabbet_one() {
        let s = board(&[cut([-1.0, 280.0, 9.0], [601.0, 288.0, 30.0])]);
        let (h, g) = slots(&s).pop().unwrap();
        assert!(near(h.depth, Some(9.0)) && h.toward && g.plain, "{h:?}");
        assert_eq!(g.sides.map(|s| s.open), [true, true, false, false]);
        assert_eq!(g.sides.map(|s| s.at_end), [true, true, false, false]);
        assert!((g.min.y - 280.0).abs() < 1e-6 && (g.max.y - 288.0).abs() < 1e-6);
        assert!(g.sides[2].edge.is_some_and(|(_, m)| (m.y - 280.0).abs() < 1e-6));

        let (h, g) = slots(&board(&[cut([100.0, 50.0, 6.0], [160.0, 80.0, 30.0])])).pop().unwrap();
        assert!(near(h.depth, Some(12.0)) && g.plain && g.sides.iter().all(|s| !s.open && !s.at_end), "{h:?}");

        let (h, g) = slots(&board(&[cut([-1.0, -1.0, 10.0], [601.0, 12.0, 30.0])])).pop().unwrap();
        assert!(near(h.depth, Some(8.0)), "{h:?}");
        assert_eq!(g.sides.map(|s| s.open), [true, true, true, false]);

        // From below.
        let (h, _) = slots(&board(&[cut([-1.0, 280.0, -5.0], [601.0, 288.0, 4.0])])).pop().unwrap();
        assert!(near(h.depth, Some(4.0)) && !h.toward, "{h:?}");
    }

    #[test]
    fn a_groove_crossed_by_a_deeper_one_is_one_still() {
        let s = board(&[cut([-1.0, 100.0, 12.0], [601.0, 108.0, 30.0]), cut([200.0, -1.0, 8.0], [218.0, 301.0, 30.0])]);
        let got = slots(&s);
        assert_eq!(got.len(), 2, "{got:?}");
        assert!(got.iter().all(|(_, g)| g.plain), "{got:?}");
        let long = got.iter().find(|(h, _)| near(h.depth, Some(6.0))).unwrap();
        assert!((long.1.max.x - long.1.min.x - 600.0).abs() < 1e-6);
    }

    #[test]
    fn an_opening_goes_through_a_shape_of_its_own_is_not_plain() {
        let (h, g) = slots(&board(&[cut([100.0, 50.0, -5.0], [160.0, 80.0, 30.0])])).pop().unwrap();
        assert!(h.depth.is_none() && g.plain, "{h:?}");
        let s = board(&[cut([100.0, 50.0, 6.0], [160.0, 80.0, 30.0]), cut([100.0, 60.0, 6.0], [120.0, 150.0, 30.0])]);
        let got = slots(&s);
        assert!(got.len() == 1 && !got[0].1.plain, "an L: {got:?}");
    }

    #[test]
    fn a_notch_opens_on_the_outline_a_cut_or_rounded_corner_is_none() {
        let s = board(&[cut([200.0, -1.0, -5.0], [260.0, 30.0, 30.0]), cut([500.0, 250.0, -5.0], [601.0, 301.0, 30.0])]);
        let mut got = slots(&s);
        got.sort_by(|a, b| a.1.min.x.total_cmp(&b.1.min.x));
        assert_eq!(got.len(), 2, "{got:?}");
        assert!(got.iter().all(|(h, g)| h.depth.is_none() && g.plain));
        assert_eq!(got[0].1.sides.map(|s| s.open), [false, false, true, false]);
        assert_eq!(got[1].1.sides.map(|s| s.open), [false, true, false, true]);
        assert!((got[0].1.max.y - 30.0).abs() < 1e-6 && (got[1].1.min.x - 500.0).abs() < 1e-6);
        let p = |x: f64, y: f64| crate::profile::Corner::new(DVec2::new(x, y));
        let cut_corner = [p(0.0, 0.0), p(600.0, 0.0), p(600.0, 200.0), p(500.0, 300.0), p(0.0, 300.0)];
        let s = Solid::new_prism(DVec3::ZERO, &cut_corner, 18.0).unwrap();
        assert!(s.hollows(ABOVE).is_empty(), "{:?}", s.hollows(ABOVE));
        // A groove met by a notch: its size is not told by a part of it.
        let s = board(&[cut([200.0, -1.0, -5.0], [260.0, 60.0, 30.0]), cut([-1.0, 30.0, 9.0], [601.0, 38.0, 30.0])]);
        assert!(slots(&s).iter().all(|(h, _)| h.depth.is_some()), "{:?}", slots(&s));
    }

    #[test]
    fn every_hole_has_its_axis_whatever_its_way() {
        let t = DAffine3::from_translation(DVec3::new(-5.0, 50.0, 9.0)) * DAffine3::from_rotation_y(PI / 2.0);
        let dowel = Solid::new_cylinder(DVec3::ZERO, 4.0, 35.0).unwrap().transformed(&t).unwrap();
        // A blind hole, one through in a wider one, a dowel's; a pocket's rounded corner is none.
        let s = board(&[
            hole(100.0, 100.0, 5.0, 6.0, 30.0),
            hole(200.0, 100.0, 5.0, -5.0, 30.0),
            hole(200.0, 100.0, 12.0, 12.0, 30.0),
            dowel,
            cut([400.0, 50.0, 9.0], [450.0, 90.0, 30.0]),
        ]);
        let mut got = s.round_holes();
        got.sort_by(|a, b| a.ends[0].x.total_cmp(&b.ends[0].x));
        let told: Vec<(f64, f64, DVec3)> =
            got.iter().map(|h| (h.radius, h.ends[0].distance(h.ends[1]), (h.ends[0] + h.ends[1]) / 2.0)).collect();
        let want = [
            (4.0, 30.0, DVec3::new(15.0, 50.0, 9.0)),
            (2.5, 12.0, DVec3::new(100.0, 100.0, 12.0)),
            (6.0, 18.0, DVec3::new(200.0, 100.0, 9.0)),
        ];
        assert_eq!(told.len(), 3, "{told:?}");
        for (g, w) in told.iter().zip(want) {
            assert!((g.0 - w.0).abs() < 1e-6 && (g.1 - w.1).abs() < 1e-6 && g.2.distance(w.2) < 1e-6, "{g:?} {w:?}");
        }
    }

    /// What goes into an edge is read from there, and only from there.
    #[test]
    fn the_edges_have_their_own() {
        let dowel = |y: f64| {
            let t = DAffine3::from_translation(DVec3::new(-5.0, y, 9.0)) * DAffine3::from_rotation_y(PI / 2.0);
            Solid::new_cylinder(DVec3::ZERO, 4.0, 35.0).unwrap().transformed(&t).unwrap()
        };
        let mortise = cut([580.0, 100.0, 5.0], [601.0, 140.0, 13.0]);
        let groove = cut([-1.0, -1.0, 7.0], [601.0, 8.0, 11.0]);
        let s = board(&[dowel(50.0), dowel(250.0), mortise, groove, cut([300.0, -1.0, 12.0], [318.0, 301.0, 30.0])]);
        assert_eq!(slots(&s).len(), 1, "the groove across: {:?}", slots(&s));
        assert!(rounds(&s).is_empty());
        let left = s.hollows(ViewAxes { x: DVec3::Z, y: DVec3::Y, toward: -DVec3::X });
        let round = left.iter().filter(|h| matches!(h.form, Form::Round { .. })).collect::<Vec<_>>();
        assert!(round.len() == 2 && round.iter().all(|h| h.toward && near(h.depth, Some(30.0))), "{round:?}");
        // A groove from its end: a notch all along.
        let pocket: Vec<_> = left.iter().filter(|h| matches!(h.form, Form::Slot(_)) && h.depth.is_some()).collect();
        assert!(pocket.len() == 1 && !pocket[0].toward && near(pocket[0].depth, Some(20.0)), "{pocket:?}");
        let mut front = s.hollows(ViewAxes { x: DVec3::X, y: DVec3::Z, toward: -DVec3::Y });
        front.retain(|h| h.depth.is_some());
        assert!(front.len() == 1 && near(front[0].depth, Some(8.0)), "{front:?}");
    }

    /// A groove's end rounded by its cutter: its length to the end of its round.
    #[test]
    fn rounded_ends_count_in_the_length() {
        let s =
            board(&[cut([100.0, 50.0, 6.0], [200.0, 58.0, 30.0]), hole(100.0, 54.0, 8.0, 6.0, 30.0), hole(200.0, 54.0, 8.0, 6.0, 30.0)]);
        let got = slots(&s);
        assert_eq!(got.len(), 1, "{got:?}");
        assert!(got[0].1.plain && (got[0].1.max.x - got[0].1.min.x - 108.0).abs() < 1e-6, "{got:?}");
        assert!(rounds(&s).is_empty(), "its ends are no holes");
    }
}
