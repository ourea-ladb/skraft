//! « Mettre en plan… » (docs/ui/parts-list.md#laying-out): the list's parts on a new sheet, a
//! view of them, their marks and their parts list. An action box (decision 0067).

use glam::DVec3;
use skraft_i18n::t;
use skraft_model::{EXPLODE_MAX, Subject};

use crate::docs::DocId;
use crate::kit::widgets::{ActionBox, BoxAnswer, FormValue, axes_slider, form};
use crate::workspaces::common::lay_out::{LayOut, MarksAsked, TableAsked};

/// The box open on a document's parts list.
pub struct Dialog {
    pub doc: DocId,
    /// What it is on: the list, or a group's name.
    on: String,
    /// How many of the group's parts are checked, laid out alone (decision 0083).
    checked: usize,
    /// What may be laid out: its label, what the view shows.
    scopes: Vec<(String, Subject)>,
    scope: usize,
    explode: DVec3,
    /// Its axes set one by one.
    explode_apart: bool,
    marks: MarksAsked,
    table: TableAsked,
}

/// What the user did in the box this frame.
pub enum Answer {
    Open,
    Cancel,
    Run(LayOut),
}

impl Dialog {
    /// On `scopes`, the one numbered `scope` chosen.
    pub fn new(doc: DocId, scopes: Vec<(String, Subject)>, scope: usize) -> Dialog {
        Dialog {
            doc,
            on: t!("parts_list.title"),
            checked: 0,
            scopes,
            scope,
            explode: DVec3::ZERO,
            explode_apart: false,
            marks: MarksAsked::Occurrences,
            table: TableAsked::One,
        }
    }

    /// On the group `name`: `subject`, it or its `checked` parts checked.
    pub fn of_group(doc: DocId, name: String, subject: Subject, checked: usize) -> Dialog {
        Dialog { on: name.clone(), checked, ..Dialog::new(doc, vec![(name, subject)], 0) }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Answer {
        let box_ = ActionBox::new("lay_out", t!("lay_out.title"), t!("lay_out.ok"))
            .subject(self.on.clone())
            .scope(super::checked_scope(|parts| t!("lay_out.scope", parts = parts), self.checked))
            .guide("parts");
        let (answer, _) = box_.show(ctx, None, |ui, _| {
            form(ui, |f| {
                let v = |label: String, help: String| FormValue { label, help, enabled: true };
                let scopes: Vec<FormValue> = self.scopes.iter().map(|(label, _)| v(label.clone(), String::new())).collect();
                // One only: nothing to choose.
                if scopes.len() > 1
                    && let Some(i) = f.list(&t!("lay_out.parts"), &scopes, self.scope, "lay_out:parts")
                {
                    self.scope = i;
                }
                f.row(&t!("lay_out.explode"), false, |ui| {
                    let width = ui.available_width();
                    axes_slider(ui, &mut self.explode, &mut self.explode_apart, EXPLODE_MAX, width, "lay_out:explode");
                });
                let marks = [
                    (MarksAsked::Occurrences, v(t!("lay_out.marks_occurrences"), t!("lay_out.marks_occurrences_tip"))),
                    (MarksAsked::Parts, v(t!("lay_out.marks_parts"), t!("lay_out.marks_parts_tip"))),
                    (MarksAsked::None, v(t!("lay_out.marks_none"), String::new())),
                ];
                pick(f, &t!("lay_out.marks"), marks, &mut self.marks, "lay_out:marks");
                let tables = [
                    (TableAsked::One, v(t!("lay_out.table_one"), String::new())),
                    (TableAsked::ByMaterial, v(t!("lay_out.table_by_material"), String::new())),
                    (TableAsked::None, v(t!("lay_out.table_none"), String::new())),
                ];
                pick(f, &t!("lay_out.table"), tables, &mut self.table, "lay_out:table");
            })
        });
        match answer {
            BoxAnswer::Open | BoxAnswer::Side => Answer::Open,
            BoxAnswer::Cancel => Answer::Cancel,
            BoxAnswer::Run => Answer::Run(LayOut {
                subject: self.scopes[self.scope].1.clone(),
                explode: self.explode,
                marks: self.marks,
                table: self.table,
            }),
        }
    }
}

/// A list setting `value` to one of `values`.
fn pick<T: Copy + PartialEq>(f: &mut crate::kit::widgets::Form, label: &str, values: [(T, FormValue); 3], value: &mut T, handle: &str) {
    let now = values.iter().position(|(x, _)| x == value).unwrap_or(0);
    let (of, shown): (Vec<T>, Vec<FormValue>) = values.into_iter().unzip();
    if let Some(i) = f.list(label, &shown, now, handle) {
        *value = of[i];
    }
}
