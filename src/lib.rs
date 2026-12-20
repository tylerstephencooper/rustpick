#![forbid(unsafe_op_in_unsafe_fn)]
// Native builds exist for the tests; only the web entry point reaches everything.
#![cfg_attr(not(target_family = "wasm"), allow(dead_code))]

mod color;
mod input;
mod names;
mod palette;
mod platform;
mod state;
#[cfg(test)]
mod tests;
mod ui;

use std::borrow::Cow;

use gpui::App;

/// Terminus cut to the glyphs the app draws: 10 KB of the 2.6 MB Nerd Font.
const FONT: &[u8] = include_bytes!("../assets/fonts/terminus.ttf");
const FAMILY: &str = "Terminess Nerd Font Mono";

fn load_font(cx: &App) {
    cx.text_system().add_fonts(vec![Cow::Borrowed(FONT)]).expect("the bundled font is valid");
}

#[cfg(target_family = "wasm")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    use gpui::{AppContext, WindowOptions};

    thread_local!(static APP: std::cell::OnceCell<gpui::ApplicationHandle> = const { std::cell::OnceCell::new() });

    gpui_platform::web_init();
    let app = gpui_platform::single_threaded_web().run_embedded(|cx| {
        load_font(cx);
        cx.open_window(WindowOptions::default(), |window, cx| {
            let linked = platform::link().and_then(|hash| color::parse(&hash));
            let state = cx.new(|cx| state::State::new(linked, window, cx));
            state.update(cx, |s, cx| s.listen(window, cx));
            platform::ready();
            state
        })
        .detach();
    });
    // Dropping the handle would end the app.
    APP.with(|slot| slot.set(app).ok());
}
