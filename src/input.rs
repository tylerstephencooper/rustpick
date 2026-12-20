//! A one-line text input. GPUI has no such element, only the plumbing for one.

use std::ops::Range;

use gpui::{
    App, Bounds, Context, CursorStyle, ElementInputHandler, EntityInputHandler,
    EventEmitter, FocusHandle, Focusable, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, Pixels, Point, Render, ShapedLine, SharedString, Subscription, TextAlign,
    TextRun, UTF16Selection, UnderlineStyle, Window, canvas, div, fill, point, prelude::*, px, size,
};

use crate::platform;
use crate::ui::{DIM, FG, SELECT};

pub enum InputEvent {
    Edited,
    Submitted,
    Left,
}

pub struct Input {
    pub text: String,
    pub bad: bool,
    placeholder: SharedString,
    focus: FocusHandle,
    /// Bytes of `text`; the caret is at `end`, or at `start` when `reversed`.
    selected: Range<usize>,
    reversed: bool,
    /// What an IME is still composing.
    marked: Option<Range<usize>>,
    selecting: bool,
    /// The line as last painted, for hit testing.
    line: Option<(ShapedLine, Bounds<Pixels>)>,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<InputEvent> for Input {}

impl Focusable for Input {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Input {
    pub fn new(placeholder: &'static str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        let subscriptions = [
            cx.on_focus(&focus, window, |s, window, cx| s.select(0..s.text.len(), window, cx)),
            cx.on_blur(&focus, window, |s, window, cx| {
                s.select(0..0, window, cx);
                cx.emit(InputEvent::Left);
            }),
        ];
        Input {
            text: String::new(),
            bad: false,
            placeholder: placeholder.into(),
            focus,
            selected: 0..0,
            reversed: false,
            marked: None,
            selecting: false,
            line: None,
            _subscriptions: subscriptions,
        }
    }

    /// Replaces the text without reporting an edit.
    pub fn set(&mut self, text: String, cx: &mut Context<Self>) {
        self.bad = false;
        if self.text != text {
            self.selected = text.len()..text.len();
            self.reversed = false;
            self.marked = None;
            self.text = text;
        }
        cx.notify();
    }

    fn caret(&self) -> usize {
        if self.reversed { self.selected.start } else { self.selected.end }
    }

    fn select(&mut self, range: Range<usize>, window: &Window, cx: &mut Context<Self>) {
        self.selected = range;
        self.reversed = false;
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }

    /// Moves the caret to `to`, dragging the selection along when `extend`.
    fn move_to(&mut self, to: usize, extend: bool, window: &Window, cx: &mut Context<Self>) {
        let anchor = match (extend, self.reversed) {
            (false, _) => to,
            (true, true) => self.selected.end,
            (true, false) => self.selected.start,
        };
        self.select(anchor.min(to)..anchor.max(to), window, cx);
        self.reversed = to < anchor;
    }

    fn before(&self, at: usize) -> usize {
        self.text[..at].char_indices().next_back().map_or(0, |(i, _)| i)
    }

    fn after(&self, at: usize) -> usize {
        self.text[at..].chars().next().map_or(at, |c| at + c.len_utf8())
    }

    fn index_at(&self, p: Point<Pixels>) -> usize {
        self.line.as_ref().map_or(0, |(line, bounds)| {
            line.closest_index_for_x(p.x - bounds.left()).min(self.text.len())
        })
    }

    fn key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let m = e.keystroke.modifiers;
        let command = m.platform || m.control;
        if command && m.alt {
            return; // AltGr types characters.
        }
        // Word moves go to the ends too: a color is hardly more than a word.
        let far = command || m.alt;
        let (caret, end, held) = (self.caret(), self.text.len(), self.selected.clone());
        match e.keystroke.key.as_str() {
            "left" if !held.is_empty() && !m.shift && !far => self.move_to(held.start, false, window, cx),
            "right" if !held.is_empty() && !m.shift && !far => self.move_to(held.end, false, window, cx),
            "left" => self.move_to(if far { 0 } else { self.before(caret) }, m.shift, window, cx),
            "right" => self.move_to(if far { end } else { self.after(caret) }, m.shift, window, cx),
            "home" | "up" => self.move_to(0, m.shift, window, cx),
            "end" | "down" => self.move_to(end, m.shift, window, cx),
            "a" if command => self.select(0..end, window, cx),
            "backspace" | "delete" => {
                if held.is_empty() {
                    self.selected = match (e.keystroke.key.as_str(), far) {
                        ("backspace", true) => 0..caret,
                        ("backspace", false) => self.before(caret)..caret,
                        (_, true) => caret..end,
                        (_, false) => caret..self.after(caret),
                    };
                }
                self.replace_text_in_range(None, "", window, cx);
            }
            "c" | "x" if command => {
                if !held.is_empty() {
                    cx.foreground_executor().spawn(platform::copy(&self.text[held])).detach();
                    if e.keystroke.key == "x" {
                        self.replace_text_in_range(None, "", window, cx);
                    }
                }
            }
            "enter" => cx.emit(InputEvent::Submitted),
            // Everything else types, pastes, or belongs to the app or the browser.
            _ => return,
        }
        cx.stop_propagation();
    }

    fn mouse_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.request_virtual_keyboard();
        // The press that focuses selects everything instead of placing the caret.
        if self.focus.is_focused(window) {
            self.selecting = true;
            self.move_to(self.index_at(e.position), e.modifiers.shift, window, cx);
        } else {
            window.focus(&self.focus, cx);
        }
        cx.stop_propagation();
        window.prevent_default();
    }

    fn mouse_move(&mut self, e: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.selecting {
            self.move_to(self.index_at(e.position), true, window, cx);
        }
    }

    // IMEs count in UTF-16.

    fn to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        let at = |i: usize| self.text[..i].encode_utf16().count();
        at(range.start)..at(range.end)
    }

    fn to_bytes(&self, range: &Range<usize>) -> Range<usize> {
        let at = |target: usize| {
            let mut units = 0;
            for (i, c) in self.text.char_indices() {
                if units >= target {
                    return i;
                }
                units += c.len_utf16();
            }
            self.text.len()
        };
        at(range.start)..at(range.end)
    }

    /// Puts `text` over `range`, or what is being composed, or the selection.
    fn splice(&mut self, range: Option<Range<usize>>, text: &str) -> Range<usize> {
        let over = range.map(|r| self.to_bytes(&r)).or(self.marked.take()).unwrap_or(self.selected.clone());
        let text = text.replace(['\n', '\r'], " ");
        self.text.replace_range(over.clone(), &text);
        let new = over.start..over.start + text.len();
        self.selected = new.end..new.end;
        self.reversed = false;
        self.marked = None;
        new
    }

    fn edited(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.notify_text_input_changed(&self.focus);
        cx.emit(InputEvent::Edited);
        cx.notify();
    }
}

impl EntityInputHandler for Input {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.to_bytes(&range);
        *actual = Some(self.to_utf16(&range));
        Some(self.text[range].to_string())
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        Some(UTF16Selection { range: self.to_utf16(&self.selected), reversed: self.reversed })
    }

    fn set_selected_text_range(&mut self, range: Range<usize>, window: &mut Window, cx: &mut Context<Self>) {
        self.select(self.to_bytes(&range), window, cx);
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.text.encode_utf16().count())
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|r| self.to_utf16(r))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.splice(range, text);
        self.edited(window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let new = self.splice(range, text);
        if let Some(selected) = selected {
            let start = self.to_utf16(&(0..new.start)).end;
            let range = self.to_bytes(&(start + selected.start..start + selected.end));
            self.selected = range.start.min(new.end)..range.end.min(new.end);
        }
        self.marked = (!new.is_empty()).then_some(new);
        self.edited(window, cx);
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let (line, _) = self.line.as_ref()?;
        let range = self.to_bytes(&range);
        Some(Bounds::from_corners(
            point(bounds.left() + line.x_for_index(range.start), bounds.top()),
            point(bounds.left() + line.x_for_index(range.end), bounds.bottom()),
        ))
    }

    fn character_index_for_point(&mut self, p: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.to_utf16(&(0..self.index_at(p))).end)
    }
}

impl Render for Input {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let line = canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| {
                let focus = this.read(cx).focus.clone();
                window.handle_input(&focus, ElementInputHandler::new(bounds, this.clone()), cx);
                let s = this.read(cx);
                let empty = s.text.is_empty();
                let text = if empty { s.placeholder.clone() } else { s.text.clone().into() };
                let style = window.text_style();
                let run = |range: Range<usize>, underline: bool| TextRun {
                    len: range.len(),
                    font: style.font(),
                    color: if empty || s.bad { DIM.into() } else { FG.into() },
                    background_color: None,
                    underline: underline.then(|| UnderlineStyle { thickness: px(1.0), ..Default::default() }),
                    strikethrough: None,
                };
                let marked = s.marked.clone().unwrap_or(0..0);
                let mut runs = vec![run(0..marked.start, false), run(marked.clone(), true), run(marked.end..text.len(), false)];
                runs.retain(|r| r.len > 0);
                let font_size = style.font_size.to_pixels(window.rem_size());
                let line = window.text_system().shape_line(text, font_size, &runs, None);

                if focus.is_focused(window) {
                    let x = |i: usize| bounds.left() + line.x_for_index(i);
                    let (left, right) = (x(s.selected.start), x(s.selected.end));
                    let (width, color) = if left == right { (px(2.0), FG) } else { (right - left, SELECT) };
                    let mark = Bounds::new(point(left, bounds.top()), size(width, bounds.size.height));
                    window.paint_quad(fill(mark, color));
                }
                line.paint(bounds.origin, window.line_height(), TextAlign::Left, None, window, cx).ok();
                this.update(cx, |s, _| s.line = Some((line, bounds)));
            },
        );
        div()
            .id("input")
            .debug_selector(|| "input".into())
            .w_full()
            .h(px(34.0))
            .text_size(px(28.0))
            .line_height(px(34.0))
            .overflow_hidden()
            .track_focus(&self.focus)
            .cursor(CursorStyle::IBeam)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(|s, _, _, _| s.selecting = false))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|s, _, _, _| s.selecting = false))
            .child(line.size_full())
    }
}
