//! Sheets made from the parts list (docs/ui/parts-list.md#laying-out): its title, a view or
//! three and their isometric one, their marks, their parts list beside or below them.

use super::*;
use crate::workspaces::common::lay_out::{LayOut, MarksAsked, SheetAsked, TableAsked, ViewsAsked};
use skraft_model::{DrawnSheet, Marks, PartsTable};

/// The paper left clear at its edges, and between the title, the views and the table (millimetres).
const EDGE_MM: f64 = 10.0;
/// What the marks take on each side of a view.
const MARKS_MM: f64 = 15.0;
/// What is left between a view and those projected from it, their dimensions' room.
const GAP_MM: f64 = 15.0;
/// How far off the views their overall dimensions are, and what they take with their text.
const DIM_OFF_MM: f64 = 8.0;
const DIM_ROOM_MM: f64 = 14.0;
/// The title's height, smaller when it is long.
const TITLE_MM: f64 = 7.0;
/// The least an isometric view beside three others is, of their scale.
const LEAST_ISO: f64 = 0.4;

/// A rectangle of the paper: its bottom left and top right corners.
type Room = (DVec2, DVec2);

/// Where a view of proportions `size` and a table of `table` (millimetres) go in `room`, so that
/// the view is the largest: the table in the top right corner, the view on its left, or the table
/// centred at the bottom, the view above it — always there when `low`. What the view has, `marks` left clear around it, and
/// the table's top left corner.
fn arrange((lo, hi): Room, size: DVec2, table: Option<DVec2>, marks: f64, low: bool) -> (Room, DVec2) {
    let clear = |lo: DVec2, hi: DVec2| (lo + DVec2::splat(marks), hi - DVec2::splat(marks));
    let Some(t) = table else { return (clear(lo, hi), hi) };
    let left = ((lo.x + hi.x - t.x) / 2.0).max(lo.x);
    let beside = (clear(lo, DVec2::new(hi.x - t.x - EDGE_MM, hi.y)), DVec2::new(hi.x - t.x, hi.y));
    let below = (clear(DVec2::new(lo.x, lo.y + t.y + EDGE_MM), hi), DVec2::new(left, lo.y + t.y));
    let fit = |(lo, hi): Room| ((hi - lo) / size.max(DVec2::splat(1e-9))).min_element();
    let best = if !low && fit(beside.0) >= fit(below.0) { beside } else { below };
    if fit(best.0) > 0.0 {
        return best;
    }
    // A table as large as the paper: half of it for the view all the same.
    let middle = (lo.y + hi.y) / 2.0;
    (clear(DVec2::new(lo.x, middle), hi), DVec2::new(left, middle - EDGE_MM))
}

/// Three views and their isometric one, in model units: the first's width and height, how deep
/// it is, the isometric one's width and height.
#[derive(Clone, Copy, Debug)]
struct Block {
    size: DVec2,
    depth: f64,
    iso: Option<DVec2>,
}

/// Where they stand on the paper.
#[derive(Clone, Copy, Debug)]
struct Placed3 {
    scale: f64,
    at: DVec2,
    /// From the first view's middle to the right one's, and to the one above or below.
    right: f64,
    across: f64,
    /// The isometric one's scale and middle.
    iso: Option<(f64, DVec2)>,
}

impl Block {
    /// What it takes, roughly, for its shape against the table's.
    fn proportions(&self) -> DVec2 {
        self.size + (self.iso.unwrap_or_default() / 2.0).max(DVec2::splat(self.depth))
    }

    /// In the middle of `room`, `gap` between the views, at the largest standard scale that fits:
    /// one at the right, one on the side `below` or above, the isometric one in the corner left.
    fn place(&self, (lo, hi): Room, gap: f64, below: bool) -> Placed3 {
        // The width of the second column and the height of the second row.
        let second = |s: f64, iso: f64| (self.iso.unwrap_or_default() * iso).max(DVec2::splat(self.depth * s));
        let whole = |s: f64, iso: f64| self.size * s + DVec2::splat(gap) + second(s, iso);
        let isos = |s: f64| SCALES.iter().copied().filter(move |i| *i <= s && *i >= LEAST_ISO * s);
        let fits = |(s, iso): &(f64, f64)| whole(*s, *iso).cmple(hi - lo).all();
        let smallest = SCALES[SCALES.len() - 1];
        let (s, iso) = SCALES.iter().flat_map(|s| isos(*s).map(|i| (*s, i))).find(fits).unwrap_or((smallest, smallest));
        let (first, cell, half) = (self.size * s, second(s, iso), whole(s, iso) / 2.0);
        let (corner, end) = ((lo + hi) / 2.0 - half, (lo + hi) / 2.0 + half);
        let x = corner.x + first.x / 2.0;
        // Of the two rows, the first view's and the isometric one's middles.
        let (y, iso_y) =
            if below { (end.y - first.y / 2.0, corner.y + cell.y / 2.0) } else { (corner.y + first.y / 2.0, end.y - cell.y / 2.0) };
        let to = (first + DVec2::splat(self.depth * s)) / 2.0 + DVec2::splat(gap);
        Placed3 {
            scale: s,
            at: DVec2::new(x, y),
            right: to.x,
            across: to.y,
            iso: self.iso.map(|_| (iso, DVec2::new(end.x - cell.x / 2.0, iso_y))),
        }
    }
}

/// `subject`'s box seen along `d`; none when it shows nothing.
fn seen_along(e: &Editor, subject: &Subject, d: Direction) -> Option<DVec3> {
    let (frame, perspective) = Look::Standard(d).frame();
    let probe = Resolved { subject, frame, perspective, scale: 1.0, at: DVec2::ZERO, crop: None, margin: 0.0, explode: DVec3::ZERO };
    subject_box3(e, &probe).map(|(lo, hi)| hi - lo)
}

/// Where the first of three views looks: every part from above, its length across the sheet, its
/// thickness deep, so that all the sheets read alike; an assembly from the front.
fn main_direction(e: &Editor, subject: &Subject) -> Direction {
    let part = matches!(subject, Subject::Component(c) if e.document().part(*c).is_ok());
    if part { Direction::Top } else { Direction::Front }
}

/// Makes the sheets `ask` tells, and shows the first; of several, those with nothing to show are
/// left out.
pub fn lay_out(ctx: &egui::Context, e: &mut Editor, st: &mut SheetState, ask: LayOut) -> Result<(), String> {
    let mut parts = PartsCache::default();
    let sheets: Vec<DrawnSheet> = ask.sheets.iter().filter_map(|s| drawn(ctx, e, &mut parts, &ask, s)).collect();
    if sheets.is_empty() {
        return Err(t!("lay_out.nothing"));
    }
    let add = Operation::AddDrawnSheets { presentation: ask.presentation, paper: ask.paper, sheets };
    let numbered = ask.marks != MarksAsked::None || ask.table != TableAsked::None;
    let add = if numbered { with_numbers(e, add, &st.parts_defaults) } else { add };
    let sheet = e.apply(add)?.and_then(|o| o.sheet);
    if let Some(s) = sheet {
        st.show_sheet(s);
        st.set_tool(SheetTool::Select);
    }
    Ok(())
}

/// The sheet `of` drawn as `ask` tells; none when it has nothing to show.
fn drawn(ctx: &egui::Context, e: &Editor, parts: &mut PartsCache, ask: &LayOut, of: &SheetAsked) -> Option<DrawnSheet> {
    let LayOut { views, dims, marks, table, presentation, paper, titled, .. } = *ask;
    let SheetAsked { subject, name } = of;
    let seen = |d| seen_along(e, subject, d);
    let page = paper.size();
    let (lo, mut hi) = (DVec2::splat(EDGE_MM), page - DVec2::splat(EDGE_MM));
    // The sheet's name at its top, in its middle.
    let title_at = name.as_ref().filter(|_| titled).map(|t| {
        let size = TITLE_MM.min((hi.x - lo.x) / text_width(t, 1.0).max(1e-9));
        hi.y -= size + EDGE_MM;
        ElementKind::Text { at: DVec2::new(page.x / 2.0, hi.y + EDGE_MM), text: "{sheet}".into(), size, centred: true }
    });
    // The first view is the sheet's first element, what hangs on it names it so.
    let first = Id(0);
    let table =
        (table != TableAsked::None).then(|| PartsTable { by_group: table == TableAsked::ByGroup, ..PartsTable::new(first, DVec2::ZERO) });
    let measured = table.as_ref().map(|t| {
        let (a, b) = parts.measured(ctx, e, subject, t).bounds(DVec2::ZERO);
        b - a
    });
    // One part's row at the same place on every sheet, whatever the part's shape.
    let low = matches!(subject, Subject::Component(_));
    let marked = marks != MarksAsked::None;
    let around = skraft_model::VIEW_MARGIN + if marked { MARKS_MM } else { 0.0 };
    let base = |look, scale, at| ViewKind::Base { subject: subject.clone(), look: Look::Standard(look), scale, at };
    let iso = Direction::Iso;
    let mut dimensions = Vec::new();
    let (kinds, at) = if views == ViewsAsked::Iso {
        let size = seen(iso)?.truncate();
        let ((lo, hi), at) = arrange((lo, hi), size, measured, around, low);
        (vec![(base(iso, scale_to_fit(size, hi - lo), (lo + hi) / 2.0), ViewStyle::VisibleLines)], at)
    } else {
        let main = main_direction(e, subject);
        let along = seen(main)?;
        let with_iso = views == ViewsAsked::ThreeAndIso;
        let block = Block { size: along.truncate(), depth: along.z, iso: if with_iso { Some(seen(iso)?.truncate()) } else { None } };
        let (mut room, at) = arrange((lo, hi), block.proportions(), measured, around, low);
        let d = e.document().drawing();
        let below =
            presentation.and_then(|p| d.presentation(p)).map_or_else(Projection::default, |p| p.projection) == Projection::FirstAngle;
        // The dimensions outside the views, not between them: across on the free side, up at the
        // left; the depth's text may stand after its line.
        let free = if below { Side::Above } else { Side::Below };
        if dims {
            room.0.x += DIM_ROOM_MM;
            room.1.x -= if with_iso { 0.0 } else { DIM_ROOM_MM };
            if below { room.1.y -= DIM_ROOM_MM } else { room.0.y += DIM_ROOM_MM }
        }
        let p = block.place(room, GAP_MM + around, below);
        let across = if below { Side::Below } else { Side::Above };
        let projected = |side, distance| ViewKind::Projected { base: first, side, distance };
        let mut kinds = vec![
            (base(main, p.scale, p.at), ViewStyle::Lines),
            (projected(Side::Right, p.right), ViewStyle::Lines),
            (projected(across, p.across), ViewStyle::Lines),
        ];
        if dims {
            let (frame, perspective) = Look::Standard(main).frame();
            let front = Resolved { subject, frame, perspective, scale: p.scale, at: p.at, crop: None, margin: 0.0, explode: DVec3::ZERO };
            let projection = if below { Projection::FirstAngle } else { Projection::ThirdAngle };
            let right = Resolved { frame: frame.projected(Side::Right, projection), at: p.at + DVec2::X * p.right, ..front.clone() };
            let placed = e.document().subject_parts(&front);
            // Past the marks, when they are around the first view.
            let off = DIM_OFF_MM + if with_iso || !marked { 0.0 } else { around };
            for (r, view, side) in [(&front, first, free), (&front, first, Side::Left), (&right, Id(1), free)] {
                let Some((lo, hi)) = super::subject_box(e, r) else { continue };
                let bounds = |s: &Arc<skraft_model::kernel::Solid>| e.scene().box_of(s);
                dimensions.extend(e.document().overall_dimension(r, view, &placed, (lo, hi), (side, off), bounds));
            }
        }
        kinds.extend(p.iso.map(|(scale, at)| (base(iso, scale, at), ViewStyle::VisibleLines)));
        (kinds, at)
    };
    let mut elements: Vec<ElementKind> = kinds
        .into_iter()
        .enumerate()
        .map(|(i, (kind, style))| {
            ElementKind::View(View {
                name: t!("drawing.view_name", n = i + 1),
                kind,
                style,
                crop: None,
                transparent: false,
                tangent_edges: Default::default(),
                explode: DVec3::ZERO,
                margin: skraft_model::VIEW_MARGIN,
                border: None,
            })
        })
        .collect();
    elements.extend(dimensions.into_iter().map(ElementKind::Dimension));
    if marks != MarksAsked::None {
        // On the isometric view when there is one: every part shows there.
        let of = if views == ViewsAsked::ThreeAndIso { Id(3) } else { first };
        elements.push(ElementKind::Marks(Marks { one_per_part: marks == MarksAsked::Parts, ..Marks::new(of) }));
    }
    elements.extend(table.map(|t| ElementKind::PartsTable(PartsTable { at, ..t })));
    elements.extend(title_at);
    Some(DrawnSheet { name: name.clone(), elements })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A paper within its edges.
    fn page(x: f64, y: f64) -> Room {
        (DVec2::splat(EDGE_MM), DVec2::new(x, y) - DVec2::splat(EDGE_MM))
    }

    /// The view and the table apart; the view as large as it can be.
    #[test]
    fn the_view_is_the_largest_beside_or_above_its_table() {
        let (portrait, landscape) = (page(210.0, 297.0), page(297.0, 210.0));
        let (tall, table) = (DVec2::new(700.0, 1000.0), DVec2::new(96.0, 54.0));
        let ((lo, hi), at) = arrange(portrait, tall, Some(table), 15.0, false);
        assert_eq!(at, DVec2::new(57.0, 64.0), "at the bottom, in the middle");
        assert_eq!((lo, hi), (DVec2::new(25.0, 89.0), DVec2::new(185.0, 272.0)));
        let ((lo, hi), at) = arrange(landscape, tall, Some(table), 15.0, false);
        assert_eq!(at, DVec2::new(191.0, 200.0), "in the top right corner");
        assert_eq!((lo, hi), (DVec2::new(25.0, 25.0), DVec2::new(166.0, 185.0)));
        assert_eq!(arrange(landscape, tall, Some(table), 15.0, true).1, DVec2::new(100.5, 64.0), "kept at the bottom");
        // A long table, on a high page: beside.
        let ((_, hi), at) = arrange(portrait, tall, Some(DVec2::new(96.0, 250.0)), 15.0, false);
        assert!(at.y == 287.0 && hi.x < at.x);
        // A wide subject, on a wide page: above.
        let ((lo, _), at) = arrange(landscape, DVec2::new(2000.0, 300.0), Some(table), 15.0, false);
        assert!(lo.y > at.y);
        // Alone, or with a table that leaves it nothing.
        assert_eq!(arrange(landscape, tall, None, 0.0, false).0, landscape);
        let ((lo, hi), _) = arrange(portrait, tall, Some(DVec2::splat(400.0)), 15.0, false);
        assert!((hi - lo).min_element() > 90.0);
    }

    /// Three views and their isometric one: within the room, apart, on the side told.
    #[test]
    fn three_views_and_their_isometric_one_stand_apart() {
        for (size, depth) in [(DVec2::new(800.0, 420.0), 18.0), (DVec2::new(40.0, 700.0), 40.0), (DVec2::new(600.0, 720.0), 560.0)] {
            let iso = DVec2::new(size.x + depth, size.y + depth) * 0.75;
            for room in [page(210.0, 297.0), page(297.0, 210.0)] {
                for below in [true, false] {
                    let p = Block { size, depth, iso: Some(iso) }.place(room, GAP_MM, below);
                    let around = |at: DVec2, size: DVec2| (at - size / 2.0, at + size / 2.0);
                    let (s, across) = (p.scale, if below { -p.across } else { p.across });
                    let (iso_scale, iso_at) = p.iso.unwrap();
                    let boxes = [
                        around(p.at, size * s),
                        around(p.at + DVec2::X * p.right, DVec2::new(depth, size.y) * s),
                        around(p.at + DVec2::Y * across, DVec2::new(size.x, depth) * s),
                        around(iso_at, iso * iso_scale),
                    ];
                    for (i, a) in boxes.iter().enumerate() {
                        assert!(a.0.cmpge(room.0 - 1e-9).all() && a.1.cmple(room.1 + 1e-9).all(), "{a:?} in {room:?}");
                        for b in &boxes[..i] {
                            let gap = (a.0 - b.1).max(b.0 - a.1).max_element();
                            assert!(gap >= GAP_MM - 1e-9, "{a:?} and {b:?}: {gap}");
                        }
                    }
                    assert!(iso_scale <= s && iso_scale >= LEAST_ISO * s);
                }
            }
        }
    }

    /// A sheet each: one operation, each named and titled by its part, its row the quantity the
    /// model has.
    #[test]
    fn a_sheet_a_part_is_made_at_once() {
        use glam::DAffine3;
        use skraft_model::{Document, History, Primitive};
        let mut h = History::new(Document::new());
        let context = h.document().root();
        let mut place = |origin: DVec3, size: DVec3| {
            let primitive = Primitive::Box { origin, size };
            let add = Operation::AddPrimitive { context, primitive, placement: DAffine3::IDENTITY, material: None };
            h.apply(add).unwrap().created[0]
        };
        let shelf = place(DVec3::ZERO, DVec3::new(800.0, 300.0, 18.0));
        let side = place(DVec3::X * 900.0, DVec3::new(900.0, 300.0, 18.0));
        let transform = DAffine3::from_translation(DVec3::Z * 400.0);
        h.apply(Operation::Duplicate { context, entities: vec![shelf], transform }).unwrap();
        let hold = skraft_kernel::Held::default();
        let mut e = Editor::new(h.document().clone(), Box::new(hold.clone()));
        hold.settle(|| e.poll());
        let parts: Vec<Id> = [shelf, side].map(|o| e.document().resolve(&skraft_model::EntityPath::root(o)).unwrap().component).to_vec();
        let named = |p: Id| Some(e.document().component(p).unwrap().name.clone());
        let ask = LayOut {
            sheets: parts.iter().map(|p| SheetAsked { subject: Subject::Component(*p), name: named(*p) }).collect(),
            titled: true,
            views: ViewsAsked::ThreeAndIso,
            dims: true,
            marks: MarksAsked::None,
            table: TableAsked::One,
            presentation: None,
            paper: Paper::A4,
        };
        let names: Vec<_> = ask.sheets.iter().filter_map(|s| s.name.clone()).collect();
        let ctx = crate::kit::paper::tests::context();
        let mut st = SheetState::default();
        lay_out(&ctx, &mut e, &mut st, ask).unwrap();
        hold.settle(|| e.poll());
        let d = e.document().drawing();
        assert_eq!(d.presentations.len(), 1);
        let sheets = &d.presentations[0].sheets;
        assert_eq!(sheets.iter().map(|s| s.name.clone()).collect::<Vec<_>>(), names);
        let mut cache = PartsCache::default();
        let (mut counts, mut sizes) = (Vec::new(), Vec::new());
        for s in sheets {
            let views = s.elements.iter().filter(|el| matches!(el.kind, ElementKind::View(_))).count();
            assert!(views == 4 && s.elements.len() == 9, "four views, their three dimensions, the table and the title");
            let read = |el: &skraft_model::Element| match &el.kind {
                ElementKind::Dimension(dim) => dim_shape(&e, dim, Projection::FirstAngle),
                _ => None,
            };
            let values: Vec<f64> = s.elements.iter().filter_map(read).map(|d| d.value.unwrap()).collect();
            sizes.push(values);
            let groups = cache.shown(&e, d, s.elements[0].id);
            counts.push(groups.iter().map(|g| g.quantity()).sum::<usize>());
            // From above: its length across, its thickness deep.
            let first = d.resolve(s.elements[0].id).unwrap();
            assert_eq!(first.frame, Look::Standard(Direction::Top).frame().0);
            let size = subject_box3(&e, &first).map(|(lo, hi)| hi - lo).unwrap();
            assert!(size.x > size.y && (size.z - 18.0).abs() < 1e-6, "{size}");
        }
        assert_eq!(counts, [2, 1]);
        assert_eq!(sizes, [[800.0, 300.0, 18.0], [900.0, 300.0, 18.0]], "length, width, thickness");
        if let Ok(out) = std::env::var("DRAW_OUT") {
            let bytes = crate::workspaces::drawing::pdf::drawing_pdf(&ctx, &e, "T", d.presentations[0].id, |_| None).unwrap();
            std::fs::write(std::path::Path::new(&out).join("sheet_a_part.pdf"), bytes).unwrap();
        }
        e.undo();
        assert!(e.document().drawing().presentations.is_empty(), "undone at once");
    }
}
