//! The dialog choosing what a view shows (docs/ui/drawing.md#choosing-what-a-view-shows, decision
//! 0051): the whole model, a group of the parts list, or occurrences ticked in the model's tree.

use crate::workspaces::common::occurrence_name::{self, NameInk};
use std::collections::HashSet;

use skraft_i18n::t;
use skraft_model::cutlist::Group;
use skraft_model::{ComponentKind, Document, EntityPath, Id, PartsGroup, Subject};
use skraft_tools::Editor;
use skraft_tools::search::Matcher;

use crate::kit::widgets::{Confirm, ModalBox, Tick, confirm_buttons, tick, tree_row};
use crate::workspaces::common::cards::catalog::{LIST_ROW, LIST_THUMB};
use crate::workspaces::common::parts_table::{self, group_title, swatch, title_text};

/// The list's height and the dialog's width (points); a level's indent.
const LIST_HEIGHT: f32 = 340.0;
const WIDTH: f32 = 440.0;
const INDENT: f32 = 16.0;
/// Deepest level of the tree walked (a guard, as the document's own walks).
const MAX_DEPTH: usize = 64;

/// What the choice is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    /// A view to place.
    New,
    /// This view's content.
    Change(Id),
}

/// What the user did in the dialog this frame.
pub enum Answer {
    Open,
    Cancel,
    Done(Subject),
}

/// A line of the tree.
#[derive(Clone, Debug)]
struct Row {
    path: EntityPath,
    /// Its occurrence's own name (empty: none), its component's, and whether that one is
    /// automatic: written as everywhere (`occurrence_name`).
    own: String,
    def: String,
    auto: bool,
    component: Id,
    depth: usize,
    folder: bool,
}

/// The dialog's state (never saved).
#[derive(Clone, Debug)]
pub struct ViewPicker {
    pub purpose: Purpose,
    /// What it was opened on, or the group chosen since: kept as it is unless the user changes the
    /// ticks.
    original: Subject,
    checked: Vec<EntityPath>,
    touched: bool,
    search: String,
    unfolded: HashSet<Vec<Id>>,
    rows: Option<(u64, String, Vec<Row>)>,
}

/// A path's occurrences from the root, its own last.
fn chain(p: &EntityPath) -> Vec<Id> {
    p.chain().collect()
}

/// The first place component `target` stands under `component`.
pub(crate) fn first_path(doc: &Document, component: Id, target: Id, prefix: &mut Vec<Id>) -> Option<EntityPath> {
    if prefix.len() >= MAX_DEPTH {
        return None;
    }
    let ComponentKind::Module(a) = &doc.component(component).ok()?.kind else { return None };
    for o in a.children() {
        if o.component == target {
            return Some(EntityPath::new(prefix.clone(), o.id));
        }
        prefix.push(o.id);
        let found = first_path(doc, o.component, target, prefix);
        prefix.pop();
        if found.is_some() {
            return found;
        }
    }
    None
}

/// The rows of what stands under `component`: the unfolded ones, or all those matching a search,
/// flat.
fn walk(doc: &Document, component: Id, unfolded: &HashSet<Vec<Id>>, m: &Matcher, prefix: &mut Vec<Id>, out: &mut Vec<Row>) {
    if prefix.len() >= MAX_DEPTH {
        return;
    }
    let Ok(ComponentKind::Module(a)) = doc.component(component).map(|c| &c.kind) else { return };
    for o in a.children().iter().filter(|o| !o.hidden) {
        let Ok(c) = doc.component(o.component) else { continue };
        let folder = matches!(&c.kind, ComponentKind::Module(s) if !s.children().is_empty());
        if m.name([o.name.as_str(), c.name.as_str()]) {
            let depth = if m.is_active() { 0 } else { prefix.len() };
            let (own, def, auto) = (o.name.clone(), c.name.clone(), !c.named);
            out.push(Row { path: EntityPath::new(prefix.clone(), o.id), own, def, auto, component: o.component, depth, folder });
        }
        prefix.push(o.id);
        if folder && (m.is_active() || unfolded.contains(prefix.as_slice())) {
            walk(doc, o.component, unfolded, m, prefix, out);
        }
        prefix.pop();
    }
}

/// What ticking `paths` shows: none, the model; one occurrence, its component in its own axes;
/// several, where they stand.
pub fn subject_of_paths(doc: &Document, paths: &[EntityPath]) -> Subject {
    match paths {
        [] => Subject::Model,
        [one] => doc.resolve(one).map_or(Subject::Model, |o| Subject::Component(o.component)),
        _ => Subject::Occurrences(paths.to_vec()),
    }
}

impl ViewPicker {
    /// Opened on `subject`, what it shows ticked and in sight.
    pub fn new(doc: &Document, purpose: Purpose, subject: Subject) -> ViewPicker {
        let checked = Self::ticked_by(doc, &subject);
        let mut picker =
            ViewPicker { purpose, original: subject, checked, touched: false, search: String::new(), unfolded: HashSet::new(), rows: None };
        picker.unfold_ticked();
        picker
    }

    /// The rows `subject` ticks.
    fn ticked_by(doc: &Document, subject: &Subject) -> Vec<EntityPath> {
        match subject {
            Subject::Model => Vec::new(),
            Subject::Component(c) => first_path(doc, doc.root(), *c, &mut Vec::new()).into_iter().collect(),
            Subject::Occurrences(paths) => paths.clone(),
            Subject::Group(g) => skraft_model::cutlist::paths_in_group(doc, g),
        }
    }

    /// Puts the rows ticked in sight.
    fn unfold_ticked(&mut self) {
        for p in &self.checked {
            for n in 1..=p.occurrences.len() {
                self.unfolded.insert(p.occurrences[..n].to_vec());
            }
        }
        self.rows = None;
    }

    /// Chooses group `of`, which stays one as the model changes; its parts now ticked.
    fn choose_group(&mut self, doc: &Document, of: PartsGroup) {
        self.original = Subject::Group(of);
        self.checked = Self::ticked_by(doc, &self.original);
        self.touched = false;
        self.unfold_ticked();
    }

    /// The group chosen, its ticks left alone.
    fn group(&self) -> Option<PartsGroup> {
        match self.original {
            Subject::Group(g) if !self.touched => Some(g),
            _ => None,
        }
    }

    fn tick(&self, path: &EntityPath) -> Tick {
        let c = chain(path);
        if self.checked.iter().any(|p| chain(p) == c) {
            Tick::Yes
        } else if self.checked.iter().any(|p| c.starts_with(&chain(p))) {
            Tick::Covered
        } else {
            Tick::No
        }
    }

    /// Ticks or unticks a row; what it covers is no longer ticked apart.
    fn toggle(&mut self, path: &EntityPath) {
        match self.tick(path) {
            Tick::Covered => return,
            Tick::Yes => {
                let c = chain(path);
                self.checked.retain(|p| chain(p) != c);
            }
            Tick::No => {
                let c = chain(path);
                self.checked.retain(|p| !chain(p).starts_with(&c));
                self.checked.push(path.part_path());
            }
        }
        self.touched = true;
    }

    fn whole_model(&mut self) {
        self.checked.clear();
        self.touched = true;
    }

    fn subject(&self, doc: &Document) -> Subject {
        if self.touched { subject_of_paths(doc, &self.checked) } else { self.original.clone() }
    }

    /// The dialog, this frame; `groups`, the parts list's.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        e: &Editor,
        groups: &[Group],
        thumbnails: &mut crate::system::thumbnails::Thumbnails,
        doc_id: u64,
    ) -> Answer {
        let doc = e.document();
        let typing = ctx.memory(|m| m.focused().is_some());
        let revision = e.history().revision();
        let mut answer = Answer::Open;
        let title = match self.purpose {
            Purpose::New => t!("drawing.picker.title_new"),
            Purpose::Change(_) => t!("drawing.picker.title_change"),
        };
        let modal = ModalBox::form(egui::Id::unique("view_picker"), WIDTH, title).show(ctx, |m| {
            m.body(|ui| {
                let salt = ui.make_persistent_id("view_picker_search");
                crate::kit::search::field(ui, salt, "view_picker", &mut self.search, |_, _| {});
                ui.add_space(6.0);
                let rows = crate::kit::search::listed(&mut self.rows, revision, &self.search, || {
                    let mut rows = Vec::new();
                    walk(doc, doc.root(), &self.unfolded, &Matcher::new(&self.search), &mut Vec::new(), &mut rows);
                    rows
                })
                .clone();
                let searching = !self.search.trim().is_empty();
                // The whole model, above the tree.
                let all = self.checked.is_empty() && self.group().is_none();
                let (whole, ticked) = tree_row(ui, LIST_ROW, all, false, crate::kit::widgets::Band::None, |ui| {
                    let ticked = tick(ui, if all { Tick::Yes } else { Tick::No }).clicked();
                    ui.add(egui::Label::new(t!("drawing.subject.model")).selectable(false));
                    ticked
                });
                crate::kit::handles::publish(|| "view_picker.model".into(), whole.rect);
                if whole.clicked() || ticked {
                    self.whole_model();
                }
                ui.separator();
                let units = &doc.settings().units;
                let m = Matcher::new(&self.search);
                let groups: Vec<(&Group, (String, Option<String>))> = groups.iter().map(|g| (g, parts_table::title(g, units))).collect();
                let groups: Vec<_> =
                    groups.into_iter().filter(|(_, (name, dim))| m.name([title_text(name, dim.as_deref()).0.as_str()])).collect();
                let (mut toggled, mut folded, mut grouped) = (None, None, None);
                // The library's size: one thumbnail each, drawn once.
                let px = ((crate::system::thumbnails::TILE * ctx.pixels_per_point()).round() as u32).clamp(16, 512);
                egui::ScrollArea::vertical()
                    .id_salt("view_picker_rows")
                    .max_height(LIST_HEIGHT)
                    .min_scrolled_height(LIST_HEIGHT)
                    .auto_shrink(false)
                    .scroll_source(crate::kit::touch::scroll(ui.ctx()))
                    // The parts list's groups, then the model's tree.
                    .show_rows(ui, LIST_ROW, groups.len() + rows.len(), |ui, range| {
                        ui.set_min_width(ui.available_width());
                        for k in range {
                            if let Some((g, (name, dim))) = groups.get(k) {
                                let of = g.kind.group();
                                let on = self.group() == Some(of);
                                let (response, ticked) = tree_row(ui, LIST_ROW, on, false, crate::kit::widgets::Band::None, |ui| {
                                    let ticked = tick(ui, if on { Tick::Yes } else { Tick::No }).clicked();
                                    swatch(ui, e, g);
                                    ui.add(
                                        egui::Label::new(group_title(ui, name, dim.as_deref(), false, true)).selectable(false).truncate(),
                                    );
                                    ticked
                                });
                                crate::kit::handles::publish(|| format!("view_picker.group:{k}"), response.rect);
                                if k + 1 == groups.len() && !rows.is_empty() {
                                    let y = response.rect.bottom() + ui.spacing().item_spacing.y / 2.0;
                                    ui.painter().hline(ui.max_rect().x_range(), y, ui.visuals().widgets.noninteractive.bg_stroke);
                                }
                                if (response.clicked() || ticked) && !on {
                                    grouped = Some(of);
                                }
                                continue;
                            }
                            let row = &rows[k - groups.len()];
                            let ticks = self.tick(&row.path);
                            let key = chain(&row.path);
                            let open = self.unfolded.contains(&key);
                            let (response, (fold, ticked)) =
                                tree_row(ui, LIST_ROW, ticks == Tick::Yes, ticks == Tick::Covered, crate::kit::widgets::Band::None, |ui| {
                                    ui.add_space(row.depth as f32 * INDENT);
                                    let fold = if row.folder && !searching {
                                        let id = egui::Id::unique(("view_picker_fold", &key));
                                        crate::kit::widgets::fold_chevron(ui, id, open)
                                    } else {
                                        crate::kit::widgets::fold_room(ui);
                                        false
                                    };
                                    let ticked = tick(ui, ticks).clicked();
                                    let (thumb, _) = ui.allocate_exact_size(egui::Vec2::splat(LIST_THUMB), egui::Sense::hover());
                                    if let Some(texture) = thumbnails.get(doc_id, e, row.component, px) {
                                        let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                                        ui.painter().image(texture, thumb, uv, egui::Color32::WHITE);
                                    }
                                    let v = ui.visuals();
                                    let size = egui::TextStyle::Body.resolve(ui.style()).size;
                                    let ink = NameInk { size, ink: v.text_color(), weak: v.weak_text_color() };
                                    let name = occurrence_name::job(&row.own, &row.def, row.auto, ink);
                                    ui.add(egui::Label::new(name).selectable(false).truncate());
                                    (fold, ticked)
                                });
                            crate::kit::handles::publish(|| format!("view_picker.row:{}", row.path.entity.0), response.rect);
                            if fold {
                                folded = Some(key);
                            } else if response.clicked() || ticked {
                                toggled = Some(row.path.clone());
                            }
                        }
                    });
                if let Some(of) = grouped {
                    self.choose_group(doc, of);
                }
                if let Some(path) = toggled {
                    self.toggle(&path);
                }
                if let Some(key) = folded {
                    if !self.unfolded.remove(&key) {
                        self.unfolded.insert(key);
                    }
                    self.rows = None;
                }
            });
            let label = match self.purpose {
                Purpose::New => t!("drawing.picker.place"),
                Purpose::Change(_) => t!("drawing.picker.apply"),
            };
            m.foot(|ui| match confirm_buttons(ui, "view_picker", label, true, t!("naming.cancel")) {
                Some(Confirm::Ok) => answer = Answer::Done(self.subject(doc)),
                Some(Confirm::Cancel) => answer = Answer::Cancel,
                None => {}
            });
        });
        if thumbnails.pending() {
            ctx.request_repaint();
        }
        if matches!(answer, Answer::Open) && !typing && modal.entered() {
            answer = Answer::Done(self.subject(doc));
        }
        if matches!(answer, Answer::Open) && modal.cancelled() {
            answer = Answer::Cancel;
        }
        answer
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(chain: &[u64]) -> EntityPath {
        let (last, first) = chain.split_last().unwrap();
        EntityPath::new(first.iter().map(|i| Id(*i)).collect(), Id(*last))
    }

    #[test]
    fn a_row_ticked_takes_in_what_it_holds_and_covers_it() {
        let mut p = ViewPicker::new(&Document::new(), Purpose::New, Subject::Model);
        p.toggle(&path(&[1, 2]));
        p.toggle(&path(&[1]));
        assert_eq!(p.checked, vec![path(&[1])], "the child is held by its parent now");
        assert_eq!(p.tick(&path(&[1, 2])), Tick::Covered);
        p.toggle(&path(&[1, 2]));
        assert_eq!(p.checked, vec![path(&[1])], "a covered row does not change");
        p.toggle(&path(&[1]));
        assert!(p.checked.is_empty());
    }

    #[test]
    fn a_group_chosen_stays_one_until_a_row_is_ticked() {
        let doc = Document::new();
        let mut p = ViewPicker::new(&doc, Purpose::New, Subject::Model);
        p.toggle(&path(&[1]));
        p.choose_group(&doc, PartsGroup::Bare);
        assert_eq!((p.subject(&doc), p.group()), (Subject::Group(PartsGroup::Bare), Some(PartsGroup::Bare)));
        p.toggle(&path(&[1]));
        p.toggle(&path(&[2]));
        assert_eq!((p.subject(&doc), p.group()), (Subject::Occurrences(vec![path(&[1]), path(&[2])]), None));
    }

    #[test]
    fn opened_and_left_alone_it_keeps_its_subject() {
        let doc = Document::new();
        let gone = Subject::Component(Id(999));
        let mut p = ViewPicker::new(&doc, Purpose::Change(Id(1)), gone.clone());
        assert_eq!(p.subject(&doc), gone, "no row stands for it, and nothing was changed");
        p.whole_model();
        assert_eq!(p.subject(&doc), Subject::Model);
    }
}
