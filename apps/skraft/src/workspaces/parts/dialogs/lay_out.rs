//! « Mettre en plan… » (docs/ui/parts-list.md#laying-out): the list's parts on a new sheet, a
//! view of them, their marks and their parts list. An action box (decision 0067).

use skraft_i18n::t;
use skraft_model::{Drawing, Id, Paper, Subject, Units};

use crate::docs::DocId;
use crate::kit::widgets::{ActionBox, BoxAnswer, Form, FormValue, form};
use crate::workspaces::common::lay_out::{LayOut, MarksAsked, TableAsked};
use crate::workspaces::common::paper;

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
    marks: MarksAsked,
    table: TableAsked,
    on_sheet: OnSheet,
}

/// The sheet it is laid out on: where it goes, its paper.
pub struct OnSheet {
    /// The document's presentations: their names, the paper of a sheet added to them.
    presentations: Vec<(Id, String, Paper)>,
    /// The one chosen, past the last a new one.
    chosen: usize,
    /// The paper chosen by hand; else the presentation's.
    paper: Option<Paper>,
    units: Units,
}

impl OnSheet {
    /// In presentation `shown` of `d`, in a new one when there is none.
    pub fn new(d: &Drawing, shown: Option<Id>, units: Units) -> OnSheet {
        let presentations: Vec<_> = d.presentations.iter().map(|p| (p.id, p.name.clone(), p.next_paper())).collect();
        let chosen = presentations.iter().position(|p| Some(p.0) == shown).unwrap_or(presentations.len());
        OnSheet { presentations, chosen, paper: None, units }
    }

    fn presentation(&self) -> Option<Id> {
        self.presentations.get(self.chosen).map(|p| p.0)
    }

    fn paper(&self) -> Paper {
        self.paper.unwrap_or_else(|| self.presentations.get(self.chosen).map_or(Paper::DEFAULT, |p| p.2))
    }

    fn rows(&mut self, f: &mut Form) {
        let v = |label: String| FormValue { label, help: String::new(), enabled: true };
        f.section(&t!("lay_out.sheet"));
        if !self.presentations.is_empty() {
            let mut names: Vec<FormValue> = self.presentations.iter().map(|p| v(p.1.clone())).collect();
            names.push(v(t!("lay_out.new_presentation")));
            if let Some(i) = f.list(&t!("lay_out.presentation"), &names, self.chosen, "lay_out:presentation") {
                self.chosen = i;
            }
        }
        let now = self.paper();
        let (sizes, chosen) = paper::sizes(now, &self.units);
        let (names, papers): (Vec<FormValue>, Vec<Paper>) = sizes.into_iter().map(|(n, p)| (v(n), p)).unzip();
        if let Some(i) = f.list(&t!("panel.entity_info.paper"), &names, chosen, "lay_out:paper") {
            self.paper = Some(papers[i]);
        }
        let orientations = paper::ORIENTATIONS.map(|o| v(paper::orientation(o)));
        if let Some(i) = f.list(&t!("panel.entity_info.orientation"), &orientations, usize::from(now.is_portrait()), "lay_out:orientation")
        {
            self.paper = Some(now.oriented(paper::ORIENTATIONS[i]));
        }
    }
}

/// What the user did in the box this frame.
pub enum Answer {
    Open,
    Cancel,
    Run(LayOut),
}

impl Dialog {
    /// On `scopes`, the one numbered `scope` chosen.
    pub fn new(doc: DocId, scopes: Vec<(String, Subject)>, scope: usize, on_sheet: OnSheet) -> Dialog {
        Dialog {
            doc,
            on: t!("parts_list.title"),
            checked: 0,
            scopes,
            scope,
            marks: MarksAsked::Occurrences,
            table: TableAsked::One,
            on_sheet,
        }
    }

    /// On the group `name`: `subject`, it or its `checked` parts checked.
    pub fn of_group(doc: DocId, name: String, subject: Subject, checked: usize, on_sheet: OnSheet) -> Dialog {
        Dialog { on: name.clone(), checked, ..Dialog::new(doc, vec![(name, subject)], 0, on_sheet) }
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
                let marks = [
                    (MarksAsked::Occurrences, v(t!("lay_out.marks_occurrences"), t!("lay_out.marks_occurrences_tip"))),
                    (MarksAsked::Parts, v(t!("lay_out.marks_parts"), t!("lay_out.marks_parts_tip"))),
                    (MarksAsked::None, v(t!("lay_out.marks_none"), String::new())),
                ];
                pick(f, &t!("lay_out.marks"), marks, &mut self.marks, "lay_out:marks");
                let tables = [
                    (TableAsked::One, v(t!("lay_out.table_one"), String::new())),
                    (TableAsked::ByGroup, v(t!("lay_out.table_by_group"), String::new())),
                    (TableAsked::None, v(t!("lay_out.table_none"), String::new())),
                ];
                pick(f, &t!("lay_out.table"), tables, &mut self.table, "lay_out:table");
                self.on_sheet.rows(f);
            })
        });
        match answer {
            BoxAnswer::Open | BoxAnswer::Side => Answer::Open,
            BoxAnswer::Cancel => Answer::Cancel,
            BoxAnswer::Run => Answer::Run(LayOut {
                subject: self.scopes[self.scope].1.clone(),
                marks: self.marks,
                table: self.table,
                presentation: self.on_sheet.presentation(),
                paper: self.on_sheet.paper(),
            }),
        }
    }
}

/// A list setting `value` to one of `values`.
fn pick<T: Copy + PartialEq>(f: &mut Form, label: &str, values: [(T, FormValue); 3], value: &mut T, handle: &str) {
    let now = values.iter().position(|(x, _)| x == value).unwrap_or(0);
    let (of, shown): (Vec<T>, Vec<FormValue>) = values.into_iter().unzip();
    if let Some(i) = f.list(label, &shown, now, handle) {
        *value = of[i];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The presentation shown first, its last sheet's paper followed until one is chosen.
    #[test]
    fn the_paper_follows_the_presentation() {
        let sheet = |id, paper| skraft_model::Sheet {
            id: Id(id),
            name: String::new(),
            paper,
            elements: Vec::new(),
            grid: 0.0,
            border: None,
            props: Default::default(),
        };
        let presentation = |id, sheets| skraft_model::Presentation {
            id: Id(id),
            name: String::new(),
            projection: Default::default(),
            props: Default::default(),
            sheets,
        };
        let high = Paper::A3.oriented(true);
        let d = Drawing {
            presentations: vec![presentation(1, vec![sheet(3, Paper::A4)]), presentation(2, vec![sheet(4, high)])],
            ..Drawing::default()
        };
        let mut on = OnSheet::new(&d, Some(Id(2)), Units::default());
        assert_eq!((on.presentation(), on.paper()), (Some(Id(2)), high));
        on.chosen = 0;
        assert_eq!(on.paper(), Paper::A4);
        on.chosen = 2;
        assert_eq!((on.presentation(), on.paper()), (None, Paper::DEFAULT), "a new one");
        on.paper = Some(Paper::A2);
        on.chosen = 1;
        assert_eq!(on.paper(), Paper::A2, "chosen by hand, it stays");
        assert_eq!(OnSheet::new(&Drawing::default(), None, Units::default()).presentation(), None);
    }
}
