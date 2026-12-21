//! Drives the real view without a browser: pointer, touch, keys and text.

use gpui::{
    AppContext, Bounds, Entity, InputEvent, Modifiers, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, TestAppContext, TouchEvent,
    TouchId, TouchPhase, VisualTestContext, point, px, size,
};

use crate::color::Rgba;
use crate::palette::Harmony;
use crate::platform::Decoded;
use crate::state::State;

struct Page<'a> {
    state: Entity<State>,
    cx: &'a mut VisualTestContext,
}

impl<'a> Page<'a> {
    fn open(cx: &'a mut TestAppContext, (w, h): (f32, f32)) -> Page<'a> {
        let (state, cx) = cx.add_window_view(|window, cx| State::new(None, window, cx));
        cx.simulate_resize(size(px(w), px(h)));
        // Focus changes are only reported to an active window.
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        Page { state, cx }
    }

    fn read<R>(&self, f: impl FnOnce(&State) -> R) -> R {
        self.cx.read_entity(&self.state, |s, _| f(s))
    }

    fn color(&self) -> Rgba {
        self.read(State::color)
    }

    fn typed(&self) -> (String, bool) {
        self.cx.read_entity(&self.state, |s, cx| {
            let input = s.input.read(cx);
            (input.text.clone(), input.bad)
        })
    }

    fn rect(&mut self, name: &'static str) -> Bounds<Pixels> {
        self.cx.debug_bounds(name).unwrap_or_else(|| panic!("no element {name}"))
    }

    fn at(&mut self, name: &'static str, [x, y]: [f32; 2]) -> Point<Pixels> {
        let b = self.rect(name);
        b.origin + point(b.size.width * x, b.size.height * y)
    }

    /// Presses at one fraction of an element and releases at another.
    fn drag(&mut self, name: &'static str, from: [f32; 2], to: [f32; 2]) {
        let (from, to, none) = (self.at(name, from), self.at(name, to), Modifiers::none());
        self.cx.simulate_mouse_move(from, None, none);
        self.cx.simulate_mouse_down(from, MouseButton::Left, none);
        self.cx.simulate_mouse_move(to, MouseButton::Left, none);
        self.cx.simulate_mouse_up(to, MouseButton::Left, none);
    }

    fn click(&mut self, name: &'static str) {
        self.drag(name, [0.5, 0.5], [0.5, 0.5]);
    }
}

const WIDE: (f32, f32) = (1280.0, 860.0);

#[gpui::test]
fn a_field_drag_picks_and_undoes_as_one_step(cx: &mut TestAppContext) {
    let mut p = Page::open(cx, WIDE);
    let before = p.color();
    p.drag("field", [0.2, 0.2], [0.75, 0.5]);
    let hsv = p.read(|s| s.pick.hsv);
    assert!((hsv.s - 0.75).abs() < 0.01 && (hsv.v - 0.5).abs() < 0.01, "{hsv:?}");
    assert_eq!(p.typed().0, p.color().hex_alpha());
    p.click("undo");
    assert_eq!(p.color(), before);
    assert!(p.read(|s| !s.can_undo() && s.can_redo()));
    p.click("redo");
    assert_ne!(p.color(), before);
}

#[gpui::test]
fn drags_clamp_at_the_edges(cx: &mut TestAppContext) {
    let mut p = Page::open(cx, WIDE);
    p.drag("field", [0.5, 0.5], [4.0, -3.0]);
    assert_eq!(p.read(|s| (s.pick.hsv.s, s.pick.hsv.v)), (1.0, 1.0));
    p.click("hue");
    assert_eq!(p.color(), Rgba::new(0, 255, 255));
    p.drag("alpha", [0.5, 0.5], [-1.0, 0.5]);
    assert_eq!(p.read(|s| s.pick.alpha), 0.0);
    assert_eq!(p.read(|s| s.dragging), None);
}

#[gpui::test]
fn a_click_within_one_frame_still_ends(cx: &mut TestAppContext) {
    let mut p = Page::open(cx, WIDE);
    let position = p.at("field", [0.5, 0.5]);
    p.cx.update(|window, cx| {
        let (button, modifiers) = (MouseButton::Left, Modifiers::none());
        let down = MouseDownEvent { button, position, modifiers, click_count: 1, first_mouse: false };
        let up = MouseUpEvent { button, position, modifiers, click_count: 1 };
        window.dispatch_event(MouseMoveEvent { position, pressed_button: None, modifiers }.to_platform_input(), cx);
        window.dispatch_event(down.to_platform_input(), cx);
        window.dispatch_event(up.to_platform_input(), cx);
    });
    assert_eq!(p.read(|s| s.dragging), None);
    assert!((p.read(|s| s.pick.hsv.s) - 0.5).abs() < 0.01);
}

#[gpui::test]
fn a_finger_drags_the_field_instead_of_scrolling(cx: &mut TestAppContext) {
    let mut p = Page::open(cx, (390.0, 600.0));
    let top = p.rect("field").top();
    for (phase, at) in [
        (TouchPhase::Started, [0.5, 0.1]),
        (TouchPhase::Moved, [0.5, 0.5]),
        (TouchPhase::Ended, [0.25, 0.75]),
    ] {
        let position = p.at("field", at);
        p.cx.simulate_event(TouchEvent { id: TouchId(1), phase, position, predicted_position: None, force: None });
    }
    let hsv = p.read(|s| s.pick.hsv);
    assert!((hsv.s - 0.25).abs() < 0.01 && (hsv.v - 0.25).abs() < 0.01, "{hsv:?}");
    assert_eq!(p.rect("field").top(), top);
}

impl Page<'_> {
    /// One finger along `path`, a millisecond a step: fast enough to fling.
    fn swipe(&mut self, id: u64, path: &[Point<Pixels>]) {
        let last = path.len() - 1;
        for (i, &position) in path.iter().enumerate() {
            let phase = match i {
                0 => TouchPhase::Started,
                i if i == last => TouchPhase::Ended,
                _ => TouchPhase::Moved,
            };
            self.cx.simulate_event(TouchEvent { id: TouchId(id), phase, position, predicted_position: None, force: None });
        }
    }
}

#[gpui::test]
fn a_sideways_swipe_does_not_scroll(cx: &mut TestAppContext) {
    let mut p = Page::open(cx, (390.0, 600.0));
    let top = p.rect("field").top();
    // Right to left, which would scroll down. The page margin is clear of anything draggable.
    let y = p.rect("page").center().y;
    let path: Vec<_> = (0..8).map(|i| point(px(380.0 - 40.0 * i as f32), y)).collect();
    p.swipe(1, &path);
    p.cx.run_until_parked();
    assert_eq!(p.rect("field").top(), top);
}

#[gpui::test]
fn a_finger_that_stops_a_fling_drags_the_field(cx: &mut TestAppContext) {
    let mut p = Page::open(cx, (390.0, 600.0));
    let x = px(4.0);
    let path: Vec<_> = (0..8).map(|i| point(x, px(560.0 - 30.0 * i as f32))).collect();
    p.swipe(1, &path);
    let before = p.color();
    let top = p.rect("field").top();
    let (from, to) = (p.at("field", [0.5, 0.55]), p.at("field", [0.5, 0.9]));
    p.swipe(2, &[from, point(from.x, (from.y + to.y) / 2.0), to]);
    assert_ne!(p.color(), before);
    let hsv = p.read(|s| s.pick.hsv);
    assert!((hsv.v - 0.1).abs() < 0.02, "{hsv:?}");
    assert_eq!(p.rect("field").top(), top, "the page scrolled");
    assert_eq!(p.read(|s| s.dragging), None);
}

#[gpui::test]
fn typing_a_color_follows_live_and_bad_text_changes_nothing(cx: &mut TestAppContext) {
    let mut p = Page::open(cx, WIDE);
    // The first click selects everything, so typing replaces it.
    p.click("input");
    p.cx.simulate_input("tomato");
    assert_eq!(p.color(), Rgba::new(255, 99, 71));
    assert_eq!(p.typed(), ("tomato".into(), false));
    p.cx.simulate_input("xx");
    assert_eq!(p.typed(), ("tomatoxx".into(), true));
    assert_eq!(p.color(), Rgba::new(255, 99, 71));
    p.cx.simulate_keystrokes("backspace left shift-right backspace");
    assert_eq!(p.typed(), ("tomato".into(), false));
    // Leaving shows the color in the usual form, and gives the keys back to the page.
    p.cx.simulate_keystrokes("escape 5");
    assert_eq!(p.typed().0, "#ff6347");
    assert_eq!(p.read(|s| s.harmony), Harmony::Triad);
}

#[gpui::test]
fn keys_drive_it(cx: &mut TestAppContext) {
    let p = Page::open(cx, WIDE);
    p.cx.simulate_keystrokes("5");
    assert_eq!(p.read(|s| (s.harmony, s.ramps.len())), (Harmony::Triad, 4));
    p.cx.simulate_keystrokes("s");
    assert_eq!(p.read(|s| s.saved.clone()), [p.color()]);
    let v = p.read(|s| s.pick.hsv.v);
    p.cx.simulate_keystrokes("shift-down");
    assert!((v - p.read(|s| s.pick.hsv.v) - 0.1).abs() < 0.001);
    p.cx.simulate_keystrokes("cmd-z");
    assert_eq!(p.read(|s| s.pick.hsv.v), v);
    p.cx.simulate_keystrokes("cmd-shift-z");
    assert_ne!(p.read(|s| s.pick.hsv.v), v);
}

#[gpui::test]
fn space_rolls_a_color_even_after_a_click(cx: &mut TestAppContext) {
    let mut p = Page::open(cx, WIDE);
    p.click("harmony-triad");
    let before = p.color();
    p.cx.simulate_keystrokes("space");
    assert_ne!(p.color(), before);
    // Reached by tab instead, the same key presses the control.
    let undos = p.color();
    p.cx.simulate_keystrokes("tab space");
    assert_eq!(p.color(), undos);
}

#[gpui::test]
fn keycaps_light_up_and_can_be_pressed(cx: &mut TestAppContext) {
    let mut p = Page::open(cx, WIDE);
    let before = p.color();
    p.cx.simulate_event(gpui::KeyDownEvent {
        keystroke: gpui::Keystroke::parse("space").unwrap(),
        is_held: false,
        prefer_character_input: false,
    });
    assert_eq!(p.read(|s| s.pressed.clone()).as_deref(), Some("space"));
    p.cx.executor().advance_clock(std::time::Duration::from_millis(200));
    p.cx.run_until_parked();
    assert_eq!(p.read(|s| s.pressed.clone()), None);
    p.click("key-z");
    assert_eq!(p.color(), before);
    p.click("key-s");
    assert_eq!(p.read(|s| s.saved.clone()), [before]);
    let sat = p.read(|s| s.pick.hsv.s);
    p.click("key-→");
    assert!((p.read(|s| s.pick.hsv.s) - sat - 0.01).abs() < 0.001);
}

#[gpui::test]
fn an_image_gives_a_palette_and_samples(cx: &mut TestAppContext) {
    let mut p = Page::open(cx, WIDE);
    let rgba = [[255, 0, 0, 255], [0, 0, 255, 255]].concat().repeat(50);
    let image = Decoded { width: 2, height: 50, rgba };
    p.state.clone().update(p.cx, |s, cx| s.open_image(Some(image), cx));
    p.cx.run_until_parked();
    assert_eq!(p.read(|s| s.ramps[0].colors.len()), 2);
    p.drag("picture", [0.5, 0.5], [0.9, 0.5]);
    assert_eq!(p.color(), Rgba::new(0, 0, 255));
    p.click("close image");
    assert!(p.read(|s| s.picture.is_none()));
    assert_eq!(p.read(|s| s.harmony), Harmony::Shades);
}

#[gpui::test]
fn nothing_overflows_at_any_width(cx: &mut TestAppContext) {
    const NAMES: [&str; 13] = [
        "field", "hue", "alpha", "input", "copy-cmyk", "redo", "save", "git", "export-json",
        "harmony-square", "primary-50", "primary-950", "neutral-950",
    ];
    for (w, h) in [(360.0, 740.0), (768.0, 1024.0), (900.0, 770.0), (1280.0, 860.0), (1920.0, 1080.0)] {
        let mut p = Page::open(cx, (w, h));
        for name in NAMES {
            let b = p.rect(name);
            assert!(b.left() >= px(0.0) && b.right() <= px(w), "{w}: {name} at {b:?}");
        }
        if w >= 900.0 {
            let b = p.rect("git");
            assert!(b.bottom() <= px(h), "{w}x{h}: the footer is below the fold, {b:?}");
        }
    }
}
