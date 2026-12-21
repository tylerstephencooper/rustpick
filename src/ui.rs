//! The view. One typeface at two sizes, two grays, hairlines and square corners: the only
//! color on screen is the color being picked.

use gpui::{
    AnyElement, Bounds, ClickEvent, Context, Corners, CursorStyle, Div, ElementId, Entity,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, Pixels, Render, ScrollEvent, ScrollSource, SharedString, Stateful,
    StatefulInteractiveElement, Styled, TouchDragEvent, TouchPhase, Window, canvas, div, fill,
    linear_color_stop, linear_gradient, outline, point, prelude::FluentBuilder, px, size,
};

use crate::color::{self, Hsv, Rgba};
use crate::palette::{Export, Harmony, STEPS};
use crate::state::{Pick, State, Surface};

const BG: gpui::Rgba = gray(0x0a);
pub const FG: gpui::Rgba = gray(0xea);
pub const DIM: gpui::Rgba = gray(0x8c);
pub const SELECT: gpui::Rgba = gray(0x44);
const LINE: gpui::Rgba = gray(0x2c);
const CLEAR: gpui::Rgba = gpui::Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };

const fn gray(v: u8) -> gpui::Rgba {
    let v = v as f32 / 255.0;
    gpui::Rgba { r: v, g: v, b: v, a: 1.0 }
}

/// The site's pickaxe, one bit a pixel.
const LOGO: [u16; 16] =
    [0, 0, 0x7c0, 0xff8, 0x7f8, 0x78, 0xfc, 0x1dc, 0x39c, 0x71c, 0xe1c, 0x1c08, 0x7800, 0x7000, 0x3000, 0];

fn paint(c: Rgba) -> gpui::Rgba {
    let f = |v: u8| f32::from(v) / 255.0;
    gpui::Rgba { r: f(c.r), g: f(c.g), b: f(c.b), a: c.a }
}

/// Black or white, whichever reads better on `c`.
fn ink(c: Rgba) -> gpui::Rgba {
    if c.contrast(Rgba::new(10, 10, 10)) > c.contrast(Rgba::new(234, 234, 234)) { BG } else { FG }
}

fn row() -> Div {
    div().flex().flex_row().items_center()
}

fn col() -> Div {
    div().flex().flex_col()
}

/// Names an element for its state, and for the tests.
fn named(el: Div, id: impl Into<SharedString>) -> Stateful<Div> {
    let id = id.into();
    el.debug_selector({
        let id = id.clone();
        move || id.to_string()
    })
    .id(ElementId::Name(id))
}

type Cx<'a> = Context<'a, State>;

/// Calls `f` on a press. One by pointer hands the keys back to the page, so space still rolls a
/// new color after a click instead of pressing the same button again.
fn press(
    cx: &Cx,
    f: impl Fn(&mut State, bool, &mut Cx) + 'static,
) -> impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static {
    cx.listener(move |s, e: &ClickEvent, window, cx| {
        if !matches!(e, ClickEvent::Keyboard(_)) {
            window.focus(&s.focus, cx);
        }
        f(s, e.modifiers().shift, cx);
    })
}

impl Render for State {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = &*self;
        let view = window.viewport_size();
        let (w, h) = (f32::from(view.width), f32::from(view.height));
        let wide = w >= 900.0;
        // A wide page fits its window without scrolling, down to 770 points: short windows take
        // from the palette, tall ones give to the field. The rest has a fixed height.
        let palette_h = if wide { (h - 620.0).clamp(150.0, 240.0) } else { 240.0 };
        let tabs = if s.picture.is_some() { 42.0 } else { 0.0 };
        let field_h = if wide { (h - palette_h - 332.0).clamp(288.0, 640.0) - tabs } else { 260.0 };

        let top = if wide {
            row()
                .items_start()
                .gap(px(32.0))
                .child(picker(s, field_h, wide, cx).flex_1().min_w_0())
                .child(readout(s, cx).w(px(320.0)).flex_none())
        } else {
            col().gap(px(24.0)).child(picker(s, field_h, wide, cx)).child(readout(s, cx))
        };
        named(div(), "page")
            .size_full()
            .overflow_y_scroll()
            // A sideways swipe is not a scroll: without this GPUI turns it into one up or down.
            .restrict_scroll_to_axis()
            .bg(BG)
            .font_family(crate::FAMILY)
            .text_size(px(14.0))
            .line_height(px(18.0))
            .text_color(FG)
            .whitespace_nowrap()
            .track_focus(&s.focus)
            .on_key_down(cx.listener(State::key))
            .child(
                col()
                    .w_full()
                    .max_w(px(1280.0))
                    .mx_auto()
                    .pt(px(20.0))
                    .pb(px(16.0))
                    .px(px(if wide { 32.0 } else { 16.0 }))
                    .gap(px(20.0))
                    .child(header(s, w, cx))
                    .child(top)
                    .child(palette(s, wide, palette_h, cx))
                    .child(footer(s, w, wide, cx)),
            )
    }
}

/// A bare text button: bright under the pointer, inverted when `on`.
fn button(id: impl Into<SharedString>, name: &'static str, on: bool) -> Stateful<Div> {
    let (back, text) = if on { (FG, BG) } else { (CLEAR, FG) };
    named(row(), id)
        .tab_index(0)
        .h(px(26.0))
        .px(px(7.0))
        .cursor_pointer()
        .border_1()
        .border_color(back)
        .bg(back)
        .text_color(text)
        .when(!on, |b| b.hover(|b| b.bg(LINE)))
        .focus_visible(|b| b.border_color(DIM))
        .child(name)
}

fn action(name: &'static str, cx: &Cx, f: impl Fn(&mut State, &mut Cx) + 'static) -> Stateful<Div> {
    button(name, name, false).on_click(press(cx, move |s, _, cx| f(s, cx)))
}

fn logo() -> impl IntoElement {
    let mark = canvas(
        |_, _, _| (),
        |bounds, (), window, _| {
            for (y, bits) in LOGO.iter().enumerate() {
                for x in (0..16).filter(|x| bits >> (15 - x) & 1 == 1) {
                    let at = bounds.origin + point(px(x as f32 * 2.0), px(y as f32 * 2.0));
                    window.paint_quad(fill(Bounds::new(at, size(px(2.0), px(2.0))), FG));
                }
            }
        },
    );
    mark.size(px(32.0)).flex_none()
}

fn header(s: &State, w: f32, cx: &Cx) -> Div {
    let enabled = |on: bool, b: Stateful<Div>| if on { b } else { b.opacity(0.35) };
    row()
        .min_h(px(36.0))
        .gap(px(8.0))
        .justify_between()
        .child(
            row()
                .gap(px(8.0))
                .flex_none()
                .child(logo())
                .when(w >= 380.0, |b| b.child(div().text_size(px(28.0)).line_height(px(34.0)).child("rustpick"))),
        )
        .child(
            row()
                .flex_wrap()
                .justify_end()
                .mr(px(-8.0))
                .child(action("image", cx, |s, cx| s.browse(cx)))
                .when(s.eyedropper, |r| r.child(action("eyedropper", cx, |s, cx| s.eyedrop(cx))))
                .child(action("random", cx, |s, cx| s.random(cx)))
                .child(enabled(s.can_undo(), action("undo", cx, |s, cx| s.undo(cx))))
                .child(enabled(s.can_redo(), action("redo", cx, |s, cx| s.redo(cx)))),
        )
}

/// A hairline box with the `+` corners of the original ASCII frames. Drawn outside and
/// underneath, so neither the line nor the corners cover the color or a marker.
fn frame(inner: impl IntoElement) -> Div {
    let lines = canvas(
        |_, _, _| (),
        |bounds, (), window, _| {
            let b = bounds.dilate(px(1.0));
            window.paint_quad(outline(b, LINE, gpui::BorderStyle::Solid));
            for x in [b.left(), b.right() - px(1.0)] {
                for y in [b.top(), b.bottom() - px(1.0)] {
                    let across = Bounds::new(point(x - px(4.0), y), size(px(9.0), px(1.0)));
                    let down = Bounds::new(point(x, y - px(4.0)), size(px(1.0), px(9.0)));
                    window.paint_quad(fill(across, FG));
                    window.paint_quad(fill(down, FG));
                }
            }
        },
    );
    div().relative().w_full().child(lines.absolute().inset_0().size_full()).child(inner)
}

/// Something to drag a color out of. `draw` paints it and returns the part that answers to the
/// pointer, which an image may not fill.
fn surface(
    kind: Surface,
    cx: &Cx,
    draw: impl FnOnce(Bounds<Pixels>, &mut Window) -> Bounds<Pixels> + 'static,
) -> impl IntoElement {
    let state: Entity<State> = cx.entity();
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
        move |bounds, hitbox, window, cx| {
            let area = draw(bounds, window);
            if state.read(cx).dragging == Some(kind) {
                window.set_window_cursor_style(CursorStyle::Crosshair);
            } else {
                window.set_cursor_style(CursorStyle::Crosshair, &hitbox);
            }
            let at = move |p: gpui::Point<Pixels>| {
                let unit = |v: Pixels, size: Pixels| if size > px(0.0) { (v / size).clamp(0.0, 1.0) } else { 0.0 };
                [unit(p.x - area.left(), area.size.width), unit(p.y - area.top(), area.size.height)]
            };
            window.on_mouse_event({
                let (state, hitbox) = (state.clone(), hitbox.clone());
                move |e: &MouseDownEvent, phase, window, cx| {
                    if phase.bubble() && e.button == MouseButton::Left && hitbox.is_hovered(window) {
                        state.update(cx, |s, cx| s.drag_start(kind, at(e.position), cx));
                    }
                }
            });
            window.on_mouse_event({
                let (state, hitbox) = (state.clone(), hitbox.clone());
                move |e: &TouchDragEvent, phase, window, cx| {
                    if !phase.bubble() {
                        return;
                    }
                    if e.phase == TouchPhase::Started {
                        if hitbox.is_hovered(window) {
                            // Claims the touch, which would otherwise scroll the page.
                            window.prevent_default();
                            state.update(cx, |s, cx| {
                                window.focus(&s.focus, cx);
                                s.drag_start(kind, at(e.position), cx);
                            });
                        }
                    } else if state.read(cx).dragging == Some(kind) {
                        state.update(cx, |s, cx| {
                            if e.phase != TouchPhase::Cancelled {
                                s.drag_move(at(e.position), cx);
                            }
                            if e.phase != TouchPhase::Moved {
                                s.drag_end(cx);
                            }
                        });
                    }
                }
            });
            // A touch that stops a fling is a pan from its first pixel, so GPUI never offers it as
            // a touch drag. Every step of it is aimed where it began: one aimed here drags here,
            // following the real finger, and none of them, nor the momentum after, scroll the page.
            window.on_mouse_event({
                let (state, hitbox) = (state.clone(), hitbox.clone());
                move |e: &ScrollEvent, phase, window, cx| {
                    if !phase.bubble() || e.source != ScrollSource::Touch || !hitbox.is_hovered(window) {
                        return;
                    }
                    cx.stop_propagation();
                    let step = e.delta.pixel_delta(window.line_height());
                    state.update(cx, |s, cx| {
                        if e.touch_phase == TouchPhase::Started && s.dragging.is_none() {
                            s.finger = e.position;
                            window.focus(&s.focus, cx);
                            s.drag_start(kind, at(e.position), cx);
                        }
                        if s.dragging != Some(kind) {
                            return;
                        }
                        // Steps follow one axis only, so they are a fallback for the finger itself.
                        s.finger = crate::platform::finger().unwrap_or(s.finger + step);
                        s.drag_move(at(s.finger), cx);
                        if matches!(e.touch_phase, TouchPhase::Ended | TouchPhase::Cancelled) {
                            s.drag_end(cx);
                        }
                    });
                }
            });
            // Moves and the release count wherever they land, so a drag can leave the surface. Both
            // ask the state, not this frame: a quick click is over before the next one.
            window.on_mouse_event({
                let state = state.clone();
                move |e: &MouseMoveEvent, phase, _, cx| {
                    if phase.capture() && state.read(cx).dragging == Some(kind) {
                        state.update(cx, |s, cx| match e.pressed_button {
                            Some(MouseButton::Left) => s.drag_move(at(e.position), cx),
                            _ => s.drag_end(cx),
                        });
                    }
                }
            });
            window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                if phase.capture() && e.button == MouseButton::Left && state.read(cx).dragging == Some(kind) {
                    state.update(cx, |s, cx| {
                        s.drag_move(at(e.position), cx);
                        s.drag_end(cx);
                    });
                }
            });
        },
    )
    .size_full()
}

/// `c` fading from nothing to full toward `angle`, or the other way when `out`.
///
/// Every gradient here is one color changing opacity over another. GPUI 0.3 mixes two different
/// colors too dark on the web, but blends opacity exactly, and that gives the same mix.
fn fade(angle: f32, c: gpui::Rgba, out: bool) -> gpui::Background {
    let (from, to) = if out { (c, c.opacity(0.0)) } else { (c.opacity(0.0), c) };
    linear_gradient(angle, linear_color_stop(from, 0.0), linear_color_stop(to, 1.0))
}

fn checker(bounds: Bounds<Pixels>, window: &mut Window) {
    window.paint_quad(fill(bounds, gray(0x1c)));
    window.paint_quad(fill(bounds, gpui::checkerboard(gray(0x3a), 6.0)));
}

fn picker(s: &State, field_h: f32, wide: bool, cx: &Cx) -> Div {
    let Hsv { h, s: sat, v } = s.pick.hsv;
    let picture = s.picture.as_ref().filter(|_| s.show_picture);
    let field = if let Some(p) = picture {
        let (image, w, h) = (p.image.clone(), p.width as f32, p.height as f32);
        named(div(), "picture").child(surface(Surface::Picture, cx, move |b, window| {
            let k = (b.size.width / px(w)).min(b.size.height / px(h));
            let fitted = Bounds::centered_at(b.center(), size(px(w * k), px(h * k)));
            window.paint_image(fitted, fitted, Corners::default(), image, 0, false).ok();
            fitted
        }))
    } else {
        named(div(), "field").child(surface(Surface::Field, cx, move |b, window| {
            // White fading over the hue, then black rising over both: in sRGB that multiplies
            // out to exactly HSV, so what is under the pointer is what gets picked.
            window.paint_quad(fill(b, paint(Hsv { h, s: 1.0, v: 1.0 }.rgb())));
            window.paint_quad(fill(b, fade(90.0, gray(255), true)));
            window.paint_quad(fill(b, fade(180.0, gray(0), false)));
            let at = b.origin + point(b.size.width * sat, b.size.height * (1.0 - v));
            for (side, width, color) in [(16.0, 3.0, BG), (14.0, 1.0, FG)] {
                let ring = outline(Bounds::centered_at(at, size(px(side), px(side))), color, gpui::BorderStyle::Solid);
                window.paint_quad(ring.border_widths(px(width)));
            }
            b
        }))
    };

    let hue = surface(Surface::Hue, cx, move |b, window| {
        let step = b.size.width / 6.0;
        for i in 0..6 {
            let at = |i: usize| paint(Hsv { h: i as f32 * 60.0, s: 1.0, v: 1.0 }.rgb());
            let part = Bounds::new(b.origin + point(step * i as f32, px(0.0)), size(step, b.size.height));
            window.paint_quad(fill(part, at(i + 1)));
            window.paint_quad(fill(part, fade(90.0, at(i), true)));
        }
        thumb(b, h / 360.0, window);
        b
    });
    let (alpha, solid) = (s.pick.alpha, s.color().with_alpha(1.0));
    let opacity = surface(Surface::Alpha, cx, move |b, window| {
        checker(b, window);
        window.paint_quad(fill(b, fade(90.0, paint(solid), false)));
        thumb(b, alpha, window);
        b
    });

    col()
        .gap(px(16.0))
        .child(frame(field.w_full().h(px(field_h))))
        .when(s.picture.is_some(), |c| {
            c.child(
                row()
                    .justify_between()
                    .child(
                        row()
                            .child(button("show-picture", "image", s.show_picture).on_click(press(cx, |s, _, cx| s.show(true, cx))))
                            .child(button("show-field", "field", !s.show_picture).on_click(press(cx, |s, _, cx| s.show(false, cx)))),
                    )
                    .child(action("close image", cx, |s, cx| s.close_image(cx)).mr(px(-8.0))),
            )
        })
        .child(slider("hue", format!("{h:.0}"), hue, cx, |p, by| p.hsv.h = (p.hsv.h + by).clamp(0.0, 360.0)))
        .child(slider("alpha", format!("{:.0}%", alpha * 100.0), opacity, cx, |p, by| {
            p.alpha = ((p.alpha * 100.0 + by).round() / 100.0).clamp(0.0, 1.0);
        }))
        .child(saved(s, wide, cx))
}

fn slider(
    name: &'static str,
    value: String,
    strip: impl IntoElement,
    cx: &Cx,
    step: fn(&mut Pick, f32),
) -> Div {
    let keys = cx.listener(move |s, e: &KeyDownEvent, _, cx| {
        let by = match e.keystroke.key.as_str() {
            "left" | "down" => -1.0,
            "right" | "up" => 1.0,
            _ => return,
        };
        let by = if e.keystroke.modifiers.shift { by * 10.0 } else { by };
        s.nudge(e.is_held, |p| step(p, by), cx);
        cx.stop_propagation();
    });
    row()
        .gap(px(12.0))
        .child(div().w(px(40.0)).flex_none().text_color(DIM).child(name))
        .child(
            // Reached by tab only: after a drag the arrows go back to the field.
            named(div(), name)
                .flex_1()
                .h(px(16.0))
                .tab_index(0)
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .on_key_down(keys)
                .focus_visible(|d| d.shadow(vec![gpui::BoxShadow {
                    color: DIM.into(),
                    offset: point(px(0.0), px(0.0)),
                    blur_radius: px(0.0),
                    spread_radius: px(2.0),
                    inset: false,
                }]))
                .child(strip),
        )
        .child(div().w(px(32.0)).flex_none().child(value))
}

fn thumb(strip: Bounds<Pixels>, at: f32, window: &mut Window) {
    let at = point(strip.left() + strip.size.width * at, strip.center().y);
    let b = Bounds::centered_at(at, size(px(8.0), px(24.0)));
    window.paint_quad(fill(b, BG));
    window.paint_quad(outline(b, FG, gpui::BorderStyle::Solid));
}

fn saved(s: &State, wide: bool, cx: &Cx) -> Div {
    let tiles = s.saved.iter().enumerate().map(|(i, &c)| {
        named(div(), format!("saved-{i}"))
            .size(px(26.0))
            .tab_index(0)
            .cursor_pointer()
            .bg(paint(c))
            .border_1()
            .border_color(LINE)
            .hover(|d| d.border_color(FG))
            .focus_visible(|d| d.border_color(FG))
            .on_click(press(cx, move |s, shift, cx| if shift { s.forget(i, cx) } else { s.pick(c, cx) }))
            .on_mouse_down(MouseButton::Right, cx.listener(move |s, _, _, cx| s.forget(i, cx)))
    });
    row()
        .min_h(px(26.0))
        .gap(px(12.0))
        .child(div().w(px(40.0)).flex_none().text_color(DIM).child("saved"))
        .child(row().flex_1().min_w_0().flex_wrap().gap(px(4.0)).children(tiles).when(s.saved.is_empty(), |r| {
            r.child(if wide {
                row().gap(px(6.0)).text_color(DIM).child(cap("s", false)).child("to keep a color")
            } else {
                div().text_color(DIM).child("none yet")
            })
        }))
        .child(
            row()
                .flex_none()
                .mr(px(-8.0))
                .child(action("save", cx, |s, cx| s.save(cx)))
                .when(!s.saved.is_empty(), |r| r.child(action("clear", cx, |s, cx| s.forget_all(cx)))),
        )
}

fn readout(s: &State, cx: &Cx) -> Div {
    let c = s.color();
    let swatch = canvas(
        |_, _, _| (),
        move |b, (), window, _| {
            if c.a < 1.0 {
                checker(b, window);
            }
            window.paint_quad(fill(b, paint(c)));
        },
    );
    let formats = color::FORMATS.map(|kind| {
        let value: SharedString = color::format(c, kind).into();
        named(row(), format!("copy-{kind}"))
            .h(px(22.0))
            .mx(px(-8.0))
            .px(px(8.0))
            .gap(px(12.0))
            .tab_index(0)
            .cursor_pointer()
            .hover(|d| d.bg(LINE))
            .focus_visible(|d| d.bg(LINE))
            .child(div().w(px(44.0)).flex_none().text_color(DIM).child(kind))
            .child(div().flex_1().min_w_0().truncate().child(value.clone()))
            .on_click(press(cx, move |s, _, cx| s.copy(&value, kind.into(), cx)))
    });
    let opaque = c.with_alpha(1.0);
    col()
        .gap(px(16.0))
        .child(frame(swatch.w_full().h(px(80.0))))
        .child(s.input.clone())
        .child(col().children(formats))
        .child(
            row()
                .gap(px(8.0))
                .child(div().w(px(60.0)).flex_none().text_color(DIM).child("contrast"))
                .child(contrast(opaque, Rgba::new(255, 255, 255)))
                .child(contrast(opaque, Rgba::new(0, 0, 0))),
        )
}

/// The color as text on `under`, its WCAG ratio and the level that ratio passes. Only the sample
/// wears the color, so the verdict reads even when it is a bad one.
fn contrast(c: Rgba, under: Rgba) -> Div {
    let ratio = c.contrast(under);
    let level = match ratio {
        r if r >= 7.0 => "aaa",
        r if r >= 4.5 => "aa",
        r if r >= 3.0 => "large",
        _ => "fail",
    };
    row()
        .flex_1()
        .h(px(34.0))
        .px(px(8.0))
        .justify_between()
        .bg(paint(under))
        .border_1()
        .border_color(LINE)
        .text_color(ink(under))
        .child(div().text_color(paint(c)).child("text"))
        // Floor, so 4.49 never reads as a passing 4.5.
        .child(format!("{:.1} {level}", (ratio * 10.0).floor() / 10.0))
}

fn palette(s: &State, wide: bool, h: f32, cx: &Cx) -> Div {
    let image = s.picture.is_some().then_some(Harmony::Image);
    let tabs = Harmony::COMPUTED.into_iter().chain(image).map(|h| {
        button(format!("harmony-{}", h.name()), h.name(), s.harmony == h)
            .on_click(press(cx, move |s, _, cx| s.set_harmony(h, cx)))
    });
    let exports = Export::ALL.map(|e| {
        button(format!("export-{}", e.name()), e.name(), false).on_click(press(cx, move |s, _, cx| {
            s.export = e;
            s.copy_palette(cx);
        }))
    });
    col()
        .gap(px(12.0))
        .child(
            row()
                .flex_wrap()
                .gap(px(8.0))
                .justify_between()
                .child(row().flex_wrap().children(tabs))
                .child(row().mr(px(-8.0)).child(div().text_color(DIM).child("copy")).children(exports)),
        )
        .child(ramps(s, wide, h, cx))
}

fn ramps(s: &State, wide: bool, h: f32, cx: &Cx) -> Div {
    let count = s.ramps.iter().map(|r| r.colors.len()).max().unwrap_or(0);
    let grid = || div().w_full().grid().grid_cols(count as u16);
    let image = s.harmony == Harmony::Image;
    let step = move |i: usize| if image { SharedString::from((i + 1).to_string()) } else { STEPS[i].into() };
    let rows = s.ramps.iter().map(|r| {
        grid().flex_1().min_h_0().children(r.colors.iter().enumerate().map(|(i, &c)| -> AnyElement {
            let on = ink(c);
            named(col(), format!("{}-{}", r.name, step(i)))
                .relative()
                .h_full()
                .min_w_0()
                .justify_end()
                .px(px(7.0))
                .py(px(4.0))
                .tab_index(0)
                .cursor_pointer()
                .bg(paint(c))
                .border_1()
                .border_color(paint(c))
                .text_color(on)
                .hover(|d| d.border_color(on))
                .focus_visible(|d| d.border_color(on))
                .when(wide, |d| d.child(c.hex()))
                .when(r.base == Some(i), |d| {
                    d.child(div().absolute().top(px(6.0)).right(px(6.0)).size(px(6.0)).bg(on))
                })
                .on_click(press(cx, move |s, shift, cx| if shift { s.pick(c, cx) } else { s.copy_color(c, cx) }))
                .on_mouse_down(MouseButton::Right, cx.listener(move |s, _, _, cx| s.pick(c, cx)))
                .into_any_element()
        }))
    });
    let heads = (0..count).map(|i| div().when(wide, |d| d.pl(px(8.0))).child(step(i)));
    col()
        .gap(px(8.0))
        .child(grid().text_color(DIM).children(heads))
        .child(frame(col().w_full().h(px(h)).children(rows)))
}

/// A keycap, inverted for a moment when its key is pressed.
fn cap(label: &'static str, lit: bool) -> Div {
    let (back, edge, text) = if lit { (FG, FG, BG) } else { (CLEAR, SELECT, FG) };
    row()
        .flex_none()
        .justify_center()
        .h(px(22.0))
        .min_w(px(22.0))
        .px(px(5.0))
        .border_1()
        .border_b_2()
        .border_color(edge)
        .bg(back)
        .text_color(text)
        .child(label)
}

/// Keycaps and what they do; a press does it too.
fn keys<const N: usize>(
    s: &State,
    caps: [&'static str; N],
    name: &'static str,
    cx: &Cx,
    f: impl Fn(&mut State, &mut Cx) + 'static,
) -> Stateful<Div> {
    let lit = s.pressed.as_deref() == Some(caps[N - 1]);
    named(row(), format!("key-{}", caps[N - 1]))
        .flex_none()
        .gap(px(3.0))
        .cursor_pointer()
        .text_color(DIM)
        .hover(|d| d.text_color(FG))
        .children(caps.map(|label| cap(label, lit)))
        .when(!name.is_empty(), |d| d.child(div().pl(px(3.0)).child(name)))
        .on_click(press(cx, move |s, _, cx| f(s, cx)))
}

fn footer(s: &State, w: f32, wide: bool, cx: &Cx) -> Div {
    let status: Option<SharedString> =
        if s.dropping { Some("drop to open the image".into()) } else { s.status.clone() };
    let nudge = |label, ds, dv| keys(s, [label], "", cx, move |s, cx| s.step(ds, dv, false, cx));
    let command = s.command;
    let strip = row()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .gap(px(16.0))
        .child(keys(s, ["space"], "random", cx, |s, cx| s.random(cx)))
        .child(keys(s, ["c"], "copy", cx, |s, cx| s.copy_color(s.color(), cx)))
        .child(keys(s, ["s"], "save", cx, |s, cx| s.save(cx)))
        .child(keys(s, ["p"], "palette", cx, |s, cx| s.copy_palette(cx)))
        .child(
            row()
                .flex_none()
                .gap(px(3.0))
                .text_color(DIM)
                .child(nudge("←", -0.01, 0.0))
                .child(nudge("↑", 0.0, 0.01))
                .child(nudge("↓", 0.0, -0.01))
                .child(nudge("→", 0.01, 0.0))
                .child(div().pl(px(3.0)).child("nudge")),
        )
        .child(keys(s, [command, "z"], "undo", cx, |s, cx| s.undo(cx)))
        .child(keys(s, [command, "v"], "paste", cx, |s, cx| s.paste(cx)))
        .when(w >= 1000.0, |r| {
            let hint = row().flex_none().gap(px(6.0)).text_color(DIM);
            r.child(hint.child(cap("shift", false)).child("click use"))
        });
    row()
        .relative()
        .min_h(px(26.0))
        .justify_between()
        .gap(px(16.0))
        .child(if wide { strip } else { div().flex_1().text_color(DIM).child("tap to copy") })
        .child(
            action("git", cx, |_, cx| cx.open_url("https://github.com/tylerstephencooper/rustpick"))
                .flex_none()
                .mr(px(-8.0)),
        )
        // Over the end of the keys rather than in their place, so they stay put under the pointer.
        .when_some(status, |r, status| {
            r.child(row().absolute().right_0().top_0().h_full().pl(px(16.0)).bg(BG).child(status))
        })
}
