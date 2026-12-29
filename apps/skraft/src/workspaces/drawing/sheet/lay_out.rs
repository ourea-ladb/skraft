//! A sheet made from the parts list (docs/ui/parts-list.md#laying-out): an isometric view, its
//! marks, its parts list in the paper's top right corner, or above the view when it is wide.

use super::*;
use crate::workspaces::common::lay_out::{LayOut, MarksAsked, TableAsked};
use skraft_model::{Marks, PartsTable};

/// The paper left clear at its edges, and between the view and the table (millimetres).
const EDGE_MM: f64 = 10.0;
/// What the marks take on each side of the view.
const MARKS_MM: f64 = 15.0;
/// The widest a table beside the view may be, of the paper's width.
const BESIDE: f64 = 0.45;

/// Makes the sheet `ask` tells in the presentation shown (made if there is none), and shows it.
pub fn lay_out(ctx: &egui::Context, e: &mut Editor, st: &mut SheetState, ask: LayOut) -> Result<(), String> {
    let LayOut { subject, marks, table } = ask;
    let shown = st.presentation(e.document().drawing());
    let (presentation, paper) = (shown.map(|p| p.id), shown.map_or(Paper::DEFAULT, |p| p.next_paper()));
    let look = Look::Standard(Direction::Iso);
    let (frame, perspective) = look.frame();
    let probe = Resolved { subject: &subject, frame, perspective, scale: 1.0, at: DVec2::ZERO, crop: None, explode: DVec3::ZERO };
    let size = subject_box(e, &probe).map(|(lo, hi)| hi - lo).ok_or_else(|| t!("lay_out.nothing"))?;
    // The view is the sheet's first element, what hangs on it names it so.
    let view = Id(0);
    let page = paper.size();
    let (mut lo, mut hi) = (DVec2::splat(EDGE_MM), page - DVec2::splat(EDGE_MM));
    let table = (table != TableAsked::None).then(|| {
        let mut t = PartsTable { by_material: table == TableAsked::ByMaterial, ..PartsTable::new(view, hi) };
        let (a, b) = PartsCache::measured(ctx, e, &subject, &t).bounds(DVec2::ZERO);
        let size = b - a;
        t.at = DVec2::new(hi.x - size.x, hi.y);
        if size.x <= page.x * BESIDE {
            hi.x = t.at.x - EDGE_MM;
        } else {
            // Never less than half the paper for the view.
            hi.y = (hi.y - size.y - EDGE_MM).max(page.y / 2.0);
        }
        t
    });
    if marks != MarksAsked::None {
        (lo, hi) = (lo + DVec2::splat(MARKS_MM), hi - DVec2::splat(MARKS_MM));
    }
    let kind = ViewKind::Base { subject, look, scale: scale_to_fit(size, hi - lo), at: (lo + hi) / 2.0 };
    let base = View {
        name: t!("drawing.view_name", n = 1),
        kind,
        style: ViewStyle::VisibleLines,
        crop: None,
        transparent: false,
        tangent_edges: Default::default(),
        explode: DVec3::ZERO,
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
