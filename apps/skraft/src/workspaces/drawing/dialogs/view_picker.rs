//! The dialog choosing what a view shows (docs/ui/drawing.md#choosing-what-a-view-shows, decision
//! 0100): two filters side by side, where in the model and which groups of the parts list.

use crate::workspaces::common::occurrence_name::{self, NameInk};
use std::collections::{HashMap, HashSet};

use skraft_i18n::{t, tp};
use skraft_model::cutlist::Group;
use skraft_model::{ComponentKind, Document, EntityPath, GroupPick, Id, Subject, listed_within};
use skraft_tools::Editor;
use skraft_tools::search::Matcher;

use crate::kit::widgets::{Band, Confirm, ModalBox, Segment, TextButton, Tick, confirm_buttons, segmented, tick, tree_row};
use crate::workspaces::common::cards::catalog::{LIST_ROW, LIST_THUMB};
use crate::workspaces::common::parts_table::{self, group_title, swatch, title_text};

/// The lists' height and the dialog's width (points); a level's indent.
const LIST_HEIGHT: f32 = 320.0;
const WIDTH: f32 = 720.0;
/// Between the two lists; narrower than `STACKED`, one is above the other, each of half the
/// height.
const GUTTER: f32 = 14.0;
const STACKED: f32 = 520.0;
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

/// A part of a group: its component, all its occurrences.
#[derive(Clone, Debug, PartialEq)]
struct PartLine {
    component: Id,
    name: String,
    count: Count,
}

/// How many parts of a line the other filter lets through, of how many.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Count {
    kept: usize,
    total: usize,
}

impl Count {
    fn add(&mut self, kept: bool) {
        self.kept += usize::from(kept);
        self.total += 1;
    }

    /// « 5 », « 5 sur 11 »; nothing where the parts list counts nothing.
    fn text(self) -> String {
        match self {
            Count { total: 0, .. } => String::new(),
            Count { kept, total } if kept == total => total.to_string(),
            Count { kept, total } => t!("drawing.picker.of", count = kept, total = total),
        }
    }
}

/// What each line lets through, for a revision and a choice.
#[derive(Clone, Debug, Default)]
struct Tally {
    key: (u64, u64),
    /// By an occurrence's chain.
    nodes: HashMap<Vec<Id>, Count>,
    /// The groups, in the parts list's order, with their parts.
    groups: Vec<(Count, Vec<PartLine>)>,
    /// The parts shown.
    shown: usize,
}

/// The dialog's state (never saved).
#[derive(Clone, Debug)]
pub struct ViewPicker {
    pub purpose: Purpose,
    /// What it was opened on: kept as it is unless the user changes the choice.
    original: Subject,
    /// Where in the model: these occurrences, none for all of it.
    within: Vec<EntityPath>,
    /// Which groups of the parts list, none for all of them.
    picks: Vec<GroupPick>,
    /// One occurrence alone is shown where it stands, not in its own axes.
    in_place: bool,
    /// How many times the choice changed.
    changes: u64,
    search: String,
    unfolded: HashSet<Vec<Id>>,
    unfolded_groups: Vec<skraft_model::PartsGroup>,
    rows: Option<(u64, String, Vec<Row>)>,
    tally: Option<Tally>,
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

/// The names of `names`, each once, the first two written: « A, B et 3 autres ».
pub(crate) fn listing(names: impl Iterator<Item = String>) -> String {
    let mut all: Vec<String> = Vec::new();
    for n in names {
        if !all.contains(&n) {
            all.push(n);
        }
    }
    match all.as_slice() {
        [] => String::new(),
        [a] => a.clone(),
        [a, b] => t!("drawing.picker.and", first = a, last = b),
        [a, b, rest @ ..] => tp!("drawing.picker.and_others", rest.len(), first = a, second = b),
    }
}

/// What a choice shows, in words: « CP Bouleau / 18, dans Caisson gauche »; empty for the whole
/// model.
fn described(doc: &Document, picks: &[GroupPick], within: &[EntityPath]) -> String {
    let place = listing(within.iter().map(|p| {
        let Ok(o) = doc.resolve(p) else { return "—".into() };
        if o.name.is_empty() { doc.component(o.component).map_or_else(|_| "—".into(), |c| c.name.clone()) } else { o.name.clone() }
    }));
    let what = listing(picks.iter().map(|p| match p.component {
        Some(c) => doc.component(c).map_or_else(|_| "—".into(), |c| c.name.clone()),
        None => parts_table::group_name(doc, &p.group),
    }));
    match (what.is_empty(), place.is_empty()) {
        (true, _) => place,
        (false, true) => what,
        (false, false) => t!("drawing.picker.within", what = what, place = place),
    }
}

/// What a view of `subject` shows, in a few words (its entity info).
pub fn subject_name(doc: &Document, subject: &Subject) -> String {
    match subject {
        Subject::Model => t!("drawing.subject.model"),
        Subject::Component(c) => doc.component(*c).map_or_else(|_| "—".into(), |c| c.name.clone()),
        Subject::Occurrences(paths) if paths.len() == 1 => described(doc, &[], paths),
        Subject::Occurrences(paths) => t!("drawing.subject.occurrences", count = paths.len()),
        Subject::Groups { groups, within } => described(doc, groups, within),
    }
}

/// The occurrences right under the one at `chain` (none: the root's), hidden or not.
fn children(doc: &Document, chain: &[Id]) -> Vec<Id> {
    match doc.component_at(chain).and_then(|(c, _)| doc.component(c)).map(|c| &c.kind) {
        Ok(ComponentKind::Module(m)) => m.children().iter().map(|o| o.id).collect(),
        _ => Vec::new(),
    }
}

/// The components of a group's rows, each once: both hands of one are one line.
fn components(g: &Group) -> Vec<Id> {
    let mut out: Vec<Id> = Vec::new();
    for r in &g.rows {
        if !out.contains(&r.component) {
            out.push(r.component);
        }
    }
    out
}

impl ViewPicker {
    /// Opened on `subject`, what it shows ticked and in sight.
    pub fn new(doc: &Document, purpose: Purpose, subject: Subject) -> ViewPicker {
        let (within, picks) = match &subject {
            Subject::Model => (Vec::new(), Vec::new()),
            Subject::Component(c) => (first_path(doc, doc.root(), *c, &mut Vec::new()).into_iter().collect(), Vec::new()),
            Subject::Occurrences(paths) => (paths.clone(), Vec::new()),
            Subject::Groups { groups, within } => (within.clone(), groups.clone()),
        };
        // The rows ticked, in sight.
        let mut unfolded = HashSet::new();
        for p in &within {
            for n in 1..=p.occurrences.len() {
                unfolded.insert(p.occurrences[..n].to_vec());
            }
        }
        ViewPicker {
            purpose,
            in_place: matches!(&subject, Subject::Occurrences(paths) if paths.len() == 1),
            original: subject,
            unfolded_groups: picks.iter().filter(|p| p.component.is_some()).map(|p| p.group).collect(),
            within,
            picks,
            changes: 0,
            search: String::new(),
            unfolded,
            rows: None,
            tally: None,
        }
    }

    fn holds(&self, chain_of: &[Id]) -> bool {
        self.within.iter().any(|p| p.chain().eq(chain_of.iter().copied()))
    }

    fn tick(&self, path: &EntityPath) -> Tick {
        let c = chain(path);
        if self.holds(&c) {
            Tick::Yes
        } else if self.within.iter().any(|p| c.starts_with(&chain(p))) {
            Tick::Covered
        } else if self.within.iter().any(|p| chain(p).starts_with(&c)) {
            Tick::Partly
        } else {
            Tick::No
        }
    }

    /// Ticks or unticks a row. One ticked takes in what it holds; one unticked under a module
    /// ticked leaves the rest of it ticked; the last of a module's ticked back is the module.
    fn toggle(&mut self, doc: &Document, path: &EntityPath) {
        let c = chain(path);
        let drop = |within: &mut Vec<EntityPath>, of: &[Id]| within.retain(|p| !p.chain().eq(of.iter().copied()));
        match self.tick(path) {
            Tick::Yes => drop(&mut self.within, &c),
            Tick::Covered => {
                let Some(above) = (1..c.len()).find(|n| self.holds(&c[..*n])) else { return };
                drop(&mut self.within, &c[..above]);
                for n in above..c.len() {
                    let others = children(doc, &c[..n]).into_iter().filter(|o| *o != c[n]);
                    self.within.extend(others.map(|o| EntityPath::new(c[..n].to_vec(), o)));
                }
            }
            Tick::Partly | Tick::No => {
                let mut c = c;
                self.within.retain(|p| !chain(p).starts_with(&c));
                while c.len() > 1 {
                    let up = &c[..c.len() - 1];
                    let held = children(doc, up);
                    let whole = held.len() > 1 && held.iter().all(|o| *o == c[c.len() - 1] || self.holds(&[up, &[*o]].concat()));
                    if !whole {
                        break;
                    }
                    self.within.retain(|p| !chain(p).starts_with(up));
                    c.pop();
                }
                self.within.extend(EntityPath::from_chain(&c));
            }
        }
        self.changes += 1;
    }

    /// The tick of group `g`, or of its parts of `component`.
    fn group_tick(&self, g: &Group, component: Option<Id>) -> Tick {
        let group = g.kind.group();
        let has = |component| self.picks.contains(&GroupPick { group, component });
        match component {
            None if has(None) => Tick::Yes,
            None if self.picks.iter().any(|p| p.group == group) => Tick::Partly,
            Some(_) if has(None) => Tick::Covered,
            Some(_) if has(component) => Tick::Yes,
            _ => Tick::No,
        }
    }

    /// Ticks or unticks group `g`, or its parts of `component`, as [`ViewPicker::toggle`] does a
    /// module and what it holds.
    fn toggle_group(&mut self, g: &Group, component: Option<Id>) {
        let group = g.kind.group();
        let was = self.group_tick(g, component);
        let part = |c| GroupPick { group, component: Some(c) };
        match component {
            None => {
                self.picks.retain(|p| p.group != group);
                if was != Tick::Yes {
                    self.picks.push(GroupPick::whole(group));
                }
            }
            Some(c) => match was {
                Tick::Yes => self.picks.retain(|p| *p != part(c)),
                Tick::Covered => {
                    self.picks.retain(|p| p.group != group);
                    self.picks.extend(components(g).into_iter().filter(|o| *o != c).map(part));
                }
                _ => {
                    self.picks.push(part(c));
                    if components(g).into_iter().all(|o| self.picks.contains(&part(o))) {
                        self.picks.retain(|p| p.group != group);
                        self.picks.push(GroupPick::whole(group));
                    }
                }
            },
        }
        self.changes += 1;
    }

    /// Is one occurrence shown alone, in axes to choose?
    fn alone(&self) -> bool {
        self.within.len() == 1 && self.picks.is_empty()
    }

    fn subject(&self, doc: &Document) -> Subject {
        if self.changes == 0 {
            self.original.clone()
        } else if !self.picks.is_empty() {
            Subject::Groups { groups: self.picks.clone(), within: self.within.clone() }
        } else if self.alone() && self.in_place {
            Subject::Occurrences(self.within.clone())
        } else {
            subject_of_paths(doc, &self.within)
        }
    }

    /// Counts what each line lets through, when the document or the choice changed.
    fn count(&mut self, doc: &Document, revision: u64, groups: &[Group]) {
        let key = (revision, self.changes);
        if self.tally.as_ref().is_some_and(|t| t.key == key) {
            return;
        }
        // A group kept by a view is the list's, a hair apart in its dimension.
        let tolerance = skraft_model::cutlist::tolerance(&doc.settings().units);
        let listed = |of: &skraft_model::PartsGroup| groups.iter().map(|g| g.kind.group()).find(|g| of.is(g, tolerance)).unwrap_or(*of);
        self.picks.iter_mut().for_each(|p| p.group = listed(&p.group));
        self.unfolded_groups.iter_mut().for_each(|g| *g = listed(g));
        let within: Vec<Vec<Id>> = self.within.iter().map(chain).collect();
        let mut tally = Tally { key, ..Tally::default() };
        for g in groups {
            let mut count = Count::default();
            let mut parts: Vec<PartLine> = Vec::new();
            for r in &g.rows {
                let picked = self.picks.is_empty() || self.group_tick(g, Some(r.component)) != Tick::No;
                let k = parts.iter().position(|p| p.component == r.component).unwrap_or_else(|| {
                    parts.push(PartLine { component: r.component, name: r.name.clone(), count: Count::default() });
                    parts.len() - 1
                });
                for p in &r.paths {
                    let c = chain(p);
                    let inside = within.is_empty() || within.iter().any(|w| listed_within(&c, w));
                    count.add(inside);
                    parts[k].count.add(inside);
                    tally.shown += usize::from(inside && picked);
                    for n in 1..=c.len() {
                        tally.nodes.entry(c[..n].to_vec()).or_default().add(picked);
                    }
                }
            }
            tally.groups.push((count, parts));
        }
        self.tally = Some(tally);
    }

    /// Do the two filters leave nothing?
    fn empty(&self) -> bool {
        !self.picks.is_empty() && self.tally.as_ref().is_some_and(|t| t.shown == 0)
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
        self.count(doc, revision, groups);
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
                if ui.available_width() < STACKED {
                    self.model_side(ui, e, revision, LIST_HEIGHT / 2.0, thumbnails, doc_id);
                    ui.add_space(6.0);
                    self.groups_side(ui, e, groups, LIST_HEIGHT / 2.0);
                } else {
                    ui.horizontal_top(|ui| {
                        let gap = std::mem::replace(&mut ui.spacing_mut().item_spacing.x, GUTTER);
                        let width = ((ui.available_width() - GUTTER) / 2.0).floor();
                        for side in 0..2 {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.x = gap;
                                ui.set_width(width);
                                match side {
                                    0 => self.model_side(ui, e, revision, LIST_HEIGHT, thumbnails, doc_id),
                                    _ => self.groups_side(ui, e, groups, LIST_HEIGHT),
                                }
                            });
                        }
                    });
                }
                ui.add_space(8.0);
                self.summary(ui, doc);
            });
            let label = match self.purpose {
                Purpose::New => t!("drawing.picker.place"),
                Purpose::Change(_) => t!("drawing.picker.apply"),
            };
            m.foot(|ui| match confirm_buttons(ui, "view_picker", label, !self.empty(), t!("naming.cancel")) {
                Some(Confirm::Ok) => answer = Answer::Done(self.subject(doc)),
                Some(Confirm::Cancel) => answer = Answer::Cancel,
                None => {}
            });
        });
        if thumbnails.pending() {
            ctx.request_repaint();
        }
        if matches!(answer, Answer::Open) && !typing && !self.empty() && modal.entered() {
            answer = Answer::Done(self.subject(doc));
        }
        if matches!(answer, Answer::Open) && modal.cancelled() {
            answer = Answer::Cancel;
        }
        answer
    }

    /// Where in the model: its tree.
    fn model_side(
        &mut self,
        ui: &mut egui::Ui,
        e: &Editor,
        revision: u64,
        height: f32,
        thumbnails: &mut crate::system::thumbnails::Thumbnails,
        doc_id: u64,
    ) {
        let doc = e.document();
        if side_title(ui, t!("drawing.picker.model"), t!("drawing.picker.all_model"), "all_model", !self.within.is_empty()) {
            self.within.clear();
            self.changes += 1;
        }
        let rows = crate::kit::search::listed(&mut self.rows, revision, &self.search, || {
            let mut rows = Vec::new();
            walk(doc, doc.root(), &self.unfolded, &Matcher::new(&self.search), &mut Vec::new(), &mut rows);
            rows
        })
        .clone();
        let searching = !self.search.trim().is_empty();
        let (mut toggled, mut folded) = (None, None);
        // The library's size: one thumbnail each, drawn once.
        let px = ((crate::system::thumbnails::TILE * ui.pixels_per_point()).round() as u32).clamp(16, 512);
        list(ui, "view_picker_rows", height, rows.len(), |ui, k| {
            let row = &rows[k];
            let ticks = self.tick(&row.path);
            let key = chain(&row.path);
            let open = self.unfolded.contains(&key);
            let count = self.tally.as_ref().and_then(|t| t.nodes.get(&key)).copied().unwrap_or_default();
            let (response, (fold, ticked)) = tree_row(ui, LIST_ROW, ticks == Tick::Yes, false, Band::None, |ui| {
                if !self.picks.is_empty() && count.kept == 0 {
                    ui.multiply_opacity(NOTHING);
                }
                ui.add_space(row.depth as f32 * INDENT);
                let fold = if row.folder && !searching {
                    crate::kit::widgets::fold_chevron(ui, egui::Id::unique(("view_picker_fold", &key)), open)
                } else {
                    crate::kit::widgets::fold_room(ui);
                    false
                };
                let ticked = tick(ui, ticks).clicked();
                let (thumb, _) = ui.allocate_exact_size(egui::Vec2::splat(LIST_THUMB), egui::Sense::hover());
                if let Some(texture) = thumbnails.get(doc_id, e, row.component, px) {
                    let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                    let tint = egui::Color32::WHITE.gamma_multiply(ui.opacity());
                    ui.painter().image(texture, thumb, uv, tint);
                }
                let v = ui.visuals();
                let size = egui::TextStyle::Body.resolve(ui.style()).size;
                let ink = NameInk { size, ink: v.text_color(), weak: v.weak_text_color() };
                let name = occurrence_name::job(&row.own, &row.def, row.auto, ink);
                // A part counts for itself.
                name_and_count(ui, name, if row.folder { count.text() } else { String::new() });
                (fold, ticked)
            });
            crate::kit::handles::publish(|| format!("view_picker.row:{}", row.path.entity.0), response.rect);
            if fold {
                folded = Some(key);
            } else if response.clicked() || ticked {
                toggled = Some(row.path.clone());
            }
        });
        if let Some(path) = toggled {
            self.toggle(doc, &path);
        }
        if let Some(key) = folded {
            if !self.unfolded.remove(&key) {
                self.unfolded.insert(key);
            }
            self.rows = None;
        }
    }

    /// Which groups of the parts list, unfolded to their parts.
    fn groups_side(&mut self, ui: &mut egui::Ui, e: &Editor, groups: &[Group], height: f32) {
        if side_title(ui, t!("drawing.picker.groups"), t!("drawing.picker.all_groups"), "all_groups", !self.picks.is_empty()) {
            self.picks.clear();
            self.changes += 1;
        }
        let units = &e.document().settings().units;
        let m = Matcher::new(&self.search);
        let Some(tally) = self.tally.take() else { return };
        // A group's line, or one of its parts'. A search shows the groups it matches, and the
        // parts it matches under theirs.
        let mut lines: Vec<(usize, Option<&PartLine>)> = Vec::new();
        let titles: Vec<(String, Option<String>)> = groups.iter().map(|g| parts_table::title(g, units)).collect();
        for (k, g) in groups.iter().enumerate() {
            let (name, dim) = &titles[k];
            let open = self.unfolded_groups.contains(&g.kind.group());
            let parts: Vec<&PartLine> =
                tally.groups[k].1.iter().filter(|p| if m.is_active() { m.name([p.name.as_str()]) } else { open }).collect();
            if !m.is_active() || !parts.is_empty() || m.name([title_text(name, dim.as_deref()).0.as_str()]) {
                lines.push((k, None));
                lines.extend(parts.into_iter().map(|p| (k, Some(p))));
            }
        }
        let (mut toggled, mut folded) = (None, None);
        list(ui, "view_picker_groups", height, lines.len(), |ui, n| {
            let (k, part) = lines[n];
            let g = &groups[k];
            let count = part.map_or(tally.groups[k].0, |p| p.count);
            let ticks = self.group_tick(g, part.map(|p| p.component));
            let (response, (fold, ticked)) = tree_row(ui, LIST_ROW, ticks == Tick::Yes, false, Band::None, |ui| {
                if count.kept == 0 {
                    ui.multiply_opacity(NOTHING);
                }
                let mut fold = false;
                if part.is_some() {
                    ui.add_space(INDENT);
                }
                if part.is_none() && !m.is_active() {
                    let id = egui::Id::unique(("view_picker_group_fold", k));
                    fold = crate::kit::widgets::fold_chevron(ui, id, self.unfolded_groups.contains(&g.kind.group()));
                } else {
                    crate::kit::widgets::fold_room(ui);
                }
                let ticked = tick(ui, ticks).clicked();
                match part {
                    Some(p) => name_and_count(ui, p.name.as_str(), count.text()),
                    None => {
                        swatch(ui, e, g);
                        let title = group_title(ui, &titles[k].0, titles[k].1.as_deref(), false, true);
                        name_and_count(ui, title, count.text());
                    }
                }
                (fold, ticked)
            });
            crate::kit::handles::publish(
                || part.map_or_else(|| format!("view_picker.group:{k}"), |p| format!("view_picker.group:{k}.part:{}", p.component.0)),
                response.rect,
            );
            if fold {
                folded = Some(g.kind.group());
            } else if response.clicked() || ticked {
                toggled = Some((k, part.map(|p| p.component)));
            }
        });
        self.tally = Some(tally);
        if let Some((k, component)) = toggled {
            self.toggle_group(&groups[k], component);
        }
        if let Some(of) = folded {
            match self.unfolded_groups.iter().position(|g| *g == of) {
                Some(k) => drop(self.unfolded_groups.remove(k)),
                None => self.unfolded_groups.push(of),
            }
        }
    }

    /// What the choice shows, in words, whether it follows the model, and the axes of one
    /// occurrence alone.
    fn summary(&mut self, ui: &mut egui::Ui, doc: &Document) {
        let shown = self.tally.as_ref().map_or(0, |t| t.shown);
        let what = described(doc, &self.picks, &self.within);
        let said = if self.empty() {
            t!("drawing.picker.shows_none", what = what)
        } else if what.is_empty() {
            t!("drawing.picker.shows_model")
        } else {
            tp!("drawing.picker.shows", shown, what = what)
        };
        // Parts alone are a fixed list; a module or a group takes in what is added to it.
        let fixed = !self.within.is_empty() && self.within.iter().all(|p| children(doc, &chain(p)).is_empty());
        let hint = if self.empty() {
            t!("drawing.picker.hint_none")
        } else if what.is_empty() {
            t!("drawing.picker.hint_model")
        } else if fixed {
            t!("drawing.picker.hint_fixed")
        } else {
            t!("drawing.picker.hint_live")
        };
        let words = |ui: &mut egui::Ui| {
            ui.add(egui::Label::new(crate::kit::style::bold(ui, said)).truncate());
            ui.add(egui::Label::new(egui::RichText::new(hint).small().weak()).wrap());
        };
        if ui.available_width() < STACKED {
            words(ui);
            if self.alone() {
                ui.horizontal(|ui| self.axes(ui));
            }
            return;
        }
        // The axes beside the words, their room kept: the box does not jump as rows are ticked.
        ui.horizontal(|ui| {
            ui.set_min_height(crate::kit::widgets::OPTION_HEIGHT);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.alone() {
                    self.axes(ui);
                }
                ui.vertical(words);
            });
        });
    }

    /// The axes one occurrence alone is seen in.
    fn axes(&mut self, ui: &mut egui::Ui) {
        let segment = |label: String, tip: String, on| Segment::new(&label, &tip, None, on);
        let segments = [
            segment(t!("drawing.picker.own_axes"), t!("drawing.picker.own_axes_tip"), !self.in_place),
            segment(t!("drawing.picker.in_place"), t!("drawing.picker.in_place_tip"), self.in_place),
        ];
        if let Some(k) = segmented(ui, egui::Id::unique("view_picker_axes"), &segments, |k| format!("view_picker.axes:{k}")) {
            self.in_place = k == 1;
            self.changes += 1;
        }
    }
}

/// The scroll bar's room, right of the counts.
const BAR: f32 = 8.0;

/// How much of its ink a line keeps when the other filter leaves nothing of it.
const NOTHING: f32 = 0.45;

/// A list's title, `all` beside it to take everything again when it is `filtered`. True when
/// clicked.
fn side_title(ui: &mut egui::Ui, title: String, all: String, handle: &str, filtered: bool) -> bool {
    ui.horizontal(|ui| {
        ui.set_min_height(ui.spacing().interact_size.y);
        ui.label(crate::kit::style::bold(ui, title));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !filtered {
                ui.weak(all);
                return false;
            }
            let r = TextButton::new(all).small().show(ui);
            crate::kit::handles::publish(|| format!("view_picker.{handle}"), r.rect);
            r.clicked()
        })
        .inner
    })
    .inner
}

/// A list `height` high of `len` lines, `row` drawing each.
fn list(ui: &mut egui::Ui, salt: &str, height: f32, len: usize, mut row: impl FnMut(&mut egui::Ui, usize)) {
    egui::ScrollArea::vertical()
        .id_salt(salt)
        .max_height(height)
        .min_scrolled_height(height)
        .auto_shrink(false)
        .scroll_source(crate::kit::touch::scroll(ui.ctx()))
        .show_rows(ui, LIST_ROW, len, |ui, range| {
            ui.set_min_width(ui.available_width());
            range.for_each(|k| row(ui, k));
        });
}

/// The end of a line: its name, cut where its count starts, on the right.
fn name_and_count(ui: &mut egui::Ui, name: impl Into<egui::WidgetText>, count: String) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.add_space(BAR);
        ui.add(egui::Label::new(egui::RichText::new(count).weak()).selectable(false));
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.add(egui::Label::new(name).selectable(false).truncate());
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use skraft_model::cutlist;

    fn path(chain: &[Id]) -> EntityPath {
        EntityPath::from_chain(chain).unwrap()
    }

    /// Two modules of two parts and a part of its own: the document, the modules, what each
    /// holds, the part.
    fn furniture() -> (Document, [Id; 2], [Vec<Id>; 2], Id) {
        let mut h = skraft_model::History::new(Document::new());
        let root = h.document().root();
        let mut part = |x: f64| {
            let primitive = skraft_model::Primitive::Box { origin: glam::DVec3::X * x, size: glam::DVec3::new(10.0, 20.0, 30.0) };
            h.apply(skraft_model::Operation::AddPrimitive { context: root, primitive, placement: glam::DAffine3::IDENTITY, material: None })
                .unwrap()
                .created[0]
        };
        let ids: Vec<Id> = (0..5).map(|k| part(f64::from(k) * 100.0)).collect();
        let mut module = |ids: &[Id]| {
            let made = h.apply(skraft_model::Operation::Group { context: root, entities: ids.to_vec(), name: None });
            made.unwrap().created[0]
        };
        let modules = [module(&ids[0..2]), module(&ids[2..4])];
        let doc = h.document().clone();
        let held = modules.map(|m| children(&doc, &[m]));
        (doc, modules, held, ids[4])
    }

    fn groups(doc: &Document) -> Vec<Group> {
        cutlist::whole(doc, cutlist::rows(doc, |s| s.bounds().ok()), &Default::default())
    }

    #[test]
    fn a_module_ticked_is_shared_out_and_made_whole_again() {
        let (doc, [a, _], [held, _], _) = furniture();
        let mut p = ViewPicker::new(&doc, Purpose::New, Subject::Model);
        p.toggle(&doc, &path(&[a, held[0]]));
        assert_eq!(p.tick(&path(&[a])), Tick::Partly);
        p.toggle(&doc, &path(&[a]));
        assert_eq!(p.within, [path(&[a])], "it takes in what it holds");
        assert_eq!(p.tick(&path(&[a, held[1]])), Tick::Covered);
        p.toggle(&doc, &path(&[a, held[1]]));
        assert_eq!(p.within, [path(&[a, held[0]])], "all but the one unticked");
        p.toggle(&doc, &path(&[a, held[1]]));
        assert_eq!(p.within, [path(&[a])], "its last part back, it is the module");
        p.toggle(&doc, &path(&[a]));
        assert_eq!(p.subject(&doc), Subject::Model);
    }

    #[test]
    fn a_group_is_crossed_with_a_module() {
        let (doc, [a, b], [held, _], _) = furniture();
        let groups = groups(&doc);
        let g = &groups[0];
        let mut p = ViewPicker::new(&doc, Purpose::New, Subject::Model);
        p.toggle(&doc, &path(&[a]));
        p.toggle_group(g, None);
        p.count(&doc, 0, &groups);
        let tally = p.tally.clone().unwrap();
        assert_eq!((tally.shown, tally.groups[0].0), (2, Count { kept: 2, total: 5 }));
        assert_eq!(tally.nodes[&vec![b]], Count { kept: 2, total: 2 });
        assert_eq!(p.subject(&doc), Subject::Groups { groups: vec![GroupPick::whole(g.kind.group())], within: vec![path(&[a])] });
        assert_eq!(doc.listed_in(&p.subject(&doc)).len(), tally.shown, "what it counts is what the view shows");

        // Down to one part of the group, then to nothing the module holds.
        let parts = components(g);
        let of = |o: Id| doc.component_at(&[a, o]).unwrap().0;
        for c in parts.iter().filter(|c| **c != of(held[0])) {
            p.toggle_group(g, Some(*c));
        }
        assert_eq!(p.group_tick(g, None), Tick::Partly);
        p.count(&doc, 0, &groups);
        assert_eq!((p.tally.as_ref().unwrap().shown, p.empty()), (1, false));
        p.toggle(&doc, &path(&[a, held[0]]));
        p.count(&doc, 0, &groups);
        assert!(p.empty());
        for c in parts.iter().filter(|c| **c != of(held[0])) {
            p.toggle_group(g, Some(*c));
        }
        assert_eq!(p.picks, [GroupPick::whole(g.kind.group())], "all its parts are the group");
    }

    #[test]
    fn one_occurrence_alone_has_its_axes_chosen() {
        let (doc, [a, _], _, side) = furniture();
        let mut p = ViewPicker::new(&doc, Purpose::New, Subject::Model);
        p.toggle(&doc, &path(&[a]));
        assert_eq!(p.subject(&doc), Subject::Component(doc.component_at(&[a]).unwrap().0));
        p.in_place = true;
        let there = Subject::Occurrences(vec![path(&[a])]);
        assert_eq!(p.subject(&doc), there);
        assert!(ViewPicker::new(&doc, Purpose::Change(Id(1)), there).in_place);
        p.toggle(&doc, &path(&[side]));
        assert_eq!(p.subject(&doc), Subject::Occurrences(vec![path(&[a]), path(&[side])]));
    }

    #[test]
    fn opened_and_left_alone_it_keeps_its_subject() {
        let doc = Document::new();
        let gone = Subject::Component(Id(999));
        let p = ViewPicker::new(&doc, Purpose::Change(Id(1)), gone.clone());
        assert_eq!(p.subject(&doc), gone, "no row stands for it, and nothing was changed");
    }
}
