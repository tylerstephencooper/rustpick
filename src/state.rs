//! App state and everything that changes it.

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AppContext, Context, Entity, FocusHandle, Focusable, KeyDownEvent, OperatingSystem, RenderImage, SharedString,
    Subscription, Window,
};

use crate::color::{self, Hsv, Rgba};
use crate::input::{Input, InputEvent};
use crate::palette::{self, Export, Harmony, Ramp};
use crate::platform::{self, Decoded, Event, File};

const SAVED_KEY: &str = "rustpick.saved";
const MAX_SAVED: usize = 24;
const MAX_UNDO: usize = 200;

/// What undo restores.
#[derive(Clone, Copy, PartialEq)]
pub struct Pick {
    pub hsv: Hsv,
    pub alpha: f32,
}

pub struct Picture {
    pub image: Arc<RenderImage>,
    pub width: u32,
    pub height: u32,
    rgba: Vec<u8>,
    pub swatches: Vec<Rgba>,
}

/// What a drag picks from.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Surface {
    Field,
    Picture,
    Hue,
    Alpha,
}

pub struct State {
    /// The page itself, focused whenever no control is.
    pub focus: FocusHandle,
    pub pick: Pick,
    pub input: Entity<Input>,
    pub dragging: Option<Surface>,
    /// Where the finger is in a drag that GPUI reports as a pan: one that began by stopping a
    /// fling, which comes as scroll steps instead of a touch drag.
    pub finger: gpui::Point<gpui::Pixels>,
    pub harmony: Harmony,
    pub ramps: Vec<Ramp>,
    pub export: Export,
    pub saved: Vec<Rgba>,
    pub picture: Option<Picture>,
    pub show_picture: bool,
    pub dropping: bool,
    pub eyedropper: bool,
    pub status: Option<SharedString>,
    /// Counts status lines, so an old one's timer can't clear a newer one.
    status_rev: usize,
    /// The key just pressed, as its keycap reads.
    pub pressed: Option<SharedString>,
    pressed_rev: usize,
    /// What the command key is called here.
    pub command: &'static str,
    undo: Vec<Pick>,
    redo: Vec<Pick>,
    _input: Subscription,
}

impl State {
    pub fn new(start: Option<Rgba>, window: &mut Window, cx: &mut Context<Self>) -> State {
        let start = start.unwrap_or(Rgba::new(0x95, 0x98, 0xfd));
        let saved = platform::load(SAVED_KEY).unwrap_or_default();
        let input = cx.new(|cx| Input::new("any color", window, cx));
        let subscription = cx.subscribe(&input, |s: &mut Self, _, event, cx| match event {
            InputEvent::Edited => s.typed(cx),
            InputEvent::Submitted if s.input.read(cx).bad => s.say("not a color", cx),
            InputEvent::Submitted | InputEvent::Left => s.sync_input(cx),
        });
        let apple = matches!(cx.platform_info().os, OperatingSystem::Mac | OperatingSystem::Ios);
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let mut s = State {
            focus,
            pick: Pick { hsv: Hsv { h: 0.0, s: 0.0, v: 0.0 }.moved_to(start), alpha: start.a },
            input,
            dragging: None,
            finger: gpui::Point::default(),
            harmony: Harmony::Shades,
            ramps: Vec::new(),
            export: Export::Css,
            saved: saved.split_whitespace().filter_map(color::parse).take(MAX_SAVED).collect(),
            picture: None,
            show_picture: false,
            dropping: false,
            eyedropper: platform::has_eyedropper(),
            status: None,
            status_rev: 0,
            pressed: None,
            pressed_rev: 0,
            command: if apple { "cmd" } else { "ctrl" },
            undo: Vec::new(),
            redo: Vec::new(),
            _input: subscription,
        };
        s.refresh(cx);
        s.sync_input(cx);
        s
    }

    /// Takes drops, pastes and edits of the address for as long as the page lives.
    pub fn listen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        let mut cx = window.to_async(cx);
        platform::watch(move |event| {
            this.update_in(&mut cx, |s, window, cx| s.received(event, window, cx)).unwrap_or(false)
        });
    }

    fn received(&mut self, event: Event, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match event {
            Event::Hover(over) => {
                self.dropping = over;
                cx.notify();
            }
            Event::File(file) => self.open_file(file, cx),
            Event::Text(_) if self.input.focus_handle(cx).is_focused(window) => return false,
            Event::Text(text) => self.pasted(&text, cx),
            Event::Link(fragment) => {
                if let Some(c) = color::parse(&fragment) {
                    self.pick(c, cx);
                }
            }
        }
        true
    }

    pub fn color(&self) -> Rgba {
        self.pick.hsv.rgb().with_alpha(self.pick.alpha)
    }

    /// Rebuilds what is derived from the color.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.harmony != Harmony::Image {
            self.ramps = palette::build(self.color(), self.harmony);
        } else if let Some(p) = &self.picture {
            self.ramps = vec![Ramp { name: "image", colors: p.swatches.clone(), base: None }];
        }
        cx.notify();
    }

    fn sync_input(&mut self, cx: &mut Context<Self>) {
        let text = self.color().hex_alpha();
        self.input.update(cx, |input, cx| input.set(text, cx));
    }

    /// Remembers the color before a change. One call per gesture, not per event.
    fn checkpoint(&mut self) {
        if self.undo.last() != Some(&self.pick) {
            if self.undo.len() == MAX_UNDO {
                self.undo.remove(0);
            }
            self.undo.push(self.pick);
        }
        self.redo.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Moves the color mid-gesture. [`Self::commit`] follows when the gesture ends.
    fn set(&mut self, hsv: Hsv, alpha: f32, cx: &mut Context<Self>) {
        self.pick = Pick { hsv, alpha };
        self.refresh(cx);
        self.sync_input(cx);
    }

    /// Puts the settled color in the URL, so the address bar is always a share link.
    fn commit(&self) {
        platform::set_link(&self.color().hex_alpha());
    }

    pub fn pick(&mut self, c: Rgba, cx: &mut Context<Self>) {
        self.checkpoint();
        self.set(self.pick.hsv.moved_to(c), c.a, cx);
        self.commit();
    }

    pub fn undo(&mut self, cx: &mut Context<Self>) {
        if let Some(to) = self.undo.pop() {
            self.redo.push(self.pick);
            self.set(to.hsv, to.alpha, cx);
            self.commit();
        }
    }

    pub fn redo(&mut self, cx: &mut Context<Self>) {
        if let Some(to) = self.redo.pop() {
            self.undo.push(self.pick);
            self.set(to.hsv, to.alpha, cx);
            self.commit();
        }
    }

    /// A drag began, moved or ended at a fraction of `surface`; the whole of it is one undo step.
    pub fn drag_start(&mut self, surface: Surface, at: [f32; 2], cx: &mut Context<Self>) {
        self.checkpoint();
        self.dragging = Some(surface);
        self.drag_move(at, cx);
    }

    pub fn drag_move(&mut self, [x, y]: [f32; 2], cx: &mut Context<Self>) {
        let Pick { hsv, alpha } = self.pick;
        match self.dragging {
            Some(Surface::Field) => self.set(Hsv { s: x, v: 1.0 - y, ..hsv }, alpha, cx),
            Some(Surface::Hue) => self.set(Hsv { h: x * 360.0, ..hsv }, alpha, cx),
            Some(Surface::Alpha) => self.set(hsv, (x * 100.0).round() / 100.0, cx),
            Some(Surface::Picture) => self.sample(x, y, cx),
            None => {}
        }
    }

    pub fn drag_end(&mut self, cx: &mut Context<Self>) {
        self.dragging = None;
        self.commit();
        cx.notify();
    }

    /// Takes the color of one image pixel; transparent ones are ignored.
    fn sample(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        let Some(p) = &self.picture else { return };
        let at = |f: f32, size: u32| ((f * size as f32) as u32).min(size - 1);
        let i = (at(y, p.height) * p.width + at(x, p.width)) as usize * 4;
        if let Some(&[r, g, b, a]) = p.rgba.get(i..i + 4)
            && a > 0
        {
            self.set(self.pick.hsv.moved_to(Rgba::new(r, g, b)), self.pick.alpha, cx);
        }
    }

    /// The text field changed: follow it live once it reads as a color, leaving the text be.
    fn typed(&mut self, cx: &mut Context<Self>) {
        let text = self.input.read(cx).text.clone();
        let parsed = color::parse(&text);
        let bad = parsed.is_none() && !text.trim().is_empty();
        self.input.update(cx, |input, _| input.bad = bad);
        if let Some(c) = parsed {
            self.checkpoint();
            self.pick = Pick { hsv: self.pick.hsv.moved_to(c), alpha: c.a };
            self.refresh(cx);
            self.commit();
        }
    }

    fn pasted(&mut self, text: &str, cx: &mut Context<Self>) {
        match color::parse(text) {
            Some(c) => self.pick(c, cx),
            None => self.say("not a color", cx),
        }
    }

    pub fn say(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.status = Some(text.into());
        self.status_rev += 1;
        let rev = self.status_rev;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(1600)).await;
            this.update(cx, |s, cx| {
                if s.status_rev == rev {
                    s.status = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Copies from a press. The browser may refuse, so the status waits for its answer.
    pub fn copy(&mut self, text: &str, what: String, cx: &mut Context<Self>) {
        let answer = platform::copy(text);
        cx.spawn(async move |this, cx| {
            let ok = answer.await;
            this.update(cx, |s, cx| {
                s.say(if ok { format!("copied {what}") } else { "copy blocked by the browser".into() }, cx);
            })
            .ok();
        })
        .detach();
    }

    pub fn copy_color(&mut self, c: Rgba, cx: &mut Context<Self>) {
        let hex = c.hex_alpha();
        self.copy(&hex, hex.clone(), cx);
    }

    pub fn copy_palette(&mut self, cx: &mut Context<Self>) {
        let text = self.export.write(&self.ramps);
        self.copy(&text, format!("{} as {}", self.harmony.name(), self.export.name()), cx);
    }

    pub fn set_harmony(&mut self, harmony: Harmony, cx: &mut Context<Self>) {
        self.harmony = harmony;
        self.refresh(cx);
    }

    pub fn save(&mut self, cx: &mut Context<Self>) {
        let c = self.color();
        if self.saved.contains(&c) {
            return self.say("already saved", cx);
        }
        if self.saved.len() == MAX_SAVED {
            self.saved.remove(0);
        }
        self.saved.push(c);
        self.store();
        self.say(format!("saved {}", c.hex_alpha()), cx);
    }

    pub fn forget(&mut self, i: usize, cx: &mut Context<Self>) {
        if i < self.saved.len() {
            let c = self.saved.remove(i);
            self.store();
            self.say(format!("removed {}", c.hex_alpha()), cx);
        }
    }

    pub fn forget_all(&mut self, cx: &mut Context<Self>) {
        self.saved.clear();
        self.store();
        self.say("cleared saved colors", cx);
    }

    fn store(&self) {
        let all: Vec<String> = self.saved.iter().map(|c| c.hex_alpha()).collect();
        platform::save(SAVED_KEY, &all.join(" "));
    }

    pub fn random(&mut self, cx: &mut Context<Self>) {
        self.pick(platform::random_color(), cx);
    }

    pub fn eyedrop(&mut self, cx: &mut Context<Self>) {
        if !self.eyedropper {
            return;
        }
        let answer = platform::eyedrop();
        cx.spawn(async move |this, cx| {
            if let Some(c) = answer.await.and_then(|hex| color::parse(&hex)) {
                this.update(cx, |s, cx| s.pick(c, cx)).ok();
            }
        })
        .detach();
    }

    pub fn browse(&mut self, cx: &mut Context<Self>) {
        let answer = platform::choose();
        cx.spawn(async move |this, cx| {
            if let Some(file) = answer.await {
                this.update(cx, |s, cx| s.open_file(file, cx)).ok();
            }
        })
        .detach();
    }

    fn open_file(&mut self, file: File, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let image = platform::decode(file).await;
            this.update(cx, |s, cx| s.open_image(image, cx)).ok();
        })
        .detach();
    }

    pub fn open_image(&mut self, image: Option<Decoded>, cx: &mut Context<Self>) {
        let Some(Decoded { width, height, rgba }) = image else {
            return self.say("could not read that image", cx);
        };
        // GPUI wants BGRA.
        let mut bgra = rgba.clone();
        bgra.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p.swap(0, 2));
        let Some(buffer) = image::RgbaImage::from_raw(width, height, bgra) else { return };
        self.drop_picture(cx);
        self.picture = Some(Picture {
            swatches: palette::extract(&rgba, 11),
            image: Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])),
            width,
            height,
            rgba,
        });
        self.show_picture = true;
        self.set_harmony(Harmony::Image, cx);
    }

    pub fn close_image(&mut self, cx: &mut Context<Self>) {
        self.drop_picture(cx);
        self.show_picture = false;
        if self.harmony == Harmony::Image {
            self.harmony = Harmony::Shades;
        }
        self.refresh(cx);
    }

    /// Switches the drag surface between the open image and the color field.
    pub fn show(&mut self, picture: bool, cx: &mut Context<Self>) {
        self.show_picture = picture;
        cx.notify();
    }

    /// Frees the texture as well, which GPUI keeps until told.
    fn drop_picture(&mut self, cx: &mut Context<Self>) {
        if let Some(p) = self.picture.take() {
            cx.drop_image(p.image, None);
        }
    }

    /// Steps the color by key. A held key is one undo step, and one address change.
    pub fn nudge(&mut self, held: bool, to: impl FnOnce(&mut Pick), cx: &mut Context<Self>) {
        if !held {
            self.checkpoint();
        }
        let mut pick = self.pick;
        to(&mut pick);
        self.set(pick.hsv, pick.alpha, cx);
        if !held {
            self.commit();
        }
    }

    /// One arrow key's worth of saturation or value.
    pub fn step(&mut self, ds: f32, dv: f32, held: bool, cx: &mut Context<Self>) {
        let to = |p: &mut Pick| {
            p.hsv.s = (p.hsv.s + ds).clamp(0.0, 1.0);
            p.hsv.v = (p.hsv.v + dv).clamp(0.0, 1.0);
        };
        self.nudge(held, to, cx);
    }

    /// Pastes from a button; the key arrives through [`Self::received`].
    pub fn paste(&mut self, cx: &mut Context<Self>) {
        let answer = platform::paste();
        cx.spawn(async move |this, cx| {
            let text = answer.await;
            this.update(cx, |s, cx| match text {
                Some(text) => s.pasted(&text, cx),
                None => s.say("paste blocked by the browser", cx),
            })
            .ok();
        })
        .detach();
    }

    /// Lights the keycap for `key` briefly. Not until the key is released: the browser never
    /// reports that for keys pressed with cmd, or when a dialog takes over.
    fn light(&mut self, key: &str, cx: &mut Context<Self>) {
        let cap = match key {
            "left" => "←",
            "up" => "↑",
            "down" => "↓",
            "right" => "→",
            key => key,
        };
        self.pressed = Some(cap.to_string().into());
        self.pressed_rev += 1;
        let rev = self.pressed_rev;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(140)).await;
            this.update(cx, |s, cx| {
                if s.pressed_rev == rev {
                    s.pressed = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Keys no control took for itself.
    pub fn key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (key, m) = (e.keystroke.key.as_str(), e.keystroke.modifiers);
        let typing = self.input.focus_handle(cx).is_focused(window);
        if (m.platform || m.control) && key == "z" {
            if m.shift { self.redo(cx) } else { self.undo(cx) }
            self.light(key, cx);
            return cx.stop_propagation();
        }
        if m.platform || m.control || m.alt {
            return;
        }
        let step = if m.shift { 0.1 } else { 0.01 };
        match key {
            "tab" if m.shift => window.focus_prev(cx),
            "tab" => window.focus_next(cx),
            "escape" => window.focus(&self.focus, cx),
            _ if typing => return,
            "left" => self.step(-step, 0.0, e.is_held, cx),
            "right" => self.step(step, 0.0, e.is_held, cx),
            "up" => self.step(0.0, step, e.is_held, cx),
            "down" => self.step(0.0, -step, e.is_held, cx),
            // On a control reached by tab, space and enter press it.
            "space" if !self.focus.is_focused(window) => return,
            "space" | "r" => self.random(cx),
            "c" => self.copy_color(self.color(), cx),
            "s" => self.save(cx),
            "i" => self.browse(cx),
            "e" => self.eyedrop(cx),
            "p" => self.copy_palette(cx),
            n => {
                let i = n.parse::<usize>().ok().and_then(|n| n.checked_sub(1));
                let Some(h) = i.and_then(|i| Harmony::COMPUTED.get(i)) else { return };
                self.set_harmony(*h, cx);
            }
        }
        self.light(key, cx);
        cx.stop_propagation();
    }
}
