//! A small view moved as the 3D view (docs/ui/navigation-styles.md): the pointer's and the
//! trackpad's gestures over it read by the navigation preferences, for what has no tool of its
//! own (a component's preview, a view being framed).

use glam::DVec2;
use skraft_tools::camera::ZOOM_STEP;
use skraft_tools::navigation::{NavAction, Trigger};

use crate::kit::keys::{BUTTONS, nav_mods};
use crate::kit::scroll::{Scroll, scrolls, zoom};
use crate::prefs::Navigation;

/// How long without trackpad scrolling ends a trackpad gesture (seconds): the next one picks
/// a new orbit pivot.
pub const GESTURE_GAP: f64 = 0.3;
/// How far a zoom drag moves for one wheel notch (points).
pub const ZOOM_DRAG_PX: f64 = 20.0;

/// The zoom steps (a wheel notch at rate 1, positive: closer) that bring `factor` times closer.
pub fn steps_of(factor: f64) -> f64 {
    factor.ln() / -ZOOM_STEP.ln()
}

/// How many times closer `steps` bring.
pub fn factor_of(steps: f64) -> f64 {
    ZOOM_STEP.powf(-steps)
}

/// What a frame's gestures do to the view.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Moves {
    /// The orbit, in points at the camera's `ORBIT_SPEED`: the speed and directions applied.
    pub orbit: DVec2,
    /// The pan by the style's gestures (points; the picture follows).
    pub pan: DVec2,
    /// The left button's drag with Shift (points), which is no gesture of the style's.
    pub shift_drag: DVec2,
    /// Zoom steps, positive: closer.
    pub zoom: f64,
    /// Where a zoom drag under way began, moving or not.
    pub zoom_from: Option<egui::Pos2>,
}

/// The gestures over `response` this frame: the left button orbits (no tool here), Shift apart;
/// the other buttons do what the style binds them to, with the modifiers held; a trackpad's
/// scroll the style's; the wheel and a pinch zoom. The free orbit is the orbit: such a view
/// stays level.
pub fn moves(ui: &egui::Ui, response: &egui::Response, nav: &Navigation) -> Moves {
    use egui::PointerButton::Primary;
    let mut m = Moves::default();
    // Read at each frame: it follows the wheel and the fingers from one to the next.
    let pinch = f64::from(zoom(ui.ctx(), nav.zoom_reversed()));
    let mods = ui.input(|i| i.modifiers);
    let d = response.drag_delta();
    let d = DVec2::new(f64::from(d.x), f64::from(d.y));
    if response.dragged_by(Primary) {
        if mods.shift {
            m.shift_drag += d;
        } else {
            m.orbit += d * nav.mouse_orbit();
        }
    }
    for (b, eb) in BUTTONS {
        if !response.dragged_by(eb) {
            continue;
        }
        match nav.style.resolve(Trigger::Drag(b), nav_mods(ui.ctx(), mods)) {
            Some(NavAction::Orbit | NavAction::FreeOrbit) => m.orbit += d * nav.mouse_orbit(),
            Some(NavAction::Pan) => m.pan += d,
            Some(NavAction::ZoomDrag) => {
                m.zoom -= d.y / ZOOM_DRAG_PX * nav.wheel_steps();
                m.zoom_from = ui.input(|i| i.pointer.press_origin());
            }
            _ => {}
        }
    }
    if !response.hovered() {
        return m;
    }
    let (events, smooth, touch) = ui.input(|i| (i.events.clone(), i.smooth_scroll_delta, i.multi_touch().is_some()));
    for (scroll, modifiers) in scrolls(&events) {
        match scroll {
            // None left: a gesture begun with ⌘ zooms to its end, ⌘ released or not.
            Scroll::Fingers(_) if smooth == egui::Vec2::ZERO => {}
            // A pan follows the fingers, an orbit goes against them.
            Scroll::Fingers(delta) => {
                let d = DVec2::new(f64::from(delta.x), f64::from(delta.y));
                match nav.style.trackpad.resolve(modifiers.shift, modifiers.alt) {
                    NavAction::Pan => m.pan += d,
                    _ => m.orbit -= d * nav.trackpad_orbit(),
                }
            }
            Scroll::Wheel(notches) => m.zoom += f64::from(notches) * nav.wheel_steps(),
        }
    }
    if (pinch - 1.0).abs() > 1e-4 {
        // Two fingers on a screen: exact, what is under them follows.
        m.zoom += steps_of(pinch) * if touch { 1.0 } else { nav.zoom_rate() };
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, MouseWheelUnit, PointerButton, pos2, vec2};
    use skraft_tools::navigation::Preset;

    fn nav(preset: Preset) -> Navigation {
        Navigation { style: preset.style(), ..Navigation::default() }
    }

    /// One frame of `events` over a view; its moves.
    fn frame(ctx: &egui::Context, time: f64, modifiers: Modifiers, mut events: Vec<Event>, nav: &Navigation) -> Moves {
        let mut out = None;
        events.insert(0, Event::ModifiersChanged(modifiers));
        let screen = egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 400.0));
        let input = egui::RawInput { time: Some(time), events, screen_rect: Some(screen), ..Default::default() };
        ctx.run_ui(input, |ui| {
            let response = ui.interact(screen, egui::Id::unique("view"), egui::Sense::click_and_drag());
            out.get_or_insert_with(|| moves(ui, &response, nav));
        })
        .textures_delta
        .clear();
        out.unwrap()
    }

    /// `button` dragged by (30, 20) with `modifiers`.
    fn dragged(button: PointerButton, modifiers: Modifiers, nav: &Navigation) -> Moves {
        let ctx = egui::Context::default();
        let at = pos2(100.0, 100.0);
        frame(&ctx, 0.0, modifiers, vec![Event::PointerMoved(at)], nav);
        frame(&ctx, 0.1, modifiers, vec![Event::PointerButton { pos: at, button, pressed: true, modifiers }], nav);
        // Past egui's drag threshold, then the move looked at.
        frame(&ctx, 0.2, modifiers, vec![Event::PointerMoved(at + vec2(50.0, 0.0))], nav);
        frame(&ctx, 0.3, modifiers, vec![Event::PointerMoved(at + vec2(80.0, 20.0))], nav)
    }

    fn slid(modifiers: Modifiers, nav: &Navigation) -> Moves {
        let ctx = egui::Context::default();
        frame(&ctx, 0.0, modifiers, vec![Event::PointerMoved(pos2(100.0, 100.0))], nav);
        let wheel = Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(3.0, -4.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers,
        };
        frame(&ctx, 0.1, modifiers, vec![wheel], nav)
    }

    const D: DVec2 = DVec2::new(30.0, 20.0);

    #[test]
    fn each_style_s_buttons_orbit_and_pan() {
        use PointerButton::{Middle, Secondary};
        let (none, shift, ctrl, alt) = (Modifiers::NONE, Modifiers::SHIFT, Modifiers::CTRL, Modifiers::ALT);
        for (preset, orbit, pan) in [
            (Preset::SketchUp, (Middle, none), (Middle, shift)),
            (Preset::Fusion, (Middle, shift), (Middle, none)),
            (Preset::SolidWorks, (Middle, none), (Middle, ctrl)),
            (Preset::Onshape, (Secondary, alt), (Middle, none)),
            (Preset::Onshape, (Secondary, none), (Secondary, ctrl)),
            (Preset::Rhino, (Secondary, none), (Secondary, shift)),
            (Preset::Blender, (Middle, none), (Middle, shift)),
        ] {
            let nav = nav(preset);
            let turned = Moves { orbit: D * nav.mouse_orbit(), ..Moves::default() };
            assert_eq!(dragged(orbit.0, orbit.1, &nav), turned, "{preset:?}");
            assert_eq!(dragged(pan.0, pan.1, &nav), Moves { pan: D, ..Moves::default() }, "{preset:?}");
        }
    }

    #[test]
    fn a_zoom_drag_zooms_from_where_it_began() {
        for (preset, button, modifiers, way) in [
            (Preset::SolidWorks, PointerButton::Middle, Modifiers::SHIFT, 1.0),
            (Preset::Rhino, PointerButton::Secondary, Modifiers::CTRL, -1.0),
        ] {
            let m = dragged(button, modifiers, &nav(preset));
            assert!(m.zoom * way > 0.0 && m.orbit == DVec2::ZERO && m.pan == DVec2::ZERO, "{preset:?} {m:?}");
            assert_eq!(m.zoom_from, Some(pos2(100.0, 100.0)));
        }
    }

    #[test]
    fn the_left_button_orbits_in_every_style_shift_apart() {
        for preset in [Preset::SketchUp, Preset::Fusion, Preset::Rhino] {
            let nav = nav(preset);
            let m = dragged(PointerButton::Primary, Modifiers::NONE, &nav);
            assert_eq!(m, Moves { orbit: D * nav.mouse_orbit(), ..Moves::default() });
            let m = dragged(PointerButton::Primary, Modifiers::SHIFT, &nav);
            assert_eq!(m, Moves { shift_drag: D, ..Moves::default() });
        }
    }

    #[test]
    fn two_fingers_do_what_the_style_says() {
        let d = DVec2::new(3.0, -4.0);
        let sketchup = nav(Preset::SketchUp);
        assert_eq!(slid(Modifiers::NONE, &sketchup), Moves { orbit: -d * sketchup.trackpad_orbit(), ..Moves::default() });
        assert_eq!(slid(Modifiers::SHIFT, &sketchup), Moves { pan: d, ..Moves::default() });
        assert_eq!(slid(Modifiers::NONE, &nav(Preset::Fusion)), Moves { pan: d, ..Moves::default() });
    }

    #[test]
    fn the_speeds_and_directions_are_the_preferences() {
        let nav = Navigation { orbit_speed: 2.0, mouse_invert_x: true, ..Navigation::default() };
        let plain = dragged(PointerButton::Middle, Modifiers::NONE, &Navigation::default()).orbit;
        let m = dragged(PointerButton::Middle, Modifiers::NONE, &nav).orbit;
        assert!((m - plain * DVec2::new(-2.0, 2.0)).length() < 1e-9);
    }

    #[test]
    fn steps_and_factors_are_each_other_s_inverse() {
        assert!((steps_of(1.0 / 0.85) - 1.0).abs() < 1e-12 && (factor_of(steps_of(1.7)) - 1.7).abs() < 1e-12);
    }
}
