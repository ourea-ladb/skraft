//! A sheet made from the parts list (docs/ui/parts-list.md#laying-out): an isometric view, its
//! marks, its parts list beside or below it.

use super::*;
use crate::workspaces::common::lay_out::{LayOut, MarksAsked, TableAsked};
use skraft_model::{Marks, PartsTable};

/// The paper left clear at its edges, and between the view and the table (millimetres).
const EDGE_MM: f64 = 10.0;
/// What the marks take on each side of the view.
const MARKS_MM: f64 = 15.0;

/// Where a view of `size` (model units) and a table of `table` (millimetres) go on `page`, so that
/// the view is the largest: the table in the top right corner, the view on its left, or the table
/// centred at the bottom, the view above it. What the view has, `marks` left clear around it, and
/// the table's top left corner.
fn arrange(page: DVec2, size: DVec2, table: Option<DVec2>, marks: f64) -> ((DVec2, DVec2), DVec2) {
    let (lo, hi) = (DVec2::splat(EDGE_MM), page - DVec2::splat(EDGE_MM));
    let clear = |lo: DVec2, hi: DVec2| (lo + DVec2::splat(marks), hi - DVec2::splat(marks));
    let Some(t) = table else { return (clear(lo, hi), hi) };
    let left = ((page.x - t.x) / 2.0).max(lo.x);
    let beside = (clear(lo, DVec2::new(hi.x - t.x - EDGE_MM, hi.y)), DVec2::new(hi.x - t.x, hi.y));
    let below = (clear(DVec2::new(lo.x, lo.y + t.y + EDGE_MM), hi), DVec2::new(left, lo.y + t.y));
    let fit = |(lo, hi): (DVec2, DVec2)| ((hi - lo) / size.max(DVec2::splat(1e-9))).min_element();
    let best = if fit(beside.0) >= fit(below.0) { beside } else { below };
    if fit(best.0) > 0.0 {
        return best;
    }
    // A table as large as the paper: half of it for the view all the same.
    let middle = page.y / 2.0;
    (clear(DVec2::new(lo.x, middle), hi), DVec2::new(left, middle - EDGE_MM))
}

/// Makes the sheet `ask` tells, and shows it.
pub fn lay_out(ctx: &egui::Context, e: &mut Editor, st: &mut SheetState, ask: LayOut) -> Result<(), String> {
    let LayOut { subject, marks, table, presentation, paper } = ask;
    let look = Look::Standard(Direction::Iso);
    let (frame, perspective) = look.frame();
    let probe = Resolved { subject: &subject, frame, perspective, scale: 1.0, at: DVec2::ZERO, crop: None, explode: DVec3::ZERO };
    let size = subject_box(e, &probe).map(|(lo, hi)| hi - lo).ok_or_else(|| t!("lay_out.nothing"))?;
    // The view is the sheet's first element, what hangs on it names it so.
    let view = Id(0);
    let table =
        (table != TableAsked::None).then(|| PartsTable { by_group: table == TableAsked::ByGroup, ..PartsTable::new(view, DVec2::ZERO) });
    let measured = table.as_ref().map(|t| {
        let (a, b) = PartsCache::measured(ctx, e, &subject, t).bounds(DVec2::ZERO);
        b - a
    });
    let around = if marks == MarksAsked::None { 0.0 } else { MARKS_MM };
    let ((lo, hi), at) = arrange(paper.size(), size, measured, around);
    let table = table.map(|t| PartsTable { at, ..t });
    let kind = ViewKind::Base { subject, look, scale: scale_to_fit(size, hi - lo), at: (lo + hi) / 2.0 };
    let base = View {
        name: t!("drawing.view_name", n = 1),
        kind,
        style: ViewStyle::VisibleLines,
        crop: None,
        transparent: false,
        tangent_edges: Default::default(),
        explode: DVec3::ZERO,
        border: None,
    };
    let mut elements = vec![ElementKind::View(base)];
    if marks != MarksAsked::None {
        elements.push(ElementKind::Marks(Marks { one_per_part: marks == MarksAsked::Parts, ..Marks::new(view) }));
    }
    elements.extend(table.map(ElementKind::PartsTable));
    let numbered = elements.len() > 1;
    let add = Operation::AddDrawnSheet { presentation, paper, elements };
    let add = if numbered { with_numbers(e, add, &st.parts_defaults) } else { add };
    let sheet = e.apply(add)?.and_then(|o| o.sheet);
    if let Some(s) = sheet {
        st.show_sheet(s);
        st.set_tool(SheetTool::Select);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On the page's edges, the view and the table apart; the view as large as it can be.
    #[test]
    fn the_view_is_the_largest_beside_or_above_its_table() {
        let (portrait, landscape) = (DVec2::new(210.0, 297.0), DVec2::new(297.0, 210.0));
        let (tall, table) = (DVec2::new(700.0, 1000.0), DVec2::new(96.0, 54.0));
        let ((lo, hi), at) = arrange(portrait, tall, Some(table), 15.0);
        assert_eq!(at, DVec2::new(57.0, 64.0), "at the bottom, in the middle");
        assert_eq!((lo, hi), (DVec2::new(25.0, 89.0), DVec2::new(185.0, 272.0)));
        let ((lo, hi), at) = arrange(landscape, tall, Some(table), 15.0);
        assert_eq!(at, DVec2::new(191.0, 200.0), "in the top right corner");
        assert_eq!((lo, hi), (DVec2::new(25.0, 25.0), DVec2::new(166.0, 185.0)));
        // A long table, on a high page: beside.
        let ((_, hi), at) = arrange(portrait, tall, Some(DVec2::new(96.0, 250.0)), 15.0);
        assert!(at.y == 287.0 && hi.x < at.x);
        // A wide subject, on a wide page: above.
        let ((lo, _), at) = arrange(landscape, DVec2::new(2000.0, 300.0), Some(table), 15.0);
        assert!(lo.y > at.y);
        // Alone, or with a table that leaves it nothing.
        assert_eq!(arrange(landscape, tall, None, 0.0).0, (DVec2::splat(10.0), DVec2::new(287.0, 200.0)));
        let ((lo, hi), _) = arrange(portrait, tall, Some(DVec2::splat(400.0)), 15.0);
        assert!((hi - lo).min_element() > 90.0);
    }
}
