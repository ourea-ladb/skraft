//! A sheet's paper as it is chosen, on its sheet and in the boxes that make one: its sizes, its
//! orientations (docs/ui/drawing.md#presentations).

use skraft_i18n::t;
use skraft_model::{Paper, Units};

/// The sizes `paper` may be given, each with its name, in its orientation, and which one it has:
/// its own first when it is none of the standard ones.
pub(crate) fn sizes(paper: Paper, units: &Units) -> (Vec<(String, Paper)>, usize) {
    let portrait = paper.is_portrait();
    let mut out: Vec<(String, Paper)> = Paper::SIZES.iter().map(|(n, p)| ((*n).to_owned(), p.oriented(portrait))).collect();
    let chosen = out.iter().position(|(_, p)| *p == paper).unwrap_or_else(|| {
        out.insert(0, (format!("{} × {}", units.number(paper.width), units.number(paper.height)), paper));
        0
    });
    (out, chosen)
}

/// The orientations, landscape first.
pub(crate) const ORIENTATIONS: [bool; 2] = [false, true];

pub(crate) fn orientation(portrait: bool) -> String {
    if portrait { t!("drawing.paper.portrait") } else { t!("drawing.paper.landscape") }
}
