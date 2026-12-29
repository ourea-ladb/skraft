//! A view adjusted where it is on the sheet (docs/ui/drawing.md#adjusting-a-view, decision 0098):
//! active, the 3D view's gestures over its frame turn it, zoom it and slide what it shows, the
//! sheet around it following; each gesture is one undoable change.

use skraft_model::{Crop, Document, Frame, Perspective};
use skraft_tools::camera::{Camera, ORBIT_SPEED, Projection as CameraProjection};
use skraft_tools::navigation::Button;

use glam::DQuat;

use super::*;
use crate::kit::icons;
use crate::kit::navigate::{GESTURE_GAP, factor_of, moves};
use crate::prefs::Navigation;
use crate::workspaces::drawing::dialogs::view_picker::first_path;

/// What stays of the subject in a free frame, at least: this much of its size, or of the frame's.
const KEPT: f64 = 0.25;
/// The least side of a perspective view's frame fitted to its subject (paper millimetres).
const MIN_FITTED: f64 = 5.0;
/// The film a focal length is read on (millimetres high), the focal a perspective starts at,
/// and the range offered.
const FILM_HEIGHT: f64 = 24.0;
const DEFAULT_FOCAL: f64 = 50.0;
const FOCAL: (f64, f64) = (14.0, 200.0);
/// How far below its view the bar stands (points).
const BAR_GAP: f32 = 14.0;
/// The directions, in the 3D view's order, with its icons.
const DIRECTIONS: [(Direction, &str, egui::ImageSource<'static>); 7] = [
    (Direction::Top, "top", icons::VIEW_TOP),
    (Direction::Bottom, "bottom", icons::VIEW_BOTTOM),
    (Direction::Front, "front", icons::VIEW_FRONT),
    (Direction::Right, "right", icons::VIEW_RIGHT),
    (Direction::Back, "back", icons::VIEW_BACK),
    (Direction::Left, "left", icons::VIEW_LEFT),
    (Direction::Iso, "iso", icons::VIEW_ISO),
];

/// The view active on the sheet (never saved).
#[derive(Clone, Debug)]
pub struct ViewFramer {
    /// The base view changed, and it as the document has it.
    id: Id,
    view: View,
    look: Look,
    /// Its subject's parts, by definition, and the corners of their boxes, in its axes.
    parts: Vec<(Id, Vec<Placed>)>,
    corners: Vec<DVec3>,
    centre: DVec3,
    radius: f64,
    /// Its scale, and what the wheel brought it to before rounding ([`round_scale`]): small steps
    /// add up. Whether views are projected from it (then it stays parallel).
    scale: f64,
    unrounded: f64,
    projected: bool,
    /// Its frame, paper millimetres from the point of the sheet its subject hangs on, and where the
    /// frame's middle is on the sheet: no gesture moves it.
    crop: Crop,
    mid: DVec2,
    /// Its frame follows its subject, whole; else it is a window its subject moves in.
    auto: bool,
    /// The frame and state it had before going to perspective, for coming back.
    parallel: Option<(Crop, bool)>,
    /// The point of the subject the drag turns about.
    pivot: Option<DVec3>,
    /// When two fingers last turned it.
    last_fingers: Option<f64>,
    /// A gesture not in the document yet: when it last moved.
    pending: Option<f64>,
    /// The history's revision `view` was read at: changed otherwise, it is read again.
    revision: u64,
    /// Its frame on screen last frame.
    pub(super) window: egui::Rect,
}

/// The base view of `id`: itself, or the one it is projected from.
pub fn base_of(e: &Editor, mut id: Id) -> Option<Id> {
    let d = e.document().drawing();
    for _ in 0..64 {
        match &d.element(id)?.kind {
            ElementKind::View(View { kind: ViewKind::Base { .. }, .. }) => return Some(id),
            ElementKind::View(View { kind: ViewKind::Projected { base, .. }, .. }) => id = *base,
            _ => return None,
        }
    }
    None
}

/// Makes view `id` the active one (a projected view: its base), picked with the select tool.
pub fn open(e: &Editor, st: &mut SheetState, id: Id) -> Result<(), String> {
    let base = base_of(e, id).ok_or_else(|| t!("drawing.no_view_selected"))?;
    if st.framer.as_ref().is_some_and(|f| f.id == base) {
        return Ok(());
    }
    let f = ViewFramer::load(e, base)?;
    st.set_tool(SheetTool::Select);
    st.selected = vec![base];
    st.framer = Some(f);
    Ok(())
}

/// Does the frame of view `id`, a base one, follow its subject?
pub fn is_automatic(e: &Editor, id: Id) -> bool {
    ViewFramer::load(e, id).is_ok_and(|f| f.auto)
}

/// View `id`, `was` so far, becoming `next`, which shows other parts or the same ones further
/// apart: an automatic frame in perspective follows them as a parallel one does by itself, its
/// middle and the size of the drawing kept, the eye further from a larger subject so that no part
/// passes behind it. Any other frame is left as `next` has it.
pub fn following(e: &Editor, id: Id, was: &View, next: View) -> View {
    match (ViewFramer::of(e, id, was), ViewFramer::of(e, id, &next)) {
        (Ok(was), Ok(next)) if was.auto && was.look.frame().1.is_some() => next.follow(&was).shown(),
        _ => next,
    }
}

/// The active view left, its last gesture kept.
pub(super) fn close(e: &mut Editor, st: &mut SheetState) {
    if let Some(mut f) = st.framer.take() {
        f.commit(e);
    }
}

/// `frame` turned by a drag of `delta` points, as the 3D view's orbit: about Z, then about its
/// right, stopping short of going over the top. Also the rotation made.
pub fn orbit(frame: Frame, delta: DVec2) -> (Frame, DQuat) {
    let yaw = DQuat::from_rotation_z(-delta.x * ORBIT_SPEED);
    let (right, up, forward) = (yaw * frame.right, yaw * frame.up, yaw * frame.forward);
    let pitch = DQuat::from_axis_angle(right.normalize(), -delta.y * ORBIT_SPEED);
    let tilted = pitch * up;
    if tilted.z < 0.0 && tilted.z < up.z {
        return (Frame { right, up, forward }, yaw);
    }
    (Frame { right, up: tilted, forward: pitch * forward }, pitch * yaw)
}

/// A look along `forward`, `up`, from a camera in axes `to_subject` takes to the subject's.
fn look_in(to_subject: DAffine3, forward: DVec3, up: DVec3, perspective: Option<(DVec3, f64)>, size: DVec2) -> Look {
    Look::Camera {
        forward: to_subject.transform_vector3(forward).normalize(),
        up: to_subject.transform_vector3(up).normalize(),
        perspective: perspective.map(|(eye, fov_y)| Perspective { eye: to_subject.transform_point3(eye), fov_y, size }),
    }
}

/// The 3D camera as a look at `subject`: a component's view is in its own axes, so the camera is
/// taken there through its first occurrence.
pub fn camera_look(doc: &Document, subject: &Subject, camera: &Camera, size: DVec2) -> Look {
    let to_subject = match subject {
        Subject::Component(c) => first_path(doc, doc.root(), *c, &mut Vec::new())
            .and_then(|p| {
                let chain: Vec<Id> = p.chain().collect();
                doc.transform_of(&chain).ok()
            })
            .map_or(DAffine3::IDENTITY, |t| t.inverse()),
        _ => DAffine3::IDENTITY,
    };
    let perspective = match camera.projection {
        CameraProjection::Perspective { fov_y } => Some((camera.eye, fov_y)),
        _ => None,
    };
    look_in(to_subject, camera.forward(), camera.up(), perspective, size)
}

/// The eye seeing every one of `corners` within a frame of `aspect`, opening `fov_y`, along
/// `frame`, centred across on their box.
fn eye_fitting(corners: &[DVec3], frame: &Frame, fov_y: f64, aspect: f64) -> DVec3 {
    let seen: Vec<DVec3> = corners.iter().map(|c| frame.project(*c)).collect();
    let (lo, hi) = seen.iter().fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(a, z), q| (a.min(*q), z.max(*q)));
    let middle = (lo + hi) / 2.0;
    let t = (fov_y / 2.0).tan();
    let depth =
        seen.iter().map(|q| q.z - ((q.x - middle.x).abs() / (t * aspect)).max((q.y - middle.y).abs() / t)).fold(f64::INFINITY, f64::min);
    frame.right * middle.x + frame.up * middle.y + frame.forward * depth
}

/// The opening of a focal length (millimetres, on a 24 mm high frame), and back.
fn fov_of(focal: f64) -> f64 {
    2.0 * (FILM_HEIGHT / 2.0 / focal).atan()
}

fn focal_of(fov_y: f64) -> f64 {
    FILM_HEIGHT / 2.0 / (fov_y / 2.0).tan()
}

/// The distance along `dir` from `o` to triangle `a`, `b`, `c`, if it is hit.
fn hit_triangle(o: DVec3, dir: DVec3, a: DVec3, b: DVec3, c: DVec3) -> Option<f64> {
    let (e1, e2) = (b - a, c - a);
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-14 {
        return None;
    }
    let s = o - a;
    let u = s.dot(p) / det;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = dir.dot(q) / det;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    Some(e2.dot(q) / det).filter(|t| *t > 0.0)
}

/// Does the ray from `o` along `dir` meet box `lo`–`hi`?
fn hits_box(o: DVec3, dir: DVec3, lo: DVec3, hi: DVec3) -> bool {
    let (mut near, mut far) = (0.0f64, f64::MAX);
    for k in 0..3 {
        if dir[k].abs() < 1e-14 {
            if o[k] < lo[k] || o[k] > hi[k] {
                return false;
            }
            continue;
        }
        let (a, b) = ((lo[k] - o[k]) / dir[k], (hi[k] - o[k]) / dir[k]);
        near = near.max(a.min(b));
        far = far.min(a.max(b));
    }
    near <= far
}

/// The active view's place on screen: its level's axes, where its subject hangs there.
#[derive(Clone, Copy)]
pub(super) struct On {
    lv: Paperview,
    at: DVec2,
}

impl On {
    /// A point on screen, in paper millimetres from the point the subject hangs on.
    fn to_paper(self, p: egui::Pos2) -> DVec2 {
        self.lv.to_sheet(p) - self.at
    }

    /// A move of `d` points on screen, on the paper.
    fn moved(self, d: DVec2) -> DVec2 {
        let o = egui::Pos2::ZERO;
        self.lv.to_sheet(o + egui::vec2(d.x as f32, d.y as f32)) - self.lv.to_sheet(o)
    }
}

impl ViewFramer {
    /// View `id`, a base one, as the document has it.
    fn load(e: &Editor, id: Id) -> Result<ViewFramer, String> {
        let none = || t!("drawing.no_view_selected");
        let Some(ElementKind::View(view)) = e.document().drawing().element(id).map(|el| &el.kind) else { return Err(none()) };
        ViewFramer::of(e, id, view)
    }

    /// View `id`, a base one, were it `view`.
    fn of(e: &Editor, id: Id, view: &View) -> Result<ViewFramer, String> {
        let none = || t!("drawing.no_view_selected");
        let ViewKind::Base { subject, look, scale, at } = &view.kind else { return Err(none()) };
        let mut by_part: HashMap<Id, Vec<Placed>> = HashMap::new();
        let mut corners = Vec::new();
        for p in e.document().subject_parts(skraft_model::Shown { subject, explode: view.explode }) {
            if let Some((lo, hi)) = e.scene().bounds_of(&p.shape) {
                corners.extend(skraft_model::kernel::box_corners(lo, hi).map(|c| p.transform.transform_point3(c)));
            }
            by_part.entry(p.part).or_default().push((p.transform, p.shown()));
        }
        let Some((lo, hi)) =
            corners.iter().fold(None, |b: Option<(DVec3, DVec3)>, c| Some(b.map_or((*c, *c), |(a, z)| (a.min(*c), z.max(*c)))))
        else {
            return Err(t!("drawing.framer.empty"));
        };
        let mut f = ViewFramer {
            id,
            view: view.clone(),
            look: look.clone(),
            parts: by_part.into_iter().collect(),
            corners,
            centre: (lo + hi) / 2.0,
            radius: ((hi - lo).length() / 2.0).max(1e-3),
            scale: *scale,
            unrounded: *scale,
            projected: e.document().drawing().has_projected_views(id),
            crop: Crop { lo: -DVec2::ONE, hi: DVec2::ONE },
            mid: *at,
            auto: false,
            parallel: None,
            pivot: None,
            last_fingers: None,
            pending: None,
            revision: e.history().revision(),
            window: egui::Rect::NOTHING,
        };
        f.crop = view.crop.unwrap_or_else(|| f.full());
        f.mid = *at + f.crop.middle();
        // A perspective view's frame says by itself whether it is its subject's box.
        f.auto = match look.frame().1 {
            None => view.crop.is_none(),
            Some(_) => f.fitted().is_some_and(|c| (c.lo - f.crop.lo).length() + (c.hi - f.crop.hi).length() < 1e-3),
        };
        Ok(f)
    }

    /// Where its subject hangs on the sheet.
    fn at(&self) -> DVec2 {
        self.mid - self.crop.middle()
    }

    /// The box of the subject's corners across `frame`.
    fn extent(&self, frame: &Frame) -> (DVec2, DVec2) {
        self.corners.iter().fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), c| {
            let q = frame.project(*c).truncate();
            (lo.min(q), hi.max(q))
        })
    }

    fn box_mid(&self, frame: &Frame) -> DVec2 {
        let (lo, hi) = self.extent(frame);
        (lo + hi) / 2.0
    }

    /// The frame of a view without a crop: its whole subject (a perspective's: its opening).
    fn full(&self) -> Crop {
        let (frame, lens) = self.look.frame();
        let half = match lens {
            Some(p) => p.size / 2.0,
            None => {
                let (lo, hi) = self.extent(&frame);
                ((hi - lo) * self.scale / 2.0).max(DVec2::splat(0.5))
            }
        };
        Crop { lo: -half, hi: half }
    }

    /// The frame around its subject; none with the eye among it.
    fn fitted(&self) -> Option<Crop> {
        if self.look.frame().1.is_none() {
            return Some(self.full());
        }
        self.subject_on_paper().map(|(lo, hi)| Crop { lo, hi: hi.max(lo + DVec2::splat(MIN_FITTED)) })
    }

    /// In perspective, its automatic frame and its eye taken from `was`, the view before its parts
    /// changed ([`following`]).
    fn follow(mut self, was: &ViewFramer) -> ViewFramer {
        if let Some(p) = was.look.frame().1 {
            let k = self.radius / was.radius;
            self.set_lens(Perspective { eye: self.centre + (p.eye - was.centre) * k, size: p.size * k, ..p });
            (self.auto, self.mid) = (true, was.mid);
            self.refit();
        }
        self
    }

    /// An automatic frame around its subject again, a free one brought back over it.
    fn refit(&mut self) {
        if !self.auto {
            self.keep_in_frame();
        } else if let Some(c) = self.fitted() {
            self.crop = c;
        }
    }

    /// The ray under point `p` of the screen, in the subject's axes.
    fn ray(&self, on: &On, p: egui::Pos2) -> (DVec3, DVec3) {
        let (frame, lens) = self.look.frame();
        let q = on.to_paper(p);
        match lens {
            Some(l) => {
                let tangent = l.tangent(q);
                (l.eye, (frame.right * tangent.x + frame.up * tangent.y + frame.forward).normalize())
            }
            None => {
                let m = self.box_mid(&frame) + q / self.scale;
                let depth = self.centre.dot(frame.forward) - 2.0 * self.radius - 1.0;
                (frame.right * m.x + frame.up * m.y + frame.forward * depth, frame.forward)
            }
        }
    }

    /// The point of the subject under `p`; off it, on the plane through its centre.
    fn point_at(&self, e: &Editor, on: &On, p: egui::Pos2) -> DVec3 {
        let (o, dir) = self.ray(on, p);
        let mut best: Option<f64> = None;
        for (id, places) in &self.parts {
            let Some(dm) = e.scene().definition_mesh(*id) else { continue };
            for pm in &dm.parts {
                let m = &pm.mesh;
                for (place, _) in places {
                    if let Some((lo, hi)) = pm.bounds {
                        let (a, z) = skraft_model::kernel::placed_bounds(place, lo, hi);
                        if !hits_box(o, dir, a, z) {
                            continue;
                        }
                    }
                    let t = *place * DAffine3::from_translation(m.origin);
                    let at = |i: u32| t.transform_point3(DVec3::from(m.positions[i as usize].map(f64::from)));
                    for tri in m.indices.chunks_exact(3) {
                        if let Some(d) = hit_triangle(o, dir, at(tri[0]), at(tri[1]), at(tri[2]))
                            && best.is_none_or(|b| d < b)
                        {
                            best = Some(d);
                        }
                    }
                }
            }
        }
        let forward = self.look.frame().0.forward;
        let d = best.unwrap_or_else(|| {
            let d = (self.centre - o).dot(forward) / dir.dot(forward);
            if d > 0.0 { d } else { self.radius }
        });
        o + dir * d
    }

    fn set_lens(&mut self, lens: Perspective) {
        if let Look::Camera { perspective, .. } = &mut self.look {
            *perspective = Some(lens);
        }
    }

    /// Where the subject lies on the paper, from the point it hangs on; none with the eye among it.
    fn subject_on_paper(&self) -> Option<(DVec2, DVec2)> {
        let (frame, lens) = self.look.frame();
        let Some(p) = lens else {
            let (lo, hi) = self.extent(&frame);
            let half = (hi - lo) * self.scale / 2.0;
            return Some((-half, half));
        };
        let to_paper = p.to_paper();
        let (mut lo, mut hi) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
        for c in &self.corners {
            let q = frame.project(*c - p.eye);
            if q.z <= 1e-6 {
                return None;
            }
            let on_paper = q.truncate() / q.z * to_paper;
            (lo, hi) = (lo.min(on_paper), hi.max(on_paper));
        }
        Some((lo, hi))
    }

    /// The frame brought back, if need be, so that a part of the subject stays in it.
    fn keep_in_frame(&mut self) {
        let Some((lo, hi)) = self.subject_on_paper() else { return };
        let kept = ((hi - lo) * KEPT).min(self.crop.size() * KEPT);
        let mut d = DVec2::ZERO;
        for k in 0..2 {
            if self.crop.lo[k] > hi[k] - kept[k] {
                d[k] = hi[k] - kept[k] - self.crop.lo[k];
            } else if self.crop.hi[k] < lo[k] + kept[k] {
                d[k] = lo[k] + kept[k] - self.crop.hi[k];
            }
        }
        self.crop = Crop { lo: self.crop.lo + d, hi: self.crop.hi + d };
    }

    /// What it shows slid by a drag of `delta` points, the point of view unchanged: its frame is
    /// then a window.
    fn slide(&mut self, delta: DVec2, on: &On) {
        self.auto = false;
        let d = on.moved(delta);
        self.crop = Crop { lo: self.crop.lo - d, hi: self.crop.hi - d };
        self.keep_in_frame();
    }

    /// The eye moved across by a drag of `delta` points; in parallel it is the same as sliding.
    fn move_eye(&mut self, delta: DVec2, on: &On) {
        let (frame, lens) = self.look.frame();
        let Some(p) = lens else { return self.slide(delta, on) };
        let from_eye = (self.centre - p.eye).dot(frame.forward).abs().max(1e-3);
        let d = on.moved(delta) * from_eye / p.to_paper();
        self.set_lens(Perspective { eye: p.eye - frame.right * d.x - frame.up * d.y, ..p });
        self.refit();
    }

    /// Turned by a drag of `delta` points: in a window about the point pressed, which stays where it
    /// is; else about the subject's middle, the view staying in place on the sheet.
    fn turn(&mut self, delta: DVec2) {
        let (frame, lens) = self.look.frame();
        let (turned, q) = orbit(frame, delta);
        let pivot = self.pivot.filter(|_| !self.auto).unwrap_or(self.centre);
        if let Some(p) = lens {
            let lens = Perspective { eye: pivot + q * (p.eye - pivot), ..p };
            self.look = Look::Camera { forward: turned.forward, up: turned.up, perspective: Some(lens) };
        } else {
            let before = (frame.project(pivot).truncate() - self.box_mid(&frame)) * self.scale;
            self.look = Look::Camera { forward: turned.forward, up: turned.up, perspective: None };
            let after = (turned.project(pivot).truncate() - self.box_mid(&turned)) * self.scale;
            self.crop = Crop { lo: self.crop.lo + after - before, hi: self.crop.hi + after - before };
        }
        self.refit();
    }

    /// `k` times larger. An automatic frame grows about its middle, a perspective's picture with it;
    /// in a window what is at `p` stays there: at another scale, or the eye nearer in perspective.
    fn zoom_at(&mut self, e: &Editor, on: &On, p: egui::Pos2, k: f64) {
        if let Some(l) = self.look.frame().1 {
            if self.auto {
                self.set_lens(Perspective { size: l.size * k, ..l });
            } else {
                let target = self.point_at(e, on, p);
                self.set_lens(Perspective { eye: target + (l.eye - target) / k, ..l });
            }
            return self.refit();
        }
        self.unrounded = (self.unrounded * k).clamp(SCALE_RANGE.0, SCALE_RANGE.1);
        let s = round_scale(self.unrounded);
        let moved = on.to_paper(p) * (s / self.scale - 1.0);
        self.crop = Crop { lo: self.crop.lo + moved, hi: self.crop.hi + moved };
        self.scale = s;
        self.refit();
    }

    /// The whole subject in the window again, which keeps its size: in parallel at the largest
    /// scale that holds it.
    fn show_all(&mut self) {
        let (frame, lens) = self.look.frame();
        let size = self.crop.size();
        if let Some(p) = lens {
            let eye = eye_fitting(&self.corners, &frame, p.fov_y, size.x / size.y);
            self.set_lens(Perspective { eye, size, ..p });
            self.crop = self.full();
            return;
        }
        let (lo, hi) = self.extent(&frame);
        let whole = (hi - lo).max(DVec2::splat(1e-9));
        self.scale = round_scale_down((size.x / whole.x).min(size.y / whole.y));
        self.unrounded = self.scale;
        self.crop = Crop { lo: -size / 2.0, hi: size / 2.0 };
    }

    /// Its frame around its subject again, following it, the scale (or the eye) kept.
    fn fit_frame(&mut self) {
        self.auto = true;
        self.refit();
    }

    /// To perspective, the subject as large as the frame the view has now.
    fn switch_to_perspective(&mut self) {
        let (frame, lens) = self.look.frame();
        if lens.is_some() {
            return;
        }
        self.parallel = Some((self.crop, self.auto));
        let size = self.crop.size().max(DVec2::splat(10.0));
        let fov_y = fov_of(DEFAULT_FOCAL);
        let eye = eye_fitting(&self.corners, &frame, fov_y, size.x / size.y);
        self.look = Look::Camera { forward: frame.forward, up: frame.up, perspective: Some(Perspective { eye, fov_y, size }) };
        self.crop = self.full();
        self.refit();
    }

    /// Back to parallel, with the frame it had before perspective; else the same one, centred.
    fn switch_to_parallel(&mut self) {
        let (frame, lens) = self.look.frame();
        if lens.is_none() {
            return;
        }
        let size = self.crop.size();
        self.look = Look::Camera { forward: frame.forward, up: frame.up, perspective: None };
        let before = self.parallel.take().unwrap_or((Crop { lo: -size / 2.0, hi: size / 2.0 }, self.auto));
        self.crop = before.0;
        self.auto |= before.1;
        self.refit();
    }

    /// Looking along a standard direction, in the projection it is in, the subject in the middle of
    /// the frame.
    fn look_along(&mut self, d: Direction) {
        let size = self.crop.size();
        match self.look.frame().1 {
            None => {
                self.look = Look::Standard(d);
                self.crop = Crop { lo: -size / 2.0, hi: size / 2.0 };
            }
            Some(p) => {
                let frame = Frame::of(d);
                let eye = eye_fitting(&self.corners, &frame, p.fov_y, size.x / size.y);
                self.look = Look::Camera { forward: frame.forward, up: frame.up, perspective: Some(Perspective { eye, size, ..p }) };
                self.crop = self.full();
            }
        }
        self.refit();
    }

    /// Another focal length, the eye moved so that the subject keeps its size in the frame.
    fn set_focal(&mut self, focal: f64) {
        if let Some(p) = self.look.frame().1 {
            let fov_y = fov_of(focal);
            let k = (p.fov_y / 2.0).tan() / (fov_y / 2.0).tan();
            self.set_lens(Perspective { eye: self.centre + (p.eye - self.centre) * k, fov_y, ..p });
            self.refit();
        }
    }

    /// The view as it is now.
    fn shown(&self) -> View {
        let full = self.full();
        let whole = match self.look.frame().1 {
            Some(_) => (self.crop.lo - full.lo).length() + (self.crop.hi - full.hi).length() < 1e-6,
            None => self.auto,
        };
        let crop = (!whole).then_some(self.crop);
        let ViewKind::Base { subject, .. } = &self.view.kind else { return self.view.clone() };
        let at = self.mid - crop.map_or(DVec2::ZERO, |c| c.middle());
        let kind = ViewKind::Base { subject: subject.clone(), look: self.look.clone(), scale: self.scale, at };
        View { kind, crop, ..self.view.clone() }
    }

    /// It during a gesture the document does not have yet.
    pub(super) fn under_way(&self) -> Option<(Id, ElementKind)> {
        self.pending.map(|_| (self.id, ElementKind::View(self.shown())))
    }

    /// View `id` during a gesture over it.
    pub fn view_under_way(&self, id: Id) -> Option<View> {
        (self.id == id && self.pending.is_some()).then(|| self.shown())
    }

    /// The gesture made over, in the document: one undoable change.
    fn commit(&mut self, e: &mut Editor) {
        if self.pending.take().is_none() {
            return;
        }
        let view = self.shown();
        // Changed meanwhile (undone): that stands.
        if self.revision == e.history().revision() && view != self.view {
            // A step of its own: alone, it would merge into the last change of the same view.
            let _ = e.apply(Operation::Batch(vec![Operation::SetElement { element: self.id, kind: ElementKind::View(view.clone()) }]));
            self.view = view;
            self.revision = e.history().revision();
        }
    }

    /// As a grip of its frame, for the measurements box to show and take its scale.
    pub(super) fn grip(&self) -> Grip {
        let (lo, hi) = (self.mid - self.crop.size() / 2.0, self.mid + self.crop.size() / 2.0);
        let kind = ElementKind::View(self.shown());
        Grip { element: self.id, handle: Handle::Scale(1, 1), start: hi, from: hi, kind, lo, hi, line: None, mark: None }
    }
}

/// What the active view takes of a frame's gestures.
#[derive(Clone, Copy)]
pub(super) struct Hand<'a> {
    pub(super) nav: &'a Navigation,
    /// Two fingers on the stage, their moves when they are over the view.
    pub(super) fingers: bool,
    pub(super) pinch: Option<crate::kit::touch::Pinch>,
}

/// The active view steered by the pointer over its frame, as the 3D view by the navigation
/// preferences ([`crate::kit::navigate::moves`]), the right button sliding it when the style has
/// nothing for it, Shift with the left one moving the eye; then its bar, in `room`. Left once it is
/// no longer what is picked, or by Enter.
pub(super) fn steer(
    ui: &mut egui::Ui,
    e: &mut Editor,
    st: &mut SheetState,
    lv: Paperview,
    stage: egui::Rect,
    room: egui::Rect,
    hand: Hand<'_>,
) {
    let Some(mut f) = st.framer.take() else { return };
    let (now, enter, press) = ui.input(|i| (i.time, i.key_pressed(egui::Key::Enter), i.pointer.any_pressed()));
    let enter = enter && st.typed.is_none() && ui.ctx().memory(|m| m.focused().is_none());
    if st.selected != [f.id] || st.tool != SheetTool::Select || st.grip.is_some() || enter {
        f.commit(e);
        // A handle of its frame: it stays active, its frame set by hand.
        if st.grip.is_none() || enter {
            return;
        }
    }
    if press {
        // Another gesture starts, perhaps not its own.
        f.commit(e);
    }
    if f.revision != e.history().revision() {
        // Undone, or changed from its info.
        let Ok(new) = ViewFramer::load(e, f.id) else { return };
        f = ViewFramer { parallel: f.parallel, pivot: f.pivot, ..new };
    }
    let half = f.crop.size() / 2.0;
    f.window = lv.rect(f.mid - half, f.mid + half);
    let before = f.shown();
    // Its edges stay the sheet's: its handles, and a drag of them moves it.
    let inset = GRIP_PT.min(f.window.width().min(f.window.height()) / 4.0);
    let area = f.window.shrink(inset).intersect(stage);
    let sense = if hand.fingers { egui::Sense::hover() } else { egui::Sense::click_and_drag() };
    let response = ui.interact(area, egui::Id::unique("view_framer"), sense);
    crate::kit::handles::publish(|| "view_framer".into(), area);
    if st.grip.is_none() && area.is_positive() {
        let on = On { lv, at: f.at() };
        gestures(ui, &response, e, &mut f, on, hand, now);
    }
    // Clear of its marks.
    let marks = |id: &Id| e.document().drawing().element(*id).is_some_and(|el| matches!(el.kind, ElementKind::Marks(_)));
    let tied: Vec<Id> = st.tied(e.document()).into_iter().filter(marks).collect();
    let under = st.frames.iter().filter(|(id, _)| tied.contains(id)).map(|(_, r)| r.bottom()).fold(f.window.bottom(), f32::max);
    let pressed = bar(ui, room, egui::pos2(f.window.center().x, under + BAR_GAP), &mut f);
    if f.shown() != before {
        f.pending = Some(now);
    }
    if let Some(last) = f.pending {
        // A drag's at its release, the wheel's once it has stopped.
        let (down, released) = ui.input(|i| (i.pointer.any_down(), i.pointer.any_released()));
        if !down && (pressed || released || now - last > GESTURE_GAP) {
            f.commit(e);
        } else {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
        }
    }
    st.framer = Some(f);
}

/// This frame's gestures over the active view.
fn gestures(ui: &egui::Ui, response: &egui::Response, e: &Editor, f: &mut ViewFramer, on: On, hand: Hand<'_>, now: f64) {
    if let Some(p) = hand.pinch {
        if p.translation != egui::Vec2::ZERO {
            f.slide(DVec2::new(p.translation.x as f64, p.translation.y as f64), &on);
        }
        f.zoom_at(e, &On { at: f.at(), ..on }, p.center, p.zoom as f64);
    }
    if hand.fingers {
        return;
    }
    let (hover, pressed) = ui.input(|i| (i.pointer.hover_pos(), i.pointer.press_origin()));
    let mut m = moves(ui, response, hand.nav);
    if response.dragged_by(egui::PointerButton::Secondary) && !hand.nav.style.drags_with(Button::Right) {
        let d = response.drag_delta();
        m.pan += DVec2::new(d.x as f64, d.y as f64);
    }
    if response.drag_started() {
        f.pivot = pressed.map(|p| f.point_at(e, &on, p));
        f.last_fingers = None;
    } else if m.orbit != DVec2::ZERO && !response.dragged() {
        // Two fingers: about the point under the pointer as they began.
        if f.last_fingers.is_none_or(|t| now - t > GESTURE_GAP) {
            f.pivot = hover.map(|p| f.point_at(e, &on, p));
        }
        f.last_fingers = Some(now);
    }
    if m.orbit != DVec2::ZERO {
        // As its level is turned on the sheet.
        f.turn(DVec2::from_angle(-on.lv.angle() as f64).rotate(m.orbit));
    }
    if m.pan != DVec2::ZERO {
        f.slide(m.pan, &on);
    }
    if m.shift_drag != DVec2::ZERO {
        f.move_eye(m.shift_drag, &on);
    }
    if m.zoom != 0.0
        && let Some(p) = m.zoom_from.or(hover)
    {
        f.zoom_at(e, &On { at: f.at(), ..on }, p, factor_of(m.zoom));
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(if response.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
    }
}

/// The active view's bar, its top at `at` as far as `room` lets it: the directions, the lens, show
/// all, fit, the focal length or the scale; whether a button was pressed.
fn bar(ui: &mut egui::Ui, room: egui::Rect, at: egui::Pos2, f: &mut ViewFramer) -> bool {
    let mut pressed = false;
    egui::Area::new(egui::Id::unique("view_framer_bar"))
        .order(crate::kit::depth::FURNITURE)
        .pivot(egui::Align2::CENTER_TOP)
        .fixed_pos(at)
        .constrain_to(room.shrink(8.0))
        .show(ui.ctx(), |ui| {
            egui::Frame::window(ui.style()).show(ui, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 6.0);
                let (frame, lens) = f.look.frame();
                ui.horizontal(|ui| {
                    use crate::kit::style::{BAR_BUTTON, BAR_ICON, Tip};
                    use crate::kit::widgets::{IconButton, Look as ButtonLook, Segment, TextButton, segmented_sized};
                    // The directions, none lit when the view looks along none of them.
                    let directions: Vec<Segment> = DIRECTIONS
                        .iter()
                        .map(|(d, _, icon)| {
                            let along = Frame::of(*d).forward;
                            let on = f.look == Look::Standard(*d) || (lens.is_some() && (frame.forward - along).length() < 1e-6);
                            Segment::image(&d.label(), "", icon.clone(), on)
                        })
                        .collect();
                    let id = ui.make_persistent_id("view_framer_directions");
                    let handle = |i: usize| format!("view_framer.dir:{}", DIRECTIONS[i].1);
                    if let Some(i) = segmented_sized(ui, id, &directions, (BAR_BUTTON, BAR_ICON), handle) {
                        f.look_along(DIRECTIONS[i].0);
                        pressed = true;
                    }
                    ui.separator();
                    // Lit in perspective, as the 3D view's; none for a view with projections.
                    let lens_button = IconButton::new(icons::PERSPECTIVE, BAR_BUTTON, BAR_ICON).look(ButtonLook::Bar);
                    let r = lens_button.lit(lens.is_some()).enabled(!f.projected).show(ui);
                    crate::kit::handles::publish_enabled(|| "view_framer.perspective".into(), r.rect, !f.projected);
                    let tip = if f.projected { t!("drawing.framer.has_projections") } else { t!("toolbar.perspective") };
                    if r.tip(tip).clicked() && !f.projected {
                        if lens.is_some() {
                            f.switch_to_parallel()
                        } else {
                            f.switch_to_perspective()
                        }
                        pressed = true;
                    }
                    ui.separator();
                    // An automatic frame shows it all already.
                    let all = TextButton::new(t!("drawing.framer.show_all")).enabled(!f.auto).show(ui);
                    crate::kit::handles::publish_enabled(|| "view_framer.show_all".into(), all.rect, !f.auto);
                    let fit = TextButton::new(t!("drawing.framer.fit_frame")).enabled(!f.auto).show(ui);
                    crate::kit::handles::publish_enabled(|| "view_framer.fit_frame".into(), fit.rect, !f.auto);
                    if all.clicked() {
                        f.show_all();
                    }
                    if fit.clicked() {
                        f.fit_frame();
                    }
                    pressed |= all.clicked() || fit.clicked();
                    ui.separator();
                    if let Some(p) = lens {
                        let mut focal = focal_of(p.fov_y);
                        ui.spacing_mut().slider_width = 90.0;
                        // Shown rounded, never rounded itself.
                        let slider = egui::Slider::new(&mut focal, FOCAL.0..=FOCAL.1)
                            .logarithmic(true)
                            .suffix(" mm")
                            .custom_formatter(|v, _| format!("{v:.0}"));
                        let changed = ui.add(slider);
                        crate::kit::handles::publish(|| "view_framer.focal".into(), changed.rect);
                        if changed.changed() {
                            f.set_focal(focal);
                        }
                    } else {
                        ui.label(scale_label(f.scale));
                    }
                });
            });
        });
    pressed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube_framer(look: Look) -> ViewFramer {
        let corners = skraft_model::kernel::box_corners(DVec3::ZERO, DVec3::new(900.0, 300.0, 500.0)).to_vec();
        let kind = ViewKind::Base { subject: Subject::Model, look: look.clone(), scale: 0.2, at: DVec2::ZERO };
        let view = View {
            name: "V".into(),
            kind,
            style: ViewStyle::Lines,
            crop: None,
            transparent: false,
            tangent_edges: Default::default(),
            explode: DVec3::ZERO,
        };
        let mut f = ViewFramer {
            id: Id(1),
            view,
            look,
            parts: Vec::new(),
            corners,
            centre: DVec3::new(450.0, 150.0, 250.0),
            radius: 550.0,
            scale: 0.2,
            unrounded: 0.2,
            projected: false,
            crop: Crop { lo: -DVec2::ONE, hi: DVec2::ONE },
            mid: DVec2::new(100.0, 70.0),
            auto: true,
            parallel: None,
            pivot: None,
            last_fingers: None,
            pending: None,
            revision: 0,
            window: egui::Rect::NOTHING,
        };
        f.crop = f.full();
        f
    }

    /// It on a sheet seen at 2 points a millimetre.
    fn on(f: &ViewFramer) -> On {
        On { lv: Paperview::new(egui::pos2(500.0, 400.0), DVec2::new(100.0, 70.0), 2.0), at: f.at() }
    }

    #[test]
    fn dragging_down_raises_the_eye_and_stops_short_of_going_over() {
        let front = Frame::of(Direction::Front);
        let (down, _) = orbit(front, DVec2::new(0.0, 100.0));
        assert!(down.forward.z < -0.1, "the eye rose: it looks down");
        assert!(down.up.z > 0.0);
        let top = Frame::of(Direction::Top);
        let (over, _) = orbit(top, DVec2::new(0.0, 100.0));
        assert!((over.forward - top.forward).length() < 1e-9, "not past the top");
        let (back, _) = orbit(top, DVec2::new(0.0, -100.0));
        assert!(back.forward.z > top.forward.z && back.up.z > 0.0, "down from the top");
    }

    #[test]
    fn dragging_across_keeps_the_view_level() {
        let (turned, _) = orbit(Frame::of(Direction::Front), DVec2::new(80.0, 0.0));
        assert!(turned.right.z.abs() < 1e-12 && turned.forward.z.abs() < 1e-12);
    }

    #[test]
    fn a_camera_is_taken_into_a_turned_occurrence_axes() {
        // An occurrence turned a quarter about Z: what the world sees along +Y, its axes see
        // along +X... its inverse brings the camera there.
        let placed = DAffine3::from_rotation_z(std::f64::consts::FRAC_PI_2);
        let Look::Camera { forward, up, perspective } =
            look_in(placed.inverse(), DVec3::Y, DVec3::Z, Some((DVec3::new(0.0, -10.0, 0.0), 0.7)), DVec2::new(100.0, 80.0))
        else {
            unreachable!()
        };
        assert!((forward - DVec3::X).length() < 1e-9 && (up - DVec3::Z).length() < 1e-9);
        assert!((perspective.unwrap().eye - DVec3::new(-10.0, 0.0, 0.0)).length() < 1e-9);
    }

    #[test]
    fn the_eye_found_sees_every_corner_within_the_frame() {
        let f = cube_framer(Look::Standard(Direction::Iso));
        let frame = Frame::of(Direction::Iso);
        let (fov_y, aspect) = (fov_of(50.0), 1.5);
        let eye = eye_fitting(&f.corners, &frame, fov_y, aspect);
        let t = (fov_y / 2.0).tan();
        let mut tight = 0.0f64;
        for c in &f.corners {
            let q = frame.project(*c - eye);
            assert!(q.z > 0.0, "in front of the eye");
            let reach = (q.x.abs() / (q.z * t * aspect)).max(q.y.abs() / (q.z * t));
            assert!(reach <= 1.0 + 1e-9);
            tight = tight.max(reach);
        }
        assert!(tight > 0.8, "and not far off: {tight}");
    }

    #[test]
    fn a_focal_length_reads_back() {
        assert!((focal_of(fov_of(35.0)) - 35.0).abs() < 1e-9);
    }

    #[test]
    fn turning_about_a_point_keeps_it_where_it_is_in_the_frame() {
        // Parallel.
        let mut f = cube_framer(Look::Standard(Direction::Front));
        let place = on(&f);
        f.slide(DVec2::new(30.0, 10.0), &place);
        let pivot = DVec3::new(800.0, 0.0, 400.0);
        f.pivot = Some(pivot);
        let in_frame = |f: &ViewFramer| {
            let frame = f.look.frame().0;
            (frame.project(pivot).truncate() - f.box_mid(&frame)) * f.scale - f.crop.lo
        };
        let before = in_frame(&f);
        f.turn(DVec2::new(70.0, 40.0));
        assert!((in_frame(&f) - before).length() < 1e-9);
        // In perspective: its place seen from the eye.
        let mut f = cube_framer(Look::Standard(Direction::Front));
        f.switch_to_perspective();
        f.auto = false;
        f.pivot = Some(pivot);
        let seen = |f: &ViewFramer| {
            let (frame, lens) = f.look.frame();
            let c = frame.project(pivot - lens.unwrap().eye);
            DVec2::new(c.x / c.z, c.y / c.z)
        };
        let before = seen(&f);
        f.turn(DVec2::new(70.0, 40.0));
        assert!((seen(&f) - before).length() < 1e-9);
    }

    fn editor() -> Editor {
        Editor::new(Document::new(), Box::new(NoKernel))
    }

    #[test]
    fn in_a_window_the_wheel_zooms_at_the_pointer_without_steps() {
        let mut f = cube_framer(Look::Standard(Direction::Front));
        f.auto = false;
        let e = editor();
        let (size, p) = (f.crop.size(), egui::pos2(530.0, 380.0));
        let model = on(&f).to_paper(p) / f.scale;
        for _ in 0..40 {
            let place = on(&f);
            f.zoom_at(&e, &place, p, 1.001);
        }
        assert_eq!(scale_label(f.scale), scale_label(1.0 / 4.8), "small steps add up: {}", f.scale);
        assert!((on(&f).to_paper(p) / f.scale - model).length() < 1e-9, "what is under the pointer stays there");
        assert!((f.crop.size() - size).length() < 1e-9 && f.mid == DVec2::new(100.0, 70.0), "the window too");
    }

    #[test]
    fn an_automatic_frame_follows_its_subject_in_place() {
        for perspective in [false, true] {
            let mut f = cube_framer(Look::Standard(Direction::Front));
            let e = editor();
            if perspective {
                f.switch_to_perspective();
            }
            let (mid, size) = (f.mid, f.crop.size());
            let place = on(&f);
            f.zoom_at(&e, &place, egui::pos2(530.0, 380.0), 1.5);
            assert!((f.crop.size() / size - 1.5).abs().max_element() < 0.01, "as large as its subject");
            f.turn(DVec2::new(90.0, 40.0));
            let (lo, hi) = f.subject_on_paper().unwrap();
            assert!((f.crop.lo - lo).length() + (f.crop.hi - hi).length() < 1e-9, "nothing cut, nothing more");
            assert!(f.auto && f.mid == mid);
            let View { crop, kind: ViewKind::Base { at, .. }, .. } = f.shown() else { unreachable!() };
            assert_eq!(crop.is_some(), perspective, "a perspective keeps its frame");
            assert!((at + crop.map_or(DVec2::ZERO, |c| c.middle()) - mid).length() < 1e-9, "where it was on the sheet");
        }
    }

    #[test]
    fn a_perspective_follows_its_parts_moved_apart_and_back() {
        let mut f = cube_framer(Look::Standard(Direction::Iso));
        f.switch_to_perspective();
        let scale = |f: &ViewFramer| {
            let p = f.look.frame().1.unwrap();
            p.to_paper() / (f.centre - p.eye).length()
        };
        // Its corners `k` times further from another middle.
        let apart = |f: &ViewFramer, k: f64, by: DVec3| {
            let corners = f.corners.iter().map(|c| f.centre + by + (*c - f.centre) * k).collect();
            ViewFramer { corners, centre: f.centre + by, radius: f.radius * k, ..f.clone() }.follow(f)
        };
        let by = DVec3::new(40.0, -20.0, 10.0);
        let wide = apart(&f, 4.0, by);
        assert!((scale(&wide) / scale(&f) - 1.0).abs() < 1e-9, "drawn at the same size");
        assert!((wide.crop.size() / f.crop.size() - 4.0).abs().max_element() < 1e-9, "its frame around them");
        assert!(wide.auto && wide.mid == f.mid);
        let back = apart(&wide, 0.25, -by);
        assert!((back.crop.lo - f.crop.lo).length() + (back.crop.hi - f.crop.hi).length() < 1e-9);
    }

    #[test]
    fn slid_its_frame_is_a_window_until_fitted_again() {
        let mut f = cube_framer(Look::Standard(Direction::Front));
        let (size, place) = (f.crop.size(), on(&f));
        f.slide(DVec2::new(5.0, 0.0), &place);
        assert!(!f.auto);
        f.turn(DVec2::new(90.0, 40.0));
        assert!((f.crop.size() - size).length() < 1e-9, "the window did not move");
        f.fit_frame();
        assert!(f.auto && f.shown().crop.is_none() && (f.crop.size() - f.full().size()).length() < 1e-9);
    }

    #[test]
    fn the_subject_cannot_leave_the_window() {
        let mut f = cube_framer(Look::Standard(Direction::Front));
        let place = on(&f);
        f.slide(DVec2::new(100000.0, -100000.0), &place);
        let (lo, hi) = f.subject_on_paper().unwrap();
        assert!(f.crop.lo.cmplt(hi).all() && f.crop.hi.cmpgt(lo).all(), "a part of it stays");
    }

    #[test]
    fn show_all_keeps_the_window_and_fills_it_with_the_subject() {
        let mut f = cube_framer(Look::Standard(Direction::Front));
        let size = f.crop.size();
        f.auto = false;
        f.scale = 0.5;
        f.show_all();
        assert!((f.scale - 0.2).abs() < 1e-12, "the subject held again");
        f.crop = Crop { lo: -size * 0.4321, hi: size * 0.4321 };
        f.show_all();
        let whole = f.subject_on_paper().unwrap().1;
        assert!(whole.x <= f.crop.hi.x + 1e-9 && whole.x > f.crop.hi.x * 0.98, "as large as it holds");
        assert!(!f.auto && f.crop.middle().length() < 1e-9);
    }

    struct NoKernel;
    impl skraft_model::kernel::KernelService for NoKernel {
        fn submit(&mut self, _: skraft_model::kernel::JobId, _: skraft_model::kernel::Job) {}
        fn poll(&mut self) -> Vec<(skraft_model::kernel::JobId, skraft_model::kernel::JobResult)> {
            Vec::new()
        }
    }
}
