//! The parts a view shows, as the parts list counts and numbers them, on its sheet: their table
//! (docs/ui/drawing.md#parts-lists), laid out once and drawn alike on screen and in the PDF.

use std::sync::Arc;

use egui::{Color32, Pos2, Rect, Stroke, Vec2, pos2, vec2};
use skraft_model::cutlist::{self, Group, GroupKind};
use skraft_model::{PartsTable, TableColumn};

use super::*;
use crate::kit::paper::{self, Canvas, Edges, Table, Title};
use crate::workspaces::common::parts_table::{Column, chip, table_of, title, title_text};

/// What the parts list says of the document and of what its views show, kept while the document
/// and its meshes stay as they are.
#[derive(Clone, Debug, Default)]
pub struct PartsCache {
    key: (u64, u64),
    whole: Option<Arc<Vec<Group>>>,
    shown: HashMap<Id, Arc<Vec<Group>>>,
    /// By what the table is, its place apart.
    tables: Vec<(PartsTable, Arc<LaidTable>)>,
}

impl PartsCache {
    /// The parts view `view` of `d` shows, grouped, sorted and numbered as the parts list does.
    pub fn shown(&mut self, e: &Editor, d: &Drawing, view: Id) -> Arc<Vec<Group>> {
        let key = (e.history().revision(), e.scene().generation());
        if key != self.key {
            *self = PartsCache { key, ..PartsCache::default() };
        }
        if let Some(groups) = self.shown.get(&view) {
            return groups.clone();
        }
        let doc = e.document();
        let options = doc.parts_options().cloned().unwrap_or_default();
        let bounds = |shape: &Arc<skraft_model::kernel::Solid>| e.scene().bounds_of(shape).or_else(|| shape.vertex_bounds());
        let whole = self.whole.get_or_insert_with(|| Arc::new(cutlist::whole(doc, cutlist::rows(doc, bounds), &options)));
        let groups = d.resolve(view).map_or_else(Vec::new, |r| cutlist::shown(doc, r.subject, &options, whole, bounds));
        let groups = Arc::new(groups);
        self.shown.insert(view, groups.clone());
        groups
    }

    /// Table `t` of `d` laid out, its texts measured by `ctx`'s fonts.
    pub fn table(&mut self, ctx: &egui::Context, e: &Editor, d: &Drawing, t: &PartsTable) -> Arc<LaidTable> {
        let groups = self.shown(e, d, t.view);
        let key = PartsTable { at: DVec2::ZERO, ..t.clone() };
        if let Some((_, laid)) = self.tables.iter().find(|(k, _)| *k == key) {
            return laid.clone();
        }
        let laid = Arc::new(LaidTable::new(&ctx.debug_painter(), e, &groups, t));
        self.tables.push((key, laid.clone()));
        laid
    }
}

/// A column as the parts list knows it.
pub fn column_of(c: TableColumn) -> Column {
    match c {
        TableColumn::Number => Column::Number,
        TableColumn::Name => Column::Name,
        TableColumn::Quantity => Column::Quantity,
        TableColumn::Material => Column::Material,
        TableColumn::Length => Column::Length,
        TableColumn::Width => Column::Width,
        TableColumn::Thickness => Column::Thickness,
    }
}

/// A sheet's parts list laid out in the kit's tables' points, its top left at their origin.
#[derive(Debug)]
pub struct LaidTable {
    tables: Vec<Table>,
    widths: Vec<f32>,
    size: Vec2,
    /// Paper millimetres per point.
    pub scale: f64,
}

impl LaidTable {
    fn new(c: &dyn Canvas, e: &Editor, groups: &[Group], t: &PartsTable) -> LaidTable {
        let units = &e.document().settings().units;
        let columns: Vec<Column> = t.columns().map(column_of).collect();
        let kept = |g: &&Group| match (&g.kind, t.material) {
            (_, None) => true,
            (GroupKind::Material { material, .. }, Some(m)) => *material == m,
            _ => false,
        };
        let groups: Vec<&Group> = groups.iter().filter(kept).collect();
        let mut tables = Vec::new();
        if t.by_material {
            tables.extend(groups.iter().map(|g| {
                let (name, dim) = title(g, units);
                let (text, from) = title_text(&name, dim.as_deref());
                let title = Title { text, strong_from: dim.is_some().then_some(from), chip: chip(e, g), ..Title::default() };
                Table { title: Some(title), ..table_of(g.rows.iter().map(|r| (*g, r)), &columns, units) }
            }));
        }
        // Showing nothing, its headers alone.
        if tables.is_empty() {
            tables.push(table_of(groups.iter().flat_map(|g| g.rows.iter().map(|r| (*g, r))), &columns, units));
        }
        // One width a column, the blocks under one another; the name's takes what a title needs.
        let mut widths = vec![0.0f32; columns.len()];
        for table in &tables {
            for (w, n) in widths.iter_mut().zip(table.natural(c)) {
                *w = w.max(n);
            }
        }
        let titles = tables.iter().filter_map(|t| t.title.as_ref()).map(|t| t.width(c)).fold(0.0, f32::max);
        let total: f32 = widths.iter().sum();
        if let Some(w) = widths.get_mut(tables[0].fill) {
            *w += (titles - total).max(0.0);
        }
        let height: f32 = tables.iter().map(|t| t.height(t.rows.len())).sum();
        let size = vec2(widths.iter().sum(), height + paper::GAP * (tables.len() - 1) as f32);
        LaidTable { tables, widths, size, scale: t.text_mm() / paper::TABLE_FONT as f64 }
    }

    /// Its box on the sheet, its top left corner at `at`.
    pub fn bounds(&self, at: DVec2) -> (DVec2, DVec2) {
        let (w, h) = (self.size.x as f64 * self.scale, self.size.y as f64 * self.scale);
        (DVec2::new(at.x, at.y - h), DVec2::new(at.x + w, at.y))
    }

    /// Draws it on `c`, whose origin is its top left corner.
    pub fn draw(&self, c: &mut dyn Canvas) {
        c.rect(Rect::from_min_size(Pos2::ZERO, self.size), Color32::WHITE, Stroke::NONE);
        let mut y = 0.0;
        for t in &self.tables {
            y = t.draw(c, pos2(0.0, y), &self.widths, 0..t.rows.len(), false, Edges::Framed) + paper::GAP;
        }
    }
}

/// A sheet on screen as a [`Canvas`]: its points, `scale` millimetres of paper each, y down from
/// `at` on the sheet.
pub(super) struct SheetCanvas<'a> {
    pub(super) painter: &'a egui::Painter,
    pub(super) pv: Paperview,
    pub(super) at: DVec2,
    pub(super) scale: f64,
}

/// The size under which a text on screen is too small to be drawn (points).
const LEAST_FONT: f32 = 1.5;

impl SheetCanvas<'_> {
    fn point(&self, p: Pos2) -> Pos2 {
        self.pv.to_screen(self.at + DVec2::new(p.x as f64, -p.y as f64) * self.scale)
    }

    /// Screen points per point.
    fn zoom(&self) -> f32 {
        (self.scale * self.pv.zoom) as f32
    }

    fn stroke(&self, s: Stroke) -> Stroke {
        if s.width > 0.0 { Stroke::new((s.width * self.zoom()).max(0.5), s.color) } else { s }
    }
}

impl Canvas for SheetCanvas<'_> {
    fn layout(&self, text: String, font: egui::FontId, color: Color32) -> Arc<egui::Galley> {
        self.painter.layout_no_wrap(text, font, color)
    }

    fn rect(&mut self, r: Rect, fill: Color32, stroke: Stroke) {
        let corners = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()].map(|p| self.point(p));
        self.painter.add(egui::Shape::convex_polygon(corners.to_vec(), fill, self.stroke(stroke)));
    }

    fn circle(&mut self, center: Pos2, radius: f32, fill: Color32, stroke: Stroke) {
        self.painter.circle(self.point(center), radius * self.zoom(), fill, self.stroke(stroke));
    }

    fn line(&mut self, points: &[Pos2], stroke: Stroke) {
        self.painter.add(egui::Shape::line(points.iter().map(|p| self.point(*p)).collect(), self.stroke(stroke)));
    }

    fn dashed(&mut self, points: &[Pos2], stroke: Stroke, dash: f32, gap: f32) {
        let points: Vec<Pos2> = points.iter().map(|p| self.point(*p)).collect();
        self.painter.extend(egui::Shape::dashed_line(&points, self.stroke(stroke), dash * self.zoom(), gap * self.zoom()));
    }

    fn area(&mut self, points: Vec<Pos2>, rings: &[std::ops::Range<usize>], triangles: &[[u32; 3]], fill: Color32, stroke: Stroke) {
        let points = points.into_iter().map(|p| self.point(p)).collect();
        let stroke = self.stroke(stroke);
        let mut painter = self.painter.clone();
        Canvas::area(&mut painter, points, rings, triangles, fill, stroke);
    }

    /// Laid out again at its size on screen, sharp at any zoom.
    fn galley(&mut self, at: Pos2, galley: Arc<egui::Galley>, color: Color32, angle: f32) {
        let mut job = (*galley.job).clone();
        for s in &mut job.sections {
            s.format.font_id.size *= self.zoom();
        }
        if job.sections.iter().all(|s| s.format.font_id.size < LEAST_FONT) {
            return;
        }
        let galley = self.painter.layout_job(job);
        self.painter.add(egui::epaint::TextShape::new(self.point(at), galley, color).with_angle(angle + self.pv.angle()));
    }
}

impl SheetState {
    /// The parts view `view` shows, as the parts list groups them.
    pub fn shown_parts(&mut self, e: &Editor, view: Id) -> Arc<Vec<Group>> {
        self.views.parts.shown(e, e.document().drawing(), view)
    }
}

/// The view a parts list or marks would be of: the one picked, else the only one of the level
/// open.
pub fn view_for_parts(e: &Editor, st: &SheetState) -> Option<Id> {
    if let Some((id, _)) = selected_view(e, st) {
        return Some(id);
    }
    let d = e.document().drawing();
    let list = d.elements_in(st.container(d)?)?;
    let mut views = list.iter().filter(|el| !el.hidden && matches!(el.kind, ElementKind::View(_)));
    views.next().filter(|_| views.next().is_none()).map(|el| el.id)
}

/// « Nomenclature »: the parts list of a view, to place.
pub fn add_parts_table(e: &Editor, st: &mut SheetState) -> Result<(), String> {
    let view = view_for_parts(e, st).ok_or_else(|| t!("drawing.no_view_selected"))?;
    st.set_tool(SheetTool::PartsTable { view });
    Ok(())
}

/// The operation adding `element`, which shows the parts' numbers, to `to`: a document that says
/// nothing of them takes the user's (`defaults`), the same then for whoever opens it.
pub fn add_numbered(e: &Editor, to: Container, element: ElementKind, defaults: &skraft_model::cutlist::PartsOptions) -> Operation {
    let add = Operation::AddElement { to, element };
    match e.document().parts_options() {
        Some(_) => add,
        None => Operation::Batch(vec![add, Operation::SetPartsOptions(defaults.clone())]),
    }
}
