//! The overall dimensions of what a view shows (docs/ui/drawing.md#overall-dimensions): each
//! between its farthest points along one of the sheet's axes, a dimension as one placed by hand.

use std::sync::Arc;

use glam::{DVec2, DVec3};

use super::Resolved;
use super::dims::{Sight, linear_offset};
use super::view::Side;
use crate::kernel::Solid;
use crate::kernel::topo::EdgeShape;
use crate::{Anchor, DimKind, Dimension, Document, Entity, Id, Orient, PlacedPart};

/// Two points this near are as far one as the other (mm).
const LEVEL: f64 = 1e-6;

/// The farthest point along a direction: the part it is on, its vertex or circular edge, itself
/// in the part's axes.
pub(super) struct Extreme {
    pub reach: f64,
    part: usize,
    pub entity: Entity,
    pub index: u32,
    pub at: DVec3,
}

impl Document {
    /// The dimension across all `placed` as `r` shows them, for its view `view`: along the
    /// sheet's x when `side` is above or below, along its y when it is left or right, its line `off`
    /// millimetres of paper past them on that side. `seen` is their box in the view's frame,
    /// `bounds` a shape's in its part's axes. None when they have no size that way, or when their
    /// farthest point is on no vertex nor circle: never a value that is not theirs.
    pub fn overall_dimension(
        &self,
        r: &Resolved<'_>,
        view: Id,
        placed: &[PlacedPart],
        seen: (DVec2, DVec2),
        (side, off): (Side, f64),
        bounds: impl Fn(&Arc<Solid>) -> Option<(DVec3, DVec3)>,
    ) -> Option<Dimension> {
        let out = Side::dir(side);
        let (along, orient) = if out.x == 0.0 { (r.frame.right, Orient::Horizontal) } else { (r.frame.up, Orient::Vertical) };
        let toward = r.frame.right * out.x + r.frame.up * out.y;
        let a = farthest(placed, -along, toward, r.frame.forward, &bounds)?;
        let b = farthest(placed, along, toward, r.frame.forward, &bounds)?;
        if a.reach + b.reach < LEVEL {
            return None;
        }
        let anchor = |x: &Extreme| -> Option<Anchor> { self.anchor(&placed[x.part], x.entity, x.index, x.at) };
        let at = |x: &Extreme| placed[x.part].transform.transform_point3(x.at);
        let sight = Sight::of(r, (seen.0 + seen.1) / 2.0);
        let line = r.at + out * ((seen.1 - seen.0) / 2.0 * r.scale + DVec2::splat(off));
        let (orient, offset, across) = linear_offset(&sight, orient, at(&a), at(&b), line);
        Some(Dimension::new(view, DimKind::Linear { a: anchor(&a)?, b: anchor(&b)?, orient, offset, across, diameter: false }))
    }
}

/// The farthest point of `placed` along `dir` (unit, their subject's axes); of several, a vertex
/// first, then the farthest `toward`, then the nearest the eye. None when a part may reach
/// farther than its vertices and circles tell.
pub(super) fn farthest(
    placed: &[PlacedPart],
    dir: DVec3,
    toward: DVec3,
    forward: DVec3,
    bounds: &impl Fn(&Arc<Solid>) -> Option<(DVec3, DVec3)>,
) -> Option<Extreme> {
    let mut best: Option<(Extreme, [f64; 3])> = None;
    for (part, p) in placed.iter().enumerate() {
        let t = &p.transform;
        let mut offer = |entity: Entity, index: u32, at: DVec3| {
            let q = t.transform_point3(at);
            let vertex = if entity == Entity::Vertex { 1.0 } else { 0.0 };
            let (reach, rank) = (q.dot(dir), [vertex, q.dot(toward), -q.dot(forward)]);
            let better = best.as_ref().is_none_or(|(b, kept)| {
                let ties = rank.iter().zip(kept).find(|(x, y)| (*x - *y).abs() > LEVEL);
                reach > b.reach + LEVEL || (reach > b.reach - LEVEL && ties.is_some_and(|(x, y)| x > y))
            });
            if better {
                best = Some((Extreme { reach, part, entity, index, at }, rank));
            }
        };
        for (v, q) in p.shape.vertex_points().into_iter().enumerate() {
            offer(Entity::Vertex, v as u32, q);
        }
        let own = t.inverse().transform_vector3(dir);
        for i in 0..p.shape.edge_count() as u32 {
            if let Some(edge @ EdgeShape::Circle { .. }) = p.shape.edge_shape(i) {
                offer(Entity::Edge, i, edge.farthest(own));
            }
        }
    }
    let (best, _) = best?;
    let told = |p: &PlacedPart| {
        p.shape.reaches_by_edges()
            || bounds(&p.shape).is_some_and(|(lo, hi)| {
                crate::kernel::box_corners(lo, hi).iter().all(|c| p.transform.transform_point3(*c).dot(dir) <= best.reach + 1e-3)
            })
    };
    placed.iter().all(told).then_some(best)
}
