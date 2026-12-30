//! « Mettre en plan… » (docs/ui/parts-list.md#laying-out): the list's parts on a new sheet, or
//! one each: their views, their marks and their parts list. An action box (decision 0067).

use serde::{Deserialize, Serialize};
use skraft_i18n::t;
use skraft_model::{Document, Drawing, Id, Paper, Source, Subject, Units};

use crate::docs::DocId;
use crate::kit::style::Tip;
use crate::kit::widgets::{ActionBox, BoxAnswer, FieldLook, Form, FormValue, PresetMenu, Reset, Tick, form, live_field, tick};
use crate::presets::{Preset, PresetEvent};
use crate::workspaces::common::lay_out::{DimsAsked, LayOut, MarksAsked, SheetAsked, TableAsked, ViewsAsked};
use crate::workspaces::common::paper;
use crate::workspaces::parts::table::Limit;

/// The box's settings, kept from a time to the next and in its presets: not what is the
/// document's, the parts, the title and the presentation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// Of a sheet holding several parts, and of one part's: what suits one does not suit the other.
    together: Shown,
    alone: Shown,
    /// A sheet a part, asked.
    each: bool,
    /// Each of them titled by its part's name.
    titled: bool,
    /// The paper; none, the presentation's.
    paper: Option<Paper>,
}

/// What a sheet shows of its parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Shown {
    views: ViewsAsked,
    dims: DimsAsked,
    marks: MarksAsked,
    table: TableAsked,
}

impl Preset for Settings {
    const DICTIONARY: &'static str = "lay_out";

    /// One part has one number, its row in the parts list tells it: no mark.
    fn origin(_units: &Units) -> Self {
        let shown = |views, marks| Shown { views, dims: DimsAsked::Overall, marks, table: TableAsked::One };
        Settings {
            together: shown(ViewsAsked::Iso, MarksAsked::Occurrences),
            alone: shown(ViewsAsked::ThreeAndIso, MarksAsked::None),
            each: false,
            titled: true,
            paper: None,
        }
    }
}

/// The box open on a document's parts list.
pub struct Dialog {
    pub doc: DocId,
    /// What it is on: the list, or a group's name.
    on: String,
    /// What limits the group to some of its parts.
    limit: Limit,
    scopes: Vec<Scope>,
    scope: usize,
    settings: Settings,
    /// The title typed; else the scope's.
    title: Option<String>,
    on_sheet: OnSheet,
    menu: PresetMenu,
}

/// What may be laid out.
pub struct Scope {
    label: String,
    subject: Subject,
    title: String,
    /// The one part it holds, drawn in its own axes by several views.
    part: Option<Id>,
    /// The parts made it holds, a sheet each when asked, and their names.
    parts: Vec<(Id, String)>,
}

impl Scope {
    /// `subject` under `label`, `title` its sheet's unless it is one part's; `order`, the parts in
    /// the parts list's.
    pub fn new(doc: &Document, label: String, subject: Subject, title: String, order: &[Id]) -> Scope {
        let listed = doc.listed_in(&subject);
        let first = listed.first().map(|l| l.component);
        let part = first.filter(|c| listed.iter().all(|l| l.component == *c) && doc.part(*c).is_ok());
        let title = part.and_then(|p| doc.component(p).ok()).map_or(title, |c| c.name.clone());
        let held: skraft_model::FastSet<Id> = listed.iter().map(|l| l.component).collect();
        let made = |c: &Id| doc.component(*c).ok().filter(|k| k.source == Source::Made && k.as_part().is_some());
        let parts = order.iter().filter(|c| held.contains(c)).filter_map(|c| Some((*c, made(c)?.name.clone()))).collect();
        Scope { label, subject, title, part, parts }
    }
}

/// The sheet it is laid out on: where it goes, its paper.
pub struct OnSheet {
    /// The document's presentations: their names, the paper of a sheet added to them.
    presentations: Vec<(Id, String, Paper)>,
    /// The one chosen, past the last a new one.
    chosen: usize,
    /// The settings' or the one chosen by hand; else the presentation's.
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
    /// Laid out so, with these settings.
    Run(LayOut, Settings),
    /// The presets' menu decided this, on the box's settings.
    Preset(PresetEvent, Settings),
}

impl Dialog {
    /// On `scopes`, the one numbered `scope` chosen, with `settings`.
    pub fn new(doc: DocId, scopes: Vec<Scope>, scope: usize, on_sheet: OnSheet, settings: Settings) -> Dialog {
        let mut dialog = Dialog {
            doc,
            on: t!("parts_list.title"),
            limit: Limit::None,
            scopes,
            scope,
            settings: settings.clone(),
            title: None,
            on_sheet,
            menu: PresetMenu::default(),
        };
        dialog.fill(settings);
        dialog
    }

    /// Shows `settings`.
    pub fn fill(&mut self, settings: Settings) {
        self.on_sheet.paper = settings.paper;
        self.settings = settings;
    }

    /// Its settings as shown, the paper with them.
    fn settings(&self) -> Settings {
        Settings { paper: Some(self.on_sheet.paper()), ..self.settings.clone() }
    }

    /// On a group: `scope`, it or the parts `limit` leaves.
    pub fn of_group(doc: DocId, scope: Scope, limit: Limit, on_sheet: OnSheet, settings: Settings) -> Dialog {
        Dialog { on: scope.label.clone(), limit, ..Dialog::new(doc, vec![scope], 0, on_sheet, settings) }
    }

    fn one_part(&self) -> bool {
        self.scopes[self.scope].part.is_some()
    }

    /// Is a sheet a part made: asked, and there are several?
    fn each(&self) -> bool {
        self.settings.each && self.scopes[self.scope].parts.len() > 1
    }

    /// What its sheets show: one part's settings, or several's.
    fn shown(&self) -> Shown {
        if self.one_part() || self.each() { self.settings.alone } else { self.settings.together }
    }

    fn shown_mut(&mut self) -> &mut Shown {
        if self.one_part() || self.each() { &mut self.settings.alone } else { &mut self.settings.together }
    }

    /// What it asks now: one part in its own axes, when several views show it.
    fn asked(&self) -> LayOut {
        let scope = &self.scopes[self.scope];
        let Shown { views, dims, marks, table } = self.shown();
        let title = self.title.as_ref().unwrap_or(&scope.title).trim().to_owned();
        let own = scope.part.filter(|_| views != ViewsAsked::Iso).map(Subject::Component);
        let sheets = if self.each() {
            scope.parts.iter().map(|(p, name)| SheetAsked { subject: Subject::Component(*p), name: Some(name.clone()) }).collect()
        } else {
            let subject = own.unwrap_or_else(|| scope.subject.clone());
            vec![SheetAsked { subject, name: (!title.is_empty()).then_some(title) }]
        };
        LayOut {
            sheets,
            titled: self.settings.titled || !self.each(),
            views,
            dims: if views == ViewsAsked::Iso { DimsAsked::None } else { dims },
            marks,
            table,
            presentation: self.on_sheet.presentation(),
            paper: self.on_sheet.paper(),
        }
    }

    /// One sheet, or one a part when there are several.
    fn sheets_row(&mut self, f: &mut Form) {
        let count = self.scopes[self.scope].parts.len();
        if count < 2 {
            return;
        }
        let v = |label: String, help: String| FormValue { label, help, enabled: true };
        let values = [
            (false, v(t!("lay_out.sheets_one"), String::new())),
            (true, v(t!("lay_out.sheets_each", count = count), t!("lay_out.sheets_each_tip"))),
        ];
        let each = &mut self.settings.each;
        *each = pick(f, &t!("lay_out.sheets"), values, *each, "lay_out:sheets").unwrap_or(*each);
    }

    /// The sheet's title: the scope's until one is typed; of a sheet a part, whether they have one.
    fn title_row(&mut self, f: &mut Form) {
        if self.each() {
            let (clicked, rect) = f.row(&t!("lay_out.sheet_title"), false, |ui| {
                tick(ui, if self.settings.titled { Tick::Yes } else { Tick::No }).tip(t!("lay_out.titled_tip")).clicked()
            });
            crate::kit::handles::publish(|| "lay_out:titled".to_owned(), rect);
            self.settings.titled ^= clicked;
            return;
        }
        let mut text = self.title.clone().unwrap_or_else(|| self.scopes[self.scope].title.clone());
        f.row(&t!("lay_out.sheet_title"), false, |ui| {
            let look = FieldLook {
                hint: None,
                tip: Some(&t!("lay_out.sheet_title_tip")),
                width: ui.available_width(),
                align: egui::Align2::LEFT_CENTER,
                lit: false,
                bad: false,
                addon: None,
                unit: "",
                handle: Some("lay_out:title".into()),
                reset: Reset::Empty,
            };
            live_field(ui, egui::Id::unique("lay_out.title"), &mut text, look);
        });
        if self.title.is_some() || text != self.scopes[self.scope].title {
            self.title = Some(text);
        }
    }

    /// Draws the box; `names`, the named presets of its settings.
    pub fn show(&mut self, ctx: &egui::Context, names: &[String]) -> Answer {
        let mut menu = std::mem::take(&mut self.menu);
        let box_ = ActionBox::new("lay_out", t!("lay_out.title"), t!("lay_out.ok"))
            .subject(self.on.clone())
            .scope(super::limited_scope(|parts| t!("lay_out.scope", parts = parts), self.limit))
            .guide("parts");
        let (answer, event) = box_.show(ctx, Some((&mut menu, names)), |ui, _| {
            form(ui, |f| {
                let v = |label: String, help: String| FormValue { label, help, enabled: true };
                let scopes: Vec<FormValue> = self.scopes.iter().map(|s| v(s.label.clone(), String::new())).collect();
                // One only: nothing to choose.
                if scopes.len() > 1
                    && let Some(i) = f.list(&t!("lay_out.parts"), &scopes, self.scope, "lay_out:parts")
                {
                    self.scope = i;
                }
                let views = [
                    (ViewsAsked::Iso, v(t!("lay_out.views_iso"), String::new())),
                    (ViewsAsked::Three, v(t!("lay_out.views_three"), t!("lay_out.views_three_tip"))),
                    (ViewsAsked::ThreeAndIso, v(t!("lay_out.views_three_iso"), t!("lay_out.views_three_iso_tip"))),
                ];
                let shown = self.shown_mut();
                shown.views = pick(f, &t!("lay_out.views"), views, shown.views, "lay_out:views").unwrap_or(shown.views);
                if shown.views != ViewsAsked::Iso {
                    let dims = [
                        (DimsAsked::Overall, v(t!("lay_out.dims_overall"), t!("lay_out.dims_overall_tip"))),
                        (DimsAsked::Machinings, v(t!("lay_out.dims_machinings"), t!("lay_out.dims_machinings_tip"))),
                        (DimsAsked::None, v(t!("lay_out.dims_none"), String::new())),
                    ];
                    shown.dims = pick(f, &t!("lay_out.dims"), dims, shown.dims, "lay_out:dims").unwrap_or(shown.dims);
                }
                let marks = [
                    (MarksAsked::Occurrences, v(t!("lay_out.marks_occurrences"), t!("lay_out.marks_occurrences_tip"))),
                    (MarksAsked::Parts, v(t!("lay_out.marks_parts"), t!("lay_out.marks_parts_tip"))),
                    (MarksAsked::None, v(t!("lay_out.marks_none"), String::new())),
                ];
                shown.marks = pick(f, &t!("lay_out.marks"), marks, shown.marks, "lay_out:marks").unwrap_or(shown.marks);
                let tables = [
                    (TableAsked::One, v(t!("lay_out.table_one"), String::new())),
                    (TableAsked::ByGroup, v(t!("lay_out.table_by_group"), String::new())),
                    (TableAsked::None, v(t!("lay_out.table_none"), String::new())),
                ];
                shown.table = pick(f, &t!("lay_out.table"), tables, shown.table, "lay_out:table").unwrap_or(shown.table);
                f.section(&t!("lay_out.sheet"));
                self.sheets_row(f);
                self.title_row(f);
                self.on_sheet.rows(f);
            })
        });
        self.menu = menu;
        if let Some(event) = event {
            return Answer::Preset(event, self.settings());
        }
        match answer {
            BoxAnswer::Open | BoxAnswer::Side => Answer::Open,
            BoxAnswer::Cancel => Answer::Cancel,
            BoxAnswer::Run => Answer::Run(self.asked(), self.settings()),
        }
    }
}

/// A list of `values`, `now` chosen: another one picked.
fn pick<T: Copy + PartialEq, const N: usize>(f: &mut Form, label: &str, values: [(T, FormValue); N], now: T, handle: &str) -> Option<T> {
    let chosen = values.iter().position(|(x, _)| *x == now).unwrap_or(0);
    let (of, shown): (Vec<T>, Vec<FormValue>) = values.into_iter().unzip();
    f.list(label, &shown, chosen, handle).map(|i| of[i])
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

    /// One part is asked in three views, in its own axes, without marks; several, a sheet
    /// each when told, in the parts list's order; what is chosen for one part is not for several,
    /// and comes back the next time.
    #[test]
    fn what_is_asked_suits_the_scope() {
        use glam::{DAffine3, DVec3};
        let mut h = skraft_model::History::new(Document::new());
        let context = h.document().root();
        let mut place = |x: f64| {
            let primitive = skraft_model::Primitive::Box { origin: DVec3::X * x, size: DVec3::new(300.0, 200.0, 18.0) };
            let add = skraft_model::Operation::AddPrimitive { context, primitive, placement: DAffine3::IDENTITY, material: None };
            h.apply(add).unwrap().created[0]
        };
        let one = place(0.0);
        let two = place(500.0);
        let doc = h.document();
        let alone = Subject::Occurrences(vec![skraft_model::EntityPath::root(one)]);
        let of = |o: Id| doc.resolve(&skraft_model::EntityPath::root(o)).unwrap().component;
        let order = [of(two), of(one)];
        let scopes = vec![
            Scope::new(doc, "Tout".into(), Subject::Model, "Caisson".into(), &order),
            Scope::new(doc, "Cochées".into(), alone.clone(), "Caisson".into(), &order),
        ];
        let part = scopes[1].part.expect("one part");
        assert!(scopes[0].part.is_none());
        let origin = Settings::origin(&Units::default());
        let mut b = Dialog::new(DocId::default(), scopes, 0, OnSheet::new(&Drawing::default(), None, Units::default()), origin.clone());
        let all = b.asked();
        let sheet = |subject, name: Option<&str>| vec![SheetAsked { subject, name: name.map(str::to_owned) }];
        let name = |p| doc.component(p).unwrap().name.as_str();
        assert_eq!((all.views, all.marks, all.table), (ViewsAsked::Iso, MarksAsked::Occurrences, TableAsked::One));
        assert_eq!(all.dims, DimsAsked::None, "none on an isometric view");
        assert_eq!(all.sheets, sheet(Subject::Model, Some("Caisson")));
        (b.settings.each, b.settings.titled) = (true, false);
        let each = b.asked();
        let parts = order.map(|p| sheet(Subject::Component(p), Some(name(p)))).concat();
        assert_eq!((each.sheets, each.titled), (parts, false));
        assert_eq!((each.views, each.marks, each.table), (ViewsAsked::ThreeAndIso, MarksAsked::None, TableAsked::One));
        assert_eq!(each.dims, DimsAsked::Overall);
        b.scope = 1;
        let own = b.asked();
        assert_eq!((own.views, own.marks, own.table), (ViewsAsked::ThreeAndIso, MarksAsked::None, TableAsked::One));
        assert_eq!((own.sheets, own.titled), (sheet(Subject::Component(part), Some(name(part))), true), "one sheet, whatever was asked");
        (b.shown_mut().views, b.shown_mut().table, b.title) = (ViewsAsked::Iso, TableAsked::None, Some("  ".into()));
        let own = b.asked();
        assert_eq!((own.sheets, own.table), (sheet(alone, None), TableAsked::None), "where it stands, without a title");
        b.on_sheet.paper = Some(Paper::A3);
        let mut kept = crate::presets::Presets::default();
        kept.set_last(&b.settings());
        let mut next = Dialog::new(
            DocId::default(),
            vec![b.scopes.remove(0)],
            0,
            OnSheet::new(&Drawing::default(), None, Units::default()),
            kept.last(&Units::default()),
        );
        assert_eq!(
            (next.asked().views, next.asked().table, next.asked().paper),
            (ViewsAsked::Iso, TableAsked::None, Paper::A3),
            "a sheet each again"
        );
        next.settings.each = false;
        assert_eq!(
            (next.asked().views, next.asked().marks, next.asked().table),
            (ViewsAsked::Iso, MarksAsked::Occurrences, TableAsked::One),
            "several's own"
        );
        next.fill(origin);
        assert_eq!(next.asked().paper, Paper::DEFAULT, "the presentation's again");
    }
}
