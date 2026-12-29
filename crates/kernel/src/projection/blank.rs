//! What a part's blanks cover and the finished part does not: what is cut right through at its
//! edge (docs/model/projection.md#the-blanks-contour).

use glam::{DAffine3, DMat3, DVec2, DVec3};
use solidcore_ops::boolean::BooleanOp as Region2Op;
use solidcore_record::Region2;

use super::machinings::Tool;
use super::read::{combined, seen, unclosed};
use super::tiling::{SLIVER, Tiling, area, polygons, slack};
use super::{Blank, polygon};
use crate::clip::{self, Fill};
use crate::{BooleanOp, Result, Solid};

/// The places the machinings `tools` cut right through at the edge: of the blanks' outline within
/// the part's own length and width, what `filled` (the part's, its holes filled) leaves empty under
/// them. What anything else takes away (a corner rounded) is the contour's: not told when a
/// machining is not read (`all_read`). `bodies` are the blank's, in its order. With them, the
/// blanks' whole outline.
pub(super) fn cut_away(
    part: &Solid,
    filled: &[Region2],
    blank: &Blank,
    bodies: &[&Solid],
    tools: &[Tool],
    all_read: bool,
    frame: &DAffine3,
) -> Result<(Vec<Region2>, Vec<Region2>)> {
    let Some(whole) = whole(blank, &mut bodies.iter())? else { return Ok((vec![], vec![])) };
    let s = seen(&whole, frame)?;
    let regions: Vec<Region2> = s.faces.into_iter().map(|f| f.region).collect();
    let cover = Tiling::new(&regions).cover(&vec![true; regions.len()]).ok_or_else(unclosed)?;
    // Its holes are cut in it, as the part's.
    let own: Vec<Region2> = cover.into_iter().map(|c| Region2 { outer: c.region.outer, holes: vec![] }).collect();
    // A blank longer than the part is cut to its length: no machining.
    let outline = combined(&own, &[own_box(part, frame)?], Region2Op::Intersect)?;
    let left = combined(&outline, filled, Region2Op::Subtract)?;
    let under: Vec<Region2> = tools.iter().map(|t| t.footprint.clone()).collect();
    let paths = polygons(&under);
    let mut out = Vec::new();
    // Is something left that no machining read takes away?
    let mut other = false;
    for region in left.into_iter().filter(|r| area(&polygons([r])) > SLIVER) {
        let seen = polygons([&region]);
        let tolerance = slack(&seen).max(SLIVER).min(area(&seen) / 2.0);
        if area(&clip::difference(Fill::NonZero, &seen, &paths)) <= tolerance {
            out.push(region);
        } else if area(&clip::intersection(Fill::NonZero, &seen, &paths)) > tolerance {
            // One at a time: they may overlap.
            let mut rest = vec![region];
            for tool in &under {
                let theirs = std::slice::from_ref(tool);
                out.extend(combined(&rest, theirs, Region2Op::Intersect)?);
                rest = combined(&rest, theirs, Region2Op::Subtract)?;
            }
            other |= !rest.is_empty();
        } else {
            other = true;
        }
    }
    if other && !all_read {
        return Err(unclosed());
    }
    out.retain(|r| area(&polygons([r])) > SLIVER);
    Ok((out, own))
}

/// The blanks joined, then limited by the intersections; none without a blank.
fn whole(blank: &Blank, bodies: &mut std::slice::Iter<'_, &Solid>) -> Result<Option<Solid>> {
    let joined = |whole: Option<Solid>, body: Solid| match whole {
        Some(w) => w.boolean(&body, BooleanOp::Union),
        None => Ok(body),
    };
    let mut whole = None;
    for node in &blank.nodes {
        if let Some(body) = self::whole(node, bodies)? {
            whole = Some(joined(whole, body)?);
        }
    }
    for ((_, at), body) in blank.positives.iter().zip(&mut *bodies) {
        whole = Some(joined(whole, placed(body, at)?)?);
    }
    for ((_, at), body) in blank.intersects.iter().zip(&mut *bodies) {
        whole = whole.map(|w| w.boolean(&placed(body, at)?, BooleanOp::Intersection)).transpose()?;
    }
    Ok(whole)
}

fn placed(body: &Solid, at: &DAffine3) -> Result<Solid> {
    if *at == DAffine3::IDENTITY { Ok(body.clone()) } else { body.transformed(at) }
}

/// The part's length and width as seen: along its own axes, the frame turned or not.
fn own_box(part: &Solid, frame: &DAffine3) -> Result<Region2> {
    let to_frame = frame.matrix3.transpose();
    let along = DVec3::AXES.into_iter().map(|a| to_frame * a).find(|a| a.z.abs() < 1e-9);
    let x = along.map_or(DVec2::X, |a| a.truncate().normalize());
    // Right-handed, whichever hand the frame is: what is seen from below has the same box.
    let turned = frame.matrix3 * DMat3::from_cols(x.extend(0.0), x.perp().extend(0.0), DVec3::Z);
    let hand = turned.determinant().signum();
    let turned = DAffine3::from_mat3_translation(DMat3::from_cols(turned.x_axis, turned.y_axis, turned.z_axis * hand), frame.translation);
    let (lo, hi) = part.bounds_in(&turned)?;
    let at = |u: f64, w: f64| x * u + x.perp() * w;
    let outer = polygon(&[at(lo.x, lo.y), at(hi.x, lo.y), at(hi.x, hi.y), at(lo.x, hi.y)]);
    Ok(Region2 { outer, holes: vec![] })
}
