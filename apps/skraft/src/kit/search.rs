//! The search field of the cards and of the navigator (docs/ui/components-library.md#search),
//! and what a search lets through as last listed; the matching itself is
//! `skraft_tools::search`'s.

use skraft_i18n::t;

use crate::kit::icons;
use crate::kit::widgets::{FieldLook, OPTION_HEIGHT, Reset, live_field};

/// The search field on a line of its own, under the key `salt`, its handle `<handle>:search`: a
/// magnifier, the kit's text field ([`live_field`]) over the width left by `trailing` (buttons
/// laid at the line's right end, right to left, given the line's height), its « × » clearing it,
/// shown once something is typed; Esc in it clears it too.
pub fn field(ui: &mut egui::Ui, salt: egui::Id, handle: &'static str, text: &mut String, trailing: impl FnOnce(&mut egui::Ui, f32)) {
    field_hinted(ui, salt, handle, &t!("search.hint"), text, trailing);
}

/// [`field`], saying `hint` while empty (the command palette's). The text field's response,
/// changed when the « × » or Esc cleared it too.
pub fn field_hinted(
    ui: &mut egui::Ui,
    salt: egui::Id,
    handle: &'static str,
    hint: &str,
    text: &mut String,
    trailing: impl FnOnce(&mut egui::Ui, f32),
) -> egui::Response {
    let height = OPTION_HEIGHT;
    let weak = ui.visuals().weak_text_color();
    ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), height), egui::Layout::right_to_left(egui::Align::Center), |ui| {
        // One gap on the line (egui adds it after each item), the one above it in the
        // library too. No scope around `trailing`: an empty one would still take a
        // gap, the navigator's field then short of the card's margin.
        ui.spacing_mut().item_spacing.x = GAP;
        trailing(ui, height);
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.add(egui::Image::new(icons::SEARCH).fit_to_exact_size(egui::vec2(14.0, 14.0)).tint(weak));
            let before = text.clone();
            let look = FieldLook {
                hint: Some(hint),
                tip: None,
                width: ui.available_width().max(40.0),
                align: egui::Align2::LEFT_CENTER,
                lit: false,
                bad: false,
                addon: None,
                unit: "",
                handle: Some(format!("{handle}:search")),
                reset: if text.is_empty() { Reset::None } else { Reset::Empty },
            };
            let mut r = live_field(ui, salt.with("text"), text, look);
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                text.clear();
            }
            if *text != before {
                r.mark_changed();
            }
            r
        })
        .inner
    })
    .inner
}

/// The gap around the search field (docs/ui/components-library.md#search): between the line's
/// items — the magnifier, the field, the buttons after it —, from the title bar's line or the
/// tabs above it, to the list under it.
pub const GAP: f32 = 6.0;

/// What a search lets through, as last listed (`rows`, with the document's revision and the
/// search it was listed for): listed again by `list` when either has changed.
pub fn listed<'r, R>(rows: &'r mut Option<(u64, String, R)>, revision: u64, search: &str, list: impl FnOnce() -> R) -> &'r R {
    if rows.as_ref().is_some_and(|(r, s, _)| *r != revision || s != search) {
        *rows = None;
    }
    &rows.get_or_insert_with(|| (revision, search.to_owned(), list())).2
}
