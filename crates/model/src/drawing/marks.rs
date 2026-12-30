//! The marks of a view's parts (docs/ui/drawing.md#part-marks): each part's number in a bubble
//! outside the view's frame, a leader to the part. OpenCutList's pins laid out along the four
//! sides of its frame (`viewer.js`, `fnLayoutAutoPins`), here around the view's, in paper
//! millimetres: in the circular order of what they name, so that the leaders do not cross.

use std::collections::BTreeMap;

use glam::{DVec2, DVec3};
use serde::{Deserialize, Serialize};

use super::Resolved;
use super::dims::{Sight, text_width};
use crate::cutlist::Group;
use crate::{EntityPath, FastMap, Id, PartsGroup, PlacedPart};

/// The default text height of a view's marks (paper millimetres).
pub const MARK_TEXT_MM: f64 = 3.0;

/// The marks of the parts a view shows, one element a view.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Marks {
    pub view: Id,
    /// A mark a part, on its foremost occurrence, not one an occurrence.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub one_per_part: bool,
    /// The part's name after its number.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub named: bool,
    /// Its material's colour in the bubble.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub coloured: bool,
    /// The groups marked of what its view shows ([`crate::cutlist::kept`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<PartsGroup>,
    /// Its text's height (paper millimetres); none: [`MARK_TEXT_MM`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<f64>,
    /// The bubbles put by hand.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub moved: Vec<MovedMark>,
}

/// A bubble put by hand: the occurrence it marks, its middle from where its view stands (paper
/// millimetres).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MovedMark {
    pub of: EntityPath,
    pub at: DVec2,
}

impl Marks {
    pub fn new(view: Id) -> Self {
        Marks { view, one_per_part: false, named: false, coloured: false, groups: Vec::new(), text: None, moved: Vec::new() }
    }

    pub fn text_mm(&self) -> f64 {
        self.text.unwrap_or(MARK_TEXT_MM)
    }

    /// The bubbles of `marks` ([`marks`]) put by hand where they were put, the others staying.
    pub fn put(&self, marks: &mut [PartMark]) {
        for m in &self.moved {
            if let Some(x) = marks.iter_mut().find(|x| x.of == m.of) {
                x.at = m.at;
            }
        }
    }

    /// These with `mark`'s bubble put at `at`, from where its view stands.
    pub fn with_moved(&self, mark: &PartMark, at: DVec2) -> Marks {
        let mut out = self.clone();
        out.moved.retain(|m| m.of != mark.of);
        out.moved.push(MovedMark { of: mark.of.clone(), at });
        out
    }
}

/// A mark as drawn, from where its view stands (paper millimetres).
#[derive(Clone, Debug, PartialEq)]
pub struct PartMark {
    /// The occurrence it is on.
    pub of: EntityPath,
    pub text: String,
    /// What its bubble is filled with: its part's material, when they are coloured.
    pub material: Option<Id>,
    /// The point of the part it shows.
    pub anchor: DVec2,
    /// Its bubble's middle and size, round when `round`.
    pub at: DVec2,
    pub size: DVec2,
    pub round: bool,
}

impl PartMark {
    /// Where its leader leaves its bubble; none when its part is under it.
    pub fn leader_start(&self) -> Option<DVec2> {
        let d = self.anchor - self.at;
        let half = self.size / 2.0;
        let k = if self.round { half.x / d.length().max(1e-9) } else { (half.x / d.x.abs().max(1e-9)).min(half.y / d.y.abs().max(1e-9)) };
        (k < 1.0).then(|| self.at + d * k)
    }

    /// Is `p` on its bubble?
    pub fn holds(&self, p: DVec2) -> bool {
        let d = (p - self.at).abs();
        if self.round { d.length() <= self.size.x / 2.0 } else { d.cmple(self.size / 2.0).all() }
    }
}

/// The frame of a view marked, on the sheet, and how far out of it its outline is: the bubbles
/// stand outside both.
#[derive(Clone, Copy, Debug)]
pub struct MarkedFrame {
    pub lo: DVec2,
    pub hi: DVec2,
    pub outline: f64,
}

/// What a mark is of on the sheet: its anchor, the half axes of its part's box, its bubble.
#[derive(Clone, Copy, Debug)]
struct Item {
    anchor: DVec2,
    axes: [DVec2; 3],
    size: DVec2,
}

/// The marks of what view `r` shows (`placed`, its subject's box centred at `centre`), of the
/// parts list's rows marked `groups`; `frame` its frame. `box_of` gives a part's box. The parts
/// off the frame have none. All where they stand by themselves: [`Marks::put`] moves those put
/// by hand.
pub fn marks(
    r: &Resolved<'_>,
    centre: DVec2,
    frame: &MarkedFrame,
    placed: &[PlacedPart],
    groups: &[&Group],
    m: &Marks,
    box_of: impl Fn(&PlacedPart) -> Option<(DVec3, DVec3)>,
) -> Vec<PartMark> {
    let sight = Sight::of(&Resolved { at: DVec2::ZERO, ..r.clone() }, centre);
    let (lo, hi) = (frame.lo - r.at, frame.hi - r.at);
    let h = m.text_mm();
    // What each row's occurrence shows: its own part, or those of the module bought.
    let mut rows: FastMap<Vec<Id>, (usize, usize)> = FastMap::default();
    for (g, group) in groups.iter().enumerate() {
        for (k, row) in group.rows.iter().enumerate() {
            rows.extend(row.paths.iter().map(|p| (p.chain().collect(), (g, k))));
        }
    }
    let mut boxes: BTreeMap<(usize, usize, Vec<Id>), Vec<&PlacedPart>> = BTreeMap::new();
    for p in placed {
        let chain: Vec<Id> = p.path.chain().collect();
        if let Some((n, (g, k))) = (1..=chain.len()).find_map(|n| Some((n, *rows.get(&chain[..n])?))) {
            boxes.entry((g, k, chain[..n].to_vec())).or_default().push(p);
        }
    }
    struct Seen {
        item: Item,
        mark: PartMark,
        depth: f64,
        row: (usize, usize),
    }
    let mut seen: Vec<Seen> = Vec::new();
    for ((g, k, chain), parts) in &boxes {
        let row = &groups[*g].rows[*k];
        let Some((middle, axes)) = middle_of(parts, &box_of) else { continue };
        if !sight.seen(middle) {
            continue;
        }
        let anchor = sight.on_sheet(middle);
        if anchor.cmplt(lo).any() || anchor.cmpgt(hi).any() {
            continue;
        }
        let axes = axes.map(|a| if sight.seen(middle + a) { sight.on_sheet(middle + a) - anchor } else { DVec2::ZERO });
        let Some(of) = EntityPath::from_chain(chain) else { continue };
        let text = if m.named { format!("{} · {}", row.number_text(), row.name) } else { row.number_text() };
        let width = text_width(&text, h) + 0.9 * h;
        let size = if m.named { DVec2::new(width, 1.7 * h) } else { DVec2::splat(width.max(1.9 * h)) };
        let material = row.material.filter(|_| m.coloured);
        let mark = PartMark { of, text, material, anchor, at: anchor, size, round: !m.named };
        seen.push(Seen { item: Item { anchor, axes, size }, mark, depth: sight.depth(middle), row: (*g, *k) });
    }
    if m.one_per_part {
        let mut front: FastMap<(usize, usize), (f64, usize)> = FastMap::default();
        for (i, s) in seen.iter().enumerate() {
            let f = front.entry(s.row).or_insert((s.depth, i));
            if s.depth < f.0 - 1e-6 {
                *f = (s.depth, i);
            }
        }
        let kept: Vec<usize> = front.values().map(|f| f.1).collect();
        let mut i = 0;
        seen.retain(|_| {
            i += 1;
            kept.contains(&(i - 1))
        });
    }
    let around = DVec2::splat(frame.outline);
    let laid = lay_out((lo - around, hi + around), &seen.iter().map(|s| s.item).collect::<Vec<_>>(), h);
    seen.into_iter().zip(laid).map(|(s, (anchor, at))| PartMark { anchor, at, ..s.mark }).collect()
}

/// The middle of the box of `parts` and its half axes, in the subject's axes: one part's own
/// box, several's along the subject's.
fn middle_of(parts: &[&PlacedPart], box_of: &impl Fn(&PlacedPart) -> Option<(DVec3, DVec3)>) -> Option<(DVec3, [DVec3; 3])> {
    if let [p] = parts {
        let (lo, hi) = box_of(p)?;
        let half = (hi - lo) / 2.0;
        let axes = [DVec3::X * half.x, DVec3::Y * half.y, DVec3::Z * half.z].map(|a| p.transform.transform_vector3(a));
        return Some((p.transform.transform_point3((lo + hi) / 2.0), axes));
    }
    let boxes = parts.iter().filter_map(|p| box_of(p).map(|(lo, hi)| crate::kernel::placed_bounds(&p.transform, lo, hi)));
    let (lo, hi) = boxes.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))?;
    let half = (hi - lo) / 2.0;
    Some(((lo + hi) / 2.0, [DVec3::X * half.x, DVec3::Y * half.y, DVec3::Z * half.z]))
}

/// The room between the frame and the bubbles, and between two bubbles, in text heights.
const MARGIN: f64 = 1.5;
const GAP: f64 = 0.5;
/// Two anchors nearer than this are at one place (text heights): each slides along its part.
const SAME_PLACE: f64 = 1.0;
/// A leader nearer than this to the horizontal or the vertical (degrees) is taken for an edge.
const AXIS_ANGLE: f64 = 8.0;
const UNCROSS_PASSES: usize = 20;
/// How much larger the ring of bubbles is made at a time when they do not fit, and how often.
const GROWTH: f64 = 1.15;
const GROWTHS: usize = 40;

/// Where `items`' leaders point and their bubbles stand around `frame`, for a text `h` high.
fn lay_out(frame: (DVec2, DVec2), items: &[Item], h: f64) -> Vec<(DVec2, DVec2)> {
    if items.is_empty() {
        return Vec::new();
    }
    let anchors = spread(items, h);
    let widest = items.iter().fold(DVec2::ZERO, |a, i| a.max(i.size));
    let mut room = widest + DVec2::splat(MARGIN * h);
    let half = ((frame.1 - frame.0) / 2.0).max(DVec2::splat(1e-6));
    let middle = (frame.0 + frame.1) / 2.0;
    for _ in 0..GROWTHS {
        let mut ring = Ring::new(middle, half + room, items, &anchors, GAP * h);
        if ring.fits() {
            ring.place();
            return ring.done();
        }
        room = (half + room) * GROWTH - half;
    }
    let mut ring = Ring::new(middle, half + room, items, &anchors, GAP * h);
    ring.place();
    ring.done()
}

/// The items' anchors, those at one place slid along the longest axis of their parts on the
/// sheet, inside their boxes.
fn spread(items: &[Item], h: f64) -> Vec<DVec2> {
    let mut cluster: Vec<usize> = (0..items.len()).collect();
    fn root(c: &mut [usize], mut i: usize) -> usize {
        while c[i] != i {
            c[i] = c[c[i]];
            i = c[i];
        }
        i
    }
    for i in 0..items.len() {
        for j in i + 1..items.len() {
            if (items[i].anchor - items[j].anchor).abs().max_element() < SAME_PLACE * h {
                let (a, b) = (root(&mut cluster, i), root(&mut cluster, j));
                cluster[a] = b;
            }
        }
    }
    let mut members: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in 0..items.len() {
        members.entry(root(&mut cluster, i)).or_default().push(i);
    }
    let mut out: Vec<DVec2> = items.iter().map(|i| i.anchor).collect();
    for list in members.values().filter(|l| l.len() > 1) {
        for (k, &i) in list.iter().enumerate() {
            let axis = items[i].axes.into_iter().max_by(|a, b| a.length().total_cmp(&b.length())).unwrap_or_default();
            // Always along it the same way, whatever the part's own.
            let axis = if axis.x < -1e-9 || (axis.x.abs() <= 1e-9 && axis.y < 0.0) { -axis } else { axis };
            out[i] += axis * (((k as f64 + 0.5) / list.len() as f64 * 2.0 - 1.0) * 0.8);
        }
    }
    out
}

/// The four sides the bubbles stand along: top, right, bottom, left, clockwise, each with its own
/// coordinate growing clockwise. In axes whose origin is the ring's top left corner, y down.
struct Ring<'a> {
    corner: DVec2,
    size: DVec2,
    items: &'a [Item],
    anchors: Vec<DVec2>,
    gap: f64,
    sides: [Vec<usize>; 4],
    /// Each side's distribution of its ends.
    modes: [usize; 4],
    /// Each item's side, its rank there, its bubble's middle.
    slots: Vec<(usize, usize, DVec2)>,
    spans: [(f64, f64); 4],
}

impl<'a> Ring<'a> {
    fn new(middle: DVec2, half: DVec2, items: &'a [Item], anchors: &[DVec2], gap: f64) -> Ring<'a> {
        let corner = DVec2::new(middle.x - half.x, middle.y + half.y);
        let size = half * 2.0;
        let anchors: Vec<DVec2> = anchors.iter().map(|a| DVec2::new(a.x - corner.x, corner.y - a.y)).collect();
        let highest = items.iter().map(|i| i.size.y).fold(0.0, f64::max);
        // The corners are the rows' above and below.
        let (v0, v1) = (highest + gap, size.y - highest - gap);
        let spans = [(0.0, size.x), (v0, v1), (0.0, size.x), (v0, v1)];
        let slots = vec![(0, 0, DVec2::ZERO); items.len()];
        let mut ring = Ring { corner, size, items, anchors, gap, sides: Default::default(), modes: [0; 4], slots, spans };
        ring.share();
        ring
    }

    fn extent(&self, i: usize, side: usize) -> f64 {
        if side.is_multiple_of(2) { self.items[i].size.x } else { self.items[i].size.y }
    }

    /// Where item `i` would stand along `side`: level with its anchor.
    fn desired(&self, i: usize, side: usize) -> f64 {
        let a = self.anchors[i];
        [a.x, a.y, self.size.x - a.x, self.size.y - a.y][side]
    }

    /// The room left along `side`.
    fn free(&self, side: usize) -> f64 {
        let list = &self.sides[side];
        let need: f64 = list.iter().map(|&i| self.extent(i, side)).sum();
        self.spans[side].1 - self.spans[side].0 - need - self.gap * list.len().saturating_sub(1) as f64
    }

    fn fits(&self) -> bool {
        (0..4).all(|s| self.sides[s].is_empty() || self.free(s) >= 0.0)
    }

    /// Each item on the side its anchor is toward from the anchors' middle; a side too full gives
    /// its ends to its neighbours.
    fn share(&mut self) {
        let lo = self.anchors.iter().copied().fold(DVec2::INFINITY, DVec2::min);
        let hi = self.anchors.iter().copied().fold(DVec2::NEG_INFINITY, DVec2::max);
        let c = ((lo + hi) / 2.0).clamp(DVec2::ZERO, self.size);
        let turn = |p: DVec2| (p - c).y.atan2((p - c).x);
        let from = turn(DVec2::ZERO);
        let key = |p: DVec2| (turn(p) - from).rem_euclid(std::f64::consts::TAU);
        let corners = [key(DVec2::new(self.size.x, 0.0)), key(self.size), key(DVec2::new(0.0, self.size.y))];
        for i in 0..self.items.len() {
            let k = key(self.anchors[i]);
            let side = corners.iter().position(|c| k < *c).unwrap_or(3);
            self.sides[side].push(i);
        }
        for s in 0..4 {
            let mut list = std::mem::take(&mut self.sides[s]);
            list.sort_by(|&a, &b| self.desired(a, s).total_cmp(&self.desired(b, s)).then(a.cmp(&b)));
            self.sides[s] = list;
        }
        for _ in 0..self.items.len() * 4 {
            let Some((side, free)) = (0..4)
                .map(|s| (s, self.free(s)))
                .filter(|(s, f)| *f < 0.0 && !self.sides[*s].is_empty())
                .min_by(|a, b| a.1.total_cmp(&b.1))
            else {
                break;
            };
            let (prev, next) = ((side + 3) % 4, (side + 1) % 4);
            let (first, last) = (self.sides[side][0], self.sides[side][self.sides[side].len() - 1]);
            let left = self.free(prev) - self.extent(first, prev) - self.gap;
            let right = self.free(next) - self.extent(last, next) - self.gap;
            if left.max(right) <= free {
                break;
            }
            if left >= right {
                self.sides[side].remove(0);
                self.sides[prev].push(first);
            } else {
                self.sides[side].pop();
                self.sides[next].insert(0, last);
            }
        }
    }

    /// The middle of item `i`'s bubble at `u` along `side`.
    fn at(&self, i: usize, side: usize, u: f64) -> DVec2 {
        let half = self.items[i].size / 2.0;
        match side {
            0 => DVec2::new(u, half.y),
            1 => DVec2::new(self.size.x - half.x, u),
            2 => DVec2::new(self.size.x - u, self.size.y - half.y),
            _ => DVec2::new(half.x, self.size.y - u),
        }
    }

    /// Where `side`'s bubbles stand along it, the same room between two: as much at its ends
    /// (`mode` 0), half (1), none (2). One alone: in its middle (0), else just off its anchor's
    /// level, one way (1) or the other (2).
    fn along(&self, side: usize, mode: usize) -> Vec<f64> {
        let list = &self.sides[side];
        let (lo, hi) = self.spans[side];
        let n = list.len() as f64;
        let extents: f64 = list.iter().map(|&i| self.extent(i, side)).sum();
        let free = hi - lo - extents;
        if let ([i], true, true) = (list.as_slice(), free >= 0.0, mode > 0) {
            let half = self.extent(*i, side) / 2.0;
            let level = self.desired(*i, side);
            let off = self.at(*i, side, level).distance(self.anchors[*i]) * (AXIS_ANGLE * 1.5).to_radians().tan();
            return vec![(level + if mode == 1 { off } else { -off }).clamp(lo + half, hi - half)];
        }
        let (space, mut u) = if free < 0.0 || mode == 2 {
            if list.len() > 1 { (free / (n - 1.0), lo) } else { (0.0, lo + free / 2.0) }
        } else if mode == 1 {
            (free / n, lo + free / n / 2.0)
        } else {
            (free / (n + 1.0), lo + free / (n + 1.0))
        };
        list.iter()
            .map(|&i| {
                let e = self.extent(i, side);
                let middle = u + e / 2.0;
                u += e + space;
                middle
            })
            .collect()
    }

    /// How many of `side`'s leaders are too near an axis, less the smallest angle (degrees / 90):
    /// negative, none is.
    fn score(&self, side: usize, us: &[f64]) -> f64 {
        let (mut count, mut least) = (0.0, 45.0f64);
        for (&i, u) in self.sides[side].iter().zip(us) {
            let d = (self.at(i, side, *u) - self.anchors[i]).abs();
            if d.max_element() < 1e-6 {
                continue;
            }
            let a = d.y.atan2(d.x).to_degrees();
            let angle = a.min(90.0 - a);
            if angle < AXIS_ANGLE {
                count += 1.0;
            }
            least = least.min(angle);
        }
        count - least / 90.0
    }

    fn place_side(&mut self, side: usize) {
        if self.sides[side].is_empty() {
            return;
        }
        if self.sides[side].len() == 1 && self.score(side, &self.along(side, 0)) < 0.0 {
            self.modes[side] = 0;
        }
        let mut us = self.along(side, self.modes[side]);
        if self.score(side, &us) >= 0.0 {
            let mut best = f64::INFINITY;
            for mode in 0..3 {
                let tried = self.along(side, mode);
                let score = self.score(side, &tried);
                if score < best - 1e-6 {
                    (best, self.modes[side], us) = (score, mode, tried);
                }
            }
        }
        for (rank, u) in us.into_iter().enumerate() {
            let i = self.sides[side][rank];
            self.slots[i] = (side, rank, self.at(i, side, u));
        }
    }

    /// Each side's bubbles placed, then two whose leaders cross swapped, while some do.
    fn place(&mut self) {
        for s in 0..4 {
            self.place_side(s);
        }
        let turn = |a: DVec2, b: DVec2, c: DVec2| (b - a).perp_dot(c - a);
        for _ in 0..UNCROSS_PASSES {
            let mut swapped = false;
            for i in 0..self.items.len() {
                for j in i + 1..self.items.len() {
                    let (a, p, b, q) = (self.anchors[i], self.slots[i].2, self.anchors[j], self.slots[j].2);
                    if turn(a, p, b) * turn(a, p, q) < 0.0 && turn(b, q, a) * turn(b, q, p) < 0.0 {
                        let ((s, k, _), (t, l, _)) = (self.slots[i], self.slots[j]);
                        self.sides[s][k] = j;
                        self.sides[t][l] = i;
                        self.place_side(s);
                        if t != s {
                            self.place_side(t);
                        }
                        swapped = true;
                    }
                }
            }
            if !swapped {
                break;
            }
        }
    }

    /// The anchors and bubbles' middles, on the sheet.
    fn done(self) -> Vec<(DVec2, DVec2)> {
        let back = |p: DVec2| DVec2::new(self.corner.x + p.x, self.corner.y - p.y);
        self.anchors.iter().zip(&self.slots).map(|(a, s)| (back(*a), back(s.2))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(x: f64, y: f64) -> Item {
        Item { anchor: DVec2::new(x, y), axes: [DVec2::X * 20.0, DVec2::Y * 2.0, DVec2::ZERO], size: DVec2::splat(6.0) }
    }

    fn crossings(laid: &[(DVec2, DVec2)]) -> usize {
        let turn = |a: DVec2, b: DVec2, c: DVec2| (b - a).perp_dot(c - a);
        let mut n = 0;
        for (i, (a, p)) in laid.iter().enumerate() {
            for (b, q) in &laid[i + 1..] {
                n += usize::from(turn(*a, *p, *b) * turn(*a, *p, *q) < 0.0 && turn(*b, *q, *a) * turn(*b, *q, *p) < 0.0);
            }
        }
        n
    }

    /// Bubbles outside the frame, none on another, no leader crossing another, for grids and
    /// scattered anchors, few or many.
    #[test]
    fn the_bubbles_stand_around_the_frame_their_leaders_apart() {
        let frame = (DVec2::ZERO, DVec2::new(120.0, 80.0));
        for n in [1usize, 2, 3, 7, 16, 40, 90] {
            let items: Vec<Item> =
                (0..n).map(|k| item((k as f64 * 47.3 + 11.0) % 118.0 + 1.0, (k as f64 * 29.9 + 17.0) % 78.0 + 1.0)).collect();
            let laid = lay_out(frame, &items, 3.0);
            for (k, (a, p)) in laid.iter().enumerate() {
                let clear = (DVec2::ZERO - *p).max(*p - frame.1).max_element();
                assert!(clear > 3.0, "{n}: bubble {k} at {p} is on the view");
                assert!(n > 40 || *a == items[k].anchor || items.iter().filter(|i| i.anchor.distance(items[k].anchor) < 5.0).count() > 1);
                for (_, q) in &laid[k + 1..] {
                    assert!((*p - *q).abs().max_element() > 5.9, "{n}: two bubbles at {p} and {q}");
                }
            }
            assert_eq!(crossings(&laid), 0, "{n} marks");
        }
    }

    #[test]
    fn parts_at_one_place_are_shown_apart() {
        let items = [item(60.0, 40.0), item(60.2, 40.0), item(60.0, 40.1)];
        let laid = lay_out((DVec2::ZERO, DVec2::new(120.0, 80.0)), &items, 3.0);
        assert!(laid[0].0.distance(laid[1].0) > 5.0 && laid[1].0.distance(laid[2].0) > 5.0, "{laid:?}");
        assert!(laid.iter().all(|(a, _)| (a.x - 60.0).abs() < 20.0), "inside their parts");
    }

    /// A leader straight up would be read as an edge.
    #[test]
    fn a_leader_keeps_off_the_axes() {
        for x in [60.0, 59.0, 63.0] {
            let laid = lay_out((DVec2::ZERO, DVec2::new(120.0, 80.0)), &[item(x, 40.0)], 3.0);
            let d = (laid[0].1 - laid[0].0).abs();
            let angle = d.y.atan2(d.x).to_degrees();
            assert!(angle.min(90.0 - angle) >= AXIS_ANGLE - 1e-6, "{angle} from {x}");
        }
    }
}
