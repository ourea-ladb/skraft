//! The machinings of a part a view shows (docs/ui/drawing.md#machining-dimensions): what each is,
//! in words; where they all are, as dimensions from the view's bottom left corner.

use glam::{DVec2, DVec3};
use skraft_i18n::{t, tp};

use super::Resolved;
use super::dims::{run_room, text_width};
use super::overall::farthest;
use super::view::Side;
use crate::kernel::hollows::{Form, Hollow, Slot, ViewAxes};
use crate::kernel::topo::EdgeShape;
use crate::{Anchor, DimKind, Dimension, Document, Entity, Frame, Id, Orient, PlacedPart, Units};

/// Two places nearer than this are one, two steps as near are equal (mm).
const LEVEL: f64 = 1e-2;
/// Holes in line at an equal step, this many at least, are one series.
const SERIES: usize = 3;
/// A closed slot this much longer than wide is a groove, not a pocket.
const LONG: f64 = 10.0;
/// From a row of series to the next, and what is left past the values of a run, on a text of the
/// default height (paper millimetres).
const ROW_MM: f64 = 7.0;
const PAST_RUN_MM: f64 = 2.0;
/// Between two notes on a row, from a row to the next (the same).
const NOTE_GAP_MM: f64 = 5.0;
const NOTE_ROW_MM: f64 = 6.0;
/// How far off the view the first row of notes is, its text's middle (the same).
const NOTE_OFF_MM: f64 = 11.0;

/// A view's axes, `frame`'s, to read what is hollowed out toward its eye.
pub(super) fn axes(frame: &Frame) -> ViewAxes {
    ViewAxes { x: frame.right, y: frame.up, toward: -frame.forward }
}

/// Is `h` cut through, its rectangle seen in the outline: a notch, a rectangular opening? Dimensioned
/// as the outline is, by where its sides are, without a note.
fn in_outline(h: &Hollow) -> bool {
    h.depth.is_none() && matches!(&h.form, Form::Slot(s) if s.plain)
}

/// What `h` is, written once for `count` of them: « 16 × Ø5 prof. 12 mm ».
pub(super) fn note_text(h: &Hollow, count: usize, units: &Units) -> String {
    let (number, unit) = (|v: f64| units.number(v), units.suffix());
    let text = match (&h.form, h.depth) {
        (Form::Round { radius, .. }, Some(d)) => {
            t!("drawing.machining.hole", size = number(2.0 * radius), depth = format!("{}{unit}", number(d)))
        }
        (Form::Round { radius, .. }, None) => t!("drawing.machining.hole_through", size = format!("{}{unit}", number(2.0 * radius))),
        (Form::Slot(s), None) if s.sides.iter().any(|s| s.open) => {
            let size = slot_size(s, false, &number);
            tp!("drawing.machining.notch", count, size = format!("{size}{unit}"))
        }
        (Form::Slot(s), None) if s.plain => {
            let size = slot_size(s, false, &number);
            tp!("drawing.machining.opening", count, size = format!("{size}{unit}"))
        }
        (Form::Slot(_), None) => tp!("drawing.machining.opening_shaped", count),
        (Form::Slot(s), Some(d)) => {
            let (kind, through) = slot_kind(s);
            let size = if s.plain { format!(" {}", slot_size(s, through, &number)) } else { String::new() };
            let depth = format!("{}{unit}", number(d));
            match kind {
                SlotKind::Groove => tp!("drawing.machining.groove", count, size = size, depth = depth),
                SlotKind::Rabbet => tp!("drawing.machining.rabbet", count, size = size, depth = depth),
                SlotKind::Pocket => tp!("drawing.machining.pocket", count, size = size, depth = depth),
            }
        }
    };
    let text = if count > 1 && matches!(h.form, Form::Round { .. }) { format!("{count} × {text}") } else { text };
    if h.toward { text } else { format!("{text} {}", t!("drawing.machining.far_side")) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SlotKind {
    Groove,
    Rabbet,
    Pocket,
}

/// What slot `s` is, and whether it runs out at both ends.
fn slot_kind(s: &Slot) -> (SlotKind, bool) {
    let open = s.sides.map(|s| s.open);
    let size = s.max - s.min;
    let along = long_axis(s);
    let (from, to) = (open[2 * along], open[2 * along + 1]);
    let kind = if open[2 * (1 - along)] || open[2 * (1 - along) + 1] {
        SlotKind::Rabbet
    } else if from || to || size[along] >= LONG * size[1 - along] {
        SlotKind::Groove
    } else {
        SlotKind::Pocket
    };
    (kind, from && to)
}

/// The axis slot `s` runs along (0 across, 1 up): the one it runs out of both ways, else its
/// longer one.
fn long_axis(s: &Slot) -> usize {
    let through = |k: usize| s.sides[2 * k].open && s.sides[2 * k + 1].open;
    match (through(0), through(1)) {
        (true, false) => 0,
        (false, true) => 1,
        _ => usize::from(s.max.y - s.min.y > s.max.x - s.min.x),
    }
}

/// Slot `s`'s size: its width alone when it runs `through` at both ends, else its length too.
fn slot_size(s: &Slot, through: bool, number: &impl Fn(f64) -> String) -> String {
    let (size, k) = (s.max - s.min, long_axis(s));
    if through { number(size[1 - k]) } else { format!("{} × {}", number(size[k]), number(size[1 - k])) }
}

/// What is written of the machinings of a part, and where.
#[derive(Clone, Debug, Default)]
pub struct Machinings {
    /// Where they are across the view, and up.
    pub across: Option<Places>,
    pub up: Option<Places>,
    /// What they are, one of each sort, from left to right.
    pub notes: Vec<Note>,
}

/// Where machinings are along one of the sheet's axes, from the view's left or bottom.
#[derive(Clone, Debug)]
pub struct Places {
    from: Anchor,
    points: Vec<Anchor>,
    series: Vec<Vec<Anchor>>,
    orient: Orient,
    /// The way their lines are off the view: 1 up or right, -1 down or left.
    way: f64,
    /// The width of the values written, their text 1 mm high.
    widest: f64,
}

/// A sort of machining, written by one of them.
#[derive(Clone, Debug)]
pub struct Note {
    edge: Anchor,
    /// The point it is hung by, in the view's frame (model units).
    pub at: DVec2,
    text: String,
}

/// What of a part's machinings a view tells, and where it writes it.
#[derive(Clone, Copy, Debug)]
pub struct Telling {
    /// The side the places across the view are written on, above or below it; those up are at its
    /// left.
    pub across: Side,
    /// Its notes below it, or above.
    pub below: bool,
    /// Seen from an edge of the part, its thickness along this axis (0 across, 1 up): only what
    /// goes into the edge, the rest told by the view of its face.
    pub edge: Option<usize>,
}

impl Places {
    /// How far off the view the lines past these go, theirs starting `off` millimetres of paper
    /// off it, their text `text_mm` high.
    pub fn past(&self, off: f64, text_mm: f64) -> f64 {
        let k = text_mm / crate::DIM_TEXT_MM;
        let rows = off + self.series.len() as f64 * ROW_MM * k;
        if self.points.is_empty() { rows } else { rows + run_room(self.widest * text_mm, k) + PAST_RUN_MM * k }
    }

    /// Their dimensions on view `view`: each series, then the run of them all.
    pub fn dimensions(self, view: Id, off: f64, text_mm: f64) -> Vec<Dimension> {
        let row = ROW_MM * text_mm / crate::DIM_TEXT_MM;
        let Places { from, points, series, orient, way, .. } = self;
        let last = (points, off + series.len() as f64 * row, false);
        let rows = series.into_iter().enumerate().map(|(i, s)| (s, off + i as f64 * row, true));
        // The run first: the others' texts are over its lines.
        std::iter::once(last)
            .chain(rows)
            .filter(|(points, ..)| !points.is_empty())
            .map(|(points, off, steps)| Dimension::new(view, DimKind::Run { from: from.clone(), points, orient, offset: way * off, steps }))
            .collect()
    }
}

/// Where the notes go off their views: their dimensions, and how much room they take past it.
pub struct NotesPlaced {
    pub dimensions: Vec<Dimension>,
    pub room: f64,
}

/// `notes`, each with its view and where what it tells is on the sheet, written `below` or above
/// `edge`, `text_mm` high, between `lo` and `hi` across the sheet: in as few rows as they fit in,
/// each the nearest it can be to what it tells.
pub fn notes_placed(mut notes: Vec<(Id, &Note, DVec2)>, (lo, hi): (f64, f64), (below, edge): (bool, f64), text_mm: f64) -> NotesPlaced {
    notes.sort_by(|a, b| a.2.x.total_cmp(&b.2.x));
    let k = text_mm / crate::DIM_TEXT_MM;
    let gap = NOTE_GAP_MM * k;
    let mut rows: Vec<Vec<(Id, &Note, DVec2, f64)>> = Vec::new();
    let mut used = f64::INFINITY;
    for (view, n, at) in notes {
        let w = text_width(&n.text, text_mm);
        if used + gap + w > hi - lo {
            rows.push(Vec::new());
            used = 0.0;
        } else {
            used += gap;
        }
        used += w;
        rows.last_mut().expect("a row").push((view, n, at, w));
    }
    let way = if below { -1.0 } else { 1.0 };
    let mut dimensions = Vec::new();
    for (r, row) in rows.iter().enumerate() {
        let middles = spread(&row.iter().map(|(.., at, w)| (at.x, *w)).collect::<Vec<_>>(), gap, (lo, hi));
        let y = edge + way * (NOTE_OFF_MM + r as f64 * NOTE_ROW_MM) * k;
        for ((view, n, at, _), x) in row.iter().zip(middles) {
            dimensions.push(Dimension::new(*view, DimKind::Note { on: n.edge.clone(), at: DVec2::new(x, y) - *at, text: None }));
        }
    }
    let room = if rows.is_empty() { 0.0 } else { (NOTE_OFF_MM + rows.len() as f64 * NOTE_ROW_MM) * k };
    NotesPlaced { dimensions, room }
}

/// Where the middles of what stands at `wanted` (its middle, its width), in order, go so that they
/// are `gap` apart, between `lo` and `hi` when there is room.
pub(super) fn spread(wanted: &[(f64, f64)], gap: f64, (lo, hi): (f64, f64)) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::with_capacity(wanted.len());
    let mut end = lo;
    for (at, w) in wanted {
        let start = end.max(at - w / 2.0);
        out.push(start + w / 2.0);
        end = start + w + gap;
    }
    // Back from the far end, those pushed past it.
    let mut end = hi;
    for (x, (_, w)) in out.iter_mut().zip(wanted).rev() {
        if *x + w / 2.0 <= end {
            break;
        }
        *x = end - w / 2.0;
        end = *x - w / 2.0 - gap;
    }
    out
}

/// A place along an axis, from the reference side.
struct Place {
    at: f64,
    anchor: Anchor,
}

impl Document {
    /// The machinings of `p`, the only part view `r` shows, that go along the view: where they are
    /// from its bottom left corner, and what they are, as `telling` says. Nothing on an axis whose reference side is on no vertex nor circle.
    pub fn machinings(&self, r: &Resolved<'_>, p: &PlacedPart, telling: Telling) -> Machinings {
        let f = &r.frame;
        let units = &self.settings().units;
        let mut hollows = p.shape.hollows(axes(f).within(&p.transform));
        // Into an edge: matter on both sides of it across the thickness.
        hollows.retain(|h| match (&h.form, telling.edge) {
            (Form::Slot(s), Some(k)) => h.depth.is_some() && !s.sides[2 * k].open && !s.sides[2 * k + 1].open,
            _ => true,
        });
        let flat = |q: DVec3| f.project(p.transform.transform_point3(q)).truncate();
        // Each with its words, those alike sharing them.
        let told: Vec<(&Hollow, String)> = hollows.iter().map(|h| (h, note_text(h, 1, units))).collect();
        let places = |k: usize, side: Side| -> Option<Places> {
            let along = if k == 0 { f.right } else { f.up };
            let out = Side::dir(side);
            let toward = f.right * out.x + f.up * out.y;
            let one = std::slice::from_ref(p);
            // The reference side is told by a vertex: a curved one's is a circle's own.
            let start = farthest(one, -along, toward, f.forward, &|_| None)?;
            let end = farthest(one, along, toward, f.forward, &|_| None)?.reach + start.reach;
            let from = self.anchor(p, start.entity, start.index, start.at)?;
            let zero = -start.reach;
            let (single, series) = self.places_along(p, &told, k, zero, along, &flat);
            let points: Vec<Place> = single.into_iter().filter(|x| x.at > LEVEL && x.at < end - LEVEL).collect();
            if points.is_empty() && series.is_empty() {
                return None;
            }
            let widest = points.iter().map(|x| text_width(&units.number(x.at), 1.0)).fold(0.0, f64::max);
            Some(Places {
                from,
                points: points.into_iter().map(|x| x.anchor).collect(),
                series,
                orient: if k == 0 { Orient::Horizontal } else { Orient::Vertical },
                way: out.x + out.y,
                widest,
            })
        };
        Machinings { across: places(0, telling.across), up: places(1, Side::Left), notes: self.notes(p, &told, telling.below, &flat) }
    }

    /// Along axis `k` of the view (`along` in its subject), from `zero`: where the machinings
    /// `told` are, each place once, a series by its first; and the series.
    fn places_along(
        &self,
        p: &PlacedPart,
        told: &[(&Hollow, String)],
        k: usize,
        zero: f64,
        along: DVec3,
        flat: &impl Fn(DVec3) -> DVec2,
    ) -> (Vec<Place>, Vec<Vec<Anchor>>) {
        let centres = p.shape.centres();
        // The holes alike and level across, together.
        let mut lines: Vec<(&str, f64, Vec<Place>)> = Vec::new();
        let mut single: Vec<Place> = Vec::new();
        for (h, text) in told {
            match &h.form {
                Form::Round { rim, centre, .. } => {
                    let Some(i) = centres.iter().position(|c| c.edges.contains(rim)) else { continue };
                    let Some(anchor) = self.anchor(p, Entity::Centre, i as u32, centres[i].point) else { continue };
                    let q = flat(*centre);
                    let place = Place { at: q[k] - zero, anchor };
                    match lines.iter_mut().find(|(t, o, _)| *t == text.as_str() && (*o - q[1 - k]).abs() < LEVEL) {
                        Some((.., l)) => l.push(place),
                        None => lines.push((text, q[1 - k], vec![place])),
                    }
                }
                Form::Slot(s) => single
                    .extend(self.slot_places(p, h, s, k, along).into_iter().map(|(q, anchor)| Place { at: flat(q)[k] - zero, anchor })),
            }
        }
        let mut series: Vec<(f64, f64, Vec<Place>)> = Vec::new();
        for (.., mut l) in lines {
            l.sort_by(|a, b| a.at.total_cmp(&b.at));
            for run in runs(l) {
                if run.len() < SERIES {
                    single.extend(run);
                    continue;
                }
                let (a, b) = (run[0].at, run[run.len() - 1].at);
                single.push(Place { at: a, anchor: run[0].anchor.clone() });
                let known = |(x, y, s): &(f64, f64, Vec<Place>)| (x - a).abs() < LEVEL && (y - b).abs() < LEVEL && s.len() == run.len();
                if !series.iter().any(known) {
                    series.push((a, b, run));
                }
            }
        }
        single.sort_by(|a, b| a.at.total_cmp(&b.at));
        single.dedup_by(|b, a| (b.at - a.at).abs() < LEVEL);
        series.sort_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)));
        (single, series.into_iter().map(|(.., s)| s.into_iter().map(|x| x.anchor).collect()).collect())
    }

    /// Where slot `s` of `p` is along axis `k`: a point of its side nearest the reference one, the
    /// other when it runs out into something else there; none when it runs to an end of the part, its
    /// size telling it all. Both its sides when it is cut in the outline.
    fn slot_places(&self, p: &PlacedPart, h: &Hollow, s: &Slot, k: usize, along: DVec3) -> Vec<(DVec3, Anchor)> {
        let sides = &s.sides[2 * k..2 * k + 2];
        let back = p.transform.inverse().transform_vector3(-along);
        let place = |i: usize| {
            if let Some((e, middle)) = sides[i].edge {
                return Some((middle, self.anchor(p, Entity::Edge, e, middle)?));
            }
            // Rounded there: the end of the round.
            let way = if i == 0 { back } else { -back };
            let ends = h.edges.iter().filter_map(|&e| match p.shape.edge_shape(e)? {
                round @ EdgeShape::Circle { .. } => Some((e, round.farthest(way))),
                _ => None,
            });
            let (e, q) = ends.max_by(|a, b| a.1.dot(way).total_cmp(&b.1.dot(way)))?;
            Some((q, self.anchor(p, Entity::Edge, e, q)?))
        };
        if in_outline(h) {
            return (0..2).filter(|i| !sides[*i].open).filter_map(place).collect();
        }
        if h.depth.is_some() && sides.iter().any(|x| x.open && x.at_end) {
            return Vec::new();
        }
        place(sides.iter().position(|x| x.edge.is_some()).unwrap_or(0)).into_iter().collect()
    }

    /// One note a sort of machining, by the one of them the nearest where the notes are written:
    /// `below` or above. None of those the outline tells.
    fn notes(&self, p: &PlacedPart, told: &[(&Hollow, String)], below: bool, flat: &impl Fn(DVec3) -> DVec2) -> Vec<Note> {
        let units = &self.settings().units;
        let mut notes: Vec<(usize, Note)> = Vec::new();
        for (h, text) in told.iter().filter(|(h, _)| !in_outline(h)) {
            let count = told.iter().filter(|(_, t)| t == text).count();
            let hung = match &h.form {
                Form::Round { rim, centre, .. } => Some((*rim, *centre)),
                Form::Slot(s) => slot_hung(p, h, s, below, flat),
            };
            let Some((edge, at)) = hung else { continue };
            let Some(anchor) = self.anchor(p, Entity::Edge, edge, at) else { continue };
            let note = Note { edge: anchor, at: flat(at), text: note_text(h, count, units) };
            let depth = |n: &Note| if below { n.at.y } else { -n.at.y };
            let first = told.iter().position(|(_, t)| t == text).unwrap_or(0);
            match notes.iter_mut().find(|(i, _)| *i == first) {
                Some((_, kept)) => {
                    let (a, b) = (depth(&note), depth(kept));
                    if a < b - LEVEL || (a < b + LEVEL && note.at.x < kept.at.x) {
                        *kept = note;
                    }
                }
                None => notes.push((first, note)),
            }
        }
        let mut notes: Vec<Note> = notes.into_iter().map(|(_, n)| n).collect();
        notes.sort_by(|a, b| a.at.x.total_cmp(&b.at.x));
        notes
    }
}

/// The edge of slot `s` its note points at, and where: its lower side, or its upper one, else any;
/// towards the end of a long one, clear of what is in its middle.
fn slot_hung(p: &PlacedPart, h: &Hollow, s: &Slot, below: bool, flat: &impl Fn(DVec3) -> DVec2) -> Option<(u32, DVec3)> {
    let order = if below { [2, 0, 1, 3] } else { [3, 0, 1, 2] };
    let side = order.iter().filter(|i| !s.sides[**i].open).find_map(|i| s.sides[*i].edge);
    let (e, middle) = side.or_else(|| h.edges.iter().find_map(|&e| Some((e, p.shape.edge_shape(e)?.points(2).get(1).copied()?))))?;
    let (size, k) = (s.max - s.min, long_axis(s));
    let long = size[k] >= LONG * size[1 - k];
    match p.shape.edge_shape(e) {
        Some(EdgeShape::Line { a, b }) if long => {
            // At the right of one across, at the end of one up the nearest the notes.
            let (from, to) = if (flat(b) - flat(a))[k] > 0.0 { (a, b) } else { (b, a) };
            Some((e, from.lerp(to, if k == 1 && below { 0.08 } else { 0.92 })))
        }
        _ => Some((e, middle)),
    }
}

/// `places`, in order, cut into the longest runs at an equal step, two at least making one.
fn runs(places: Vec<Place>) -> Vec<Vec<Place>> {
    let at: Vec<f64> = places.iter().map(|p| p.at).collect();
    let mut cuts = Vec::new();
    let mut i = 0;
    while i < at.len() {
        let mut j = i + 1;
        while j + 1 < at.len() && ((at[j + 1] - at[j]) - (at[i + 1] - at[i])).abs() < LEVEL {
            j += 1;
        }
        // Two alone: the second may start a series.
        let n = if j + 1 - i >= SERIES { j + 1 - i } else { 1 };
        cuts.push(n.min(at.len() - i));
        i += n;
    }
    let mut places = places.into_iter();
    cuts.into_iter().map(|n| places.by_ref().take(n).collect()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_too_near_is_spread_between_the_ends() {
        let out = spread(&[(10.0, 4.0), (11.0, 4.0), (50.0, 4.0)], 1.0, (0.0, 100.0));
        assert_eq!(out, [10.0, 15.0, 50.0]);
        assert_eq!(spread(&[(98.0, 4.0), (99.0, 4.0)], 1.0, (0.0, 100.0)), [93.0, 98.0]);
        assert_eq!(spread(&[(0.0, 4.0)], 1.0, (0.0, 100.0)), [2.0]);
    }
}
