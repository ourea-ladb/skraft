//! The axes of a view's round holes (docs/ui/drawing.md#center-lines): a cross on one seen from its
//! end, a line along one seen from its side. One tracing for the screen and the PDF: strokes on
//! the sheet, their dashes cut.

use std::collections::BTreeMap;

use super::*;
use skraft_model::PlacedPart;
use skraft_model::drawing::dims::Sight;
use skraft_tools::hidden_lines::ViewLines;

/// How far an axis goes past its hole (paper millimetres).
const PAST_MM: f64 = 1.5;
/// A long dash, about; a gap; a dot's length (the same). Under `SHORT_MM`, one stroke.
const DASH_MM: f64 = 5.0;
const GAP_MM: f64 = 0.6;
const DOT_MM: f64 = 0.3;
const SHORT_MM: f64 = 12.0;
/// Along or square to the view: the sine left.
const SQUARE: f64 = 1e-6;

/// A hole's axis as a view sees it, in the view's frame (model units).
pub(super) struct Axis {
    /// Its placed part and the edges around it.
    part: u32,
    edges: Vec<u32>,
    seen: Seen,
}

#[derive(Clone, Copy)]
enum Seen {
    End { centre: DVec2, radius: f64 },
    Side(DVec2, DVec2),
}

/// The axes of the holes of `placed` that view `r` sees from their end or their side; none in
/// perspective.
pub(super) fn axes_of(placed: &[PlacedPart], r: &Resolved<'_>) -> Vec<Axis> {
    if r.perspective.is_some() {
        return Vec::new();
    }
    // A shape placed many times is read once.
    let mut read = HashMap::new();
    let mut out = Vec::new();
    for (part, p) in placed.iter().enumerate() {
        let holes = read.entry(Arc::as_ptr(&p.shape)).or_insert_with(|| p.shape.round_holes());
        for h in holes.iter() {
            let [a, b] = h.ends.map(|q| r.frame.project(p.transform.transform_point3(q)));
            let along = (b - a).normalize_or_zero();
            let seen = if along.truncate().length() < SQUARE {
                Seen::End { centre: a.truncate(), radius: h.radius }
            } else if along.z.abs() < SQUARE {
                Seen::Side(a.truncate(), b.truncate())
            } else {
                continue;
            };
            out.push(Axis { part: part as u32, edges: h.edges.clone(), seen });
        }
    }
    out
}

/// The strokes of `axes` on the sheet, as `sight` puts them there, within `clip`. `hidden`: the
/// view draws its hidden lines, every hole then has its axis; else those whose edges `lines` show,
/// seen from their end.
pub(super) fn strokes(
    axes: &[Axis],
    sight: &Sight,
    hidden: bool,
    lines: Option<&ViewLines>,
    clip: Option<(DVec2, DVec2)>,
) -> Vec<[DVec2; 2]> {
    let shown: HashSet<(u32, u32)> = match lines {
        Some(l) if !hidden => l.sources.iter().flatten().copied().collect(),
        _ => HashSet::new(),
    };
    let mut lines: Vec<(DVec2, DVec2)> = Vec::new();
    for a in axes {
        if !hidden && !a.edges.iter().any(|e| shown.contains(&(a.part, *e))) {
            continue;
        }
        match a.seen {
            Seen::End { centre, radius } => {
                for d in [DVec2::X, DVec2::Y] {
                    lines.push((sight.line_point(centre - d * radius), sight.line_point(centre + d * radius)));
                }
            }
            Seen::Side(p, q) if hidden => lines.push((sight.line_point(p), sight.line_point(q))),
            Seen::Side(..) => {}
        }
    }
    let cut = joined(lines).into_iter().flat_map(|(a, b)| dashes(a, b));
    match clip {
        Some((lo, hi)) => cut.filter_map(|[a, b]| clip_segment(a, b, lo, hi)).map(|(a, b)| [a, b]).collect(),
        None => cut.collect(),
    }
}

/// `lines` each going `PAST_MM` past its ends, those that then meet along one line being one: the
/// holes one behind the other, a hole across from another.
fn joined(lines: Vec<(DVec2, DVec2)>) -> Vec<(DVec2, DVec2)> {
    let key = |v: f64, step: f64| (v / step).round() as i64;
    // From where to where along its direction, which way, how far off the origin.
    type Along = (f64, f64, DVec2, DVec2);
    let mut along: BTreeMap<(i64, i64, i64), Vec<Along>> = BTreeMap::new();
    for (a, b) in lines {
        let mut d = (b - a).normalize_or(DVec2::X);
        if d.x < -SQUARE || (d.x.abs() <= SQUARE && d.y < 0.0) {
            d = -d;
        }
        let off = d.perp() * a.dot(d.perp());
        let (s, t) = (a.dot(d), b.dot(d));
        let line = (key(d.x, 1e-6), key(d.y, 1e-6), key(a.dot(d.perp()), 1e-3));
        along.entry(line).or_default().push((s.min(t) - PAST_MM, s.max(t) + PAST_MM, d, off));
    }
    let mut out = Vec::new();
    for mut spans in along.into_values() {
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut spans = spans.into_iter();
        let Some(mut now) = spans.next() else { continue };
        let put = |(s, t, d, off): (f64, f64, DVec2, DVec2)| (off + d * s, off + d * t);
        for next in spans {
            if next.0 <= now.1 {
                now.1 = now.1.max(next.1);
            } else {
                out.push(put(std::mem::replace(&mut now, next)));
            }
        }
        out.push(put(now));
    }
    out
}

/// The long and dotted line from `a` to `b`, alike from both ends, a long dash in its middle; a
/// short one in one stroke.
fn dashes(a: DVec2, b: DVec2) -> Vec<[DVec2; 2]> {
    let length = a.distance(b);
    if length < SHORT_MM {
        return vec![[a, b]];
    }
    let between = 2.0 * GAP_MM + DOT_MM;
    // An odd count of long dashes, the nearest their length.
    let pairs = (((length + between) / (DASH_MM + between) - 1.0) / 2.0).round().max(1.0);
    let count = 2.0 * pairs + 1.0;
    let dash = (length - (count - 1.0) * between) / count;
    let d = (b - a) / length;
    let mut out = Vec::new();
    for i in 0..count as usize {
        let s = i as f64 * (dash + between);
        out.push([a + d * s, a + d * (s + dash)]);
        if i + 1 < count as usize {
            let dot = s + dash + GAP_MM;
            out.push([a + d * dot, a + d * (dot + DOT_MM)]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use skraft_model::{Direction, Frame};

    #[test]
    fn a_long_axis_is_dashed_from_its_middle_a_short_one_whole() {
        assert_eq!(dashes(DVec2::ZERO, DVec2::X * 8.0).len(), 1);
        let long = dashes(DVec2::ZERO, DVec2::X * 60.0);
        assert!((long[0][0].x, long[long.len() - 1][1].x) == (0.0, 60.0), "{long:?}");
        assert!(long.iter().any(|[a, b]| ((a.x + b.x) / 2.0 - 30.0).abs() < 1e-9 && b.x - a.x > 3.0), "a dash in the middle: {long:?}");
    }

    #[test]
    fn axes_that_meet_are_one() {
        let x = |a: f64, b: f64, y: f64| (DVec2::new(a, y), DVec2::new(b, y));
        let got = joined(vec![x(0.0, 5.0, 1.0), x(5.0, 0.0, 1.0), x(7.0, 9.0, 1.0), x(20.0, 22.0, 1.0), x(0.0, 5.0, 2.0)]);
        assert_eq!(got.len(), 3, "{got:?}");
        assert!(got[0].0.distance(DVec2::new(-1.5, 1.0)) < 1e-9 && got[0].1.distance(DVec2::new(10.5, 1.0)) < 1e-9, "{got:?}");
    }

    #[test]
    fn a_hole_has_its_axis_where_it_is_seen() {
        let axis = |edge, seen| Axis { part: 0, edges: vec![edge], seen };
        let end = |x| Seen::End { centre: DVec2::new(x, 0.0), radius: 2.0 };
        let axes = [axis(1, end(0.0)), axis(2, end(50.0)), axis(1, Seen::Side(DVec2::new(0.0, 30.0), DVec2::new(5.0, 30.0)))];
        let sight = Sight::parallel(Frame::of(Direction::Top));
        assert_eq!(strokes(&axes, &sight, true, None, None).len(), 5, "hidden lines drawn, all have theirs");
        let lines = ViewLines { visible: vec![vec![]], sources: vec![Some((0, 1))], ..Default::default() };
        assert_eq!(strokes(&axes, &sight, false, Some(&lines), None).len(), 2, "the one hole seen, from its end");
        assert!(strokes(&axes, &sight, false, None, None).is_empty(), "nothing known yet");
        let clip = Some((DVec2::splat(-1.0), DVec2::splat(1.0)));
        assert!(strokes(&axes, &sight, true, None, clip).iter().flatten().all(|p| p.abs().max_element() <= 1.0 + 1e-9));
    }
}
