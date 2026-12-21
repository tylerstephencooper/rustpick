//! What GPUI leaves to the browser: storage, the address bar, the eyedropper, picking, dropping
//! and decoding images, and a clipboard that reports back. Native builds only run the tests, so
//! there these do nothing.

use crate::color::{Oklch, Rgba};

pub struct Decoded {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Something that reached the page outside GPUI.
pub enum Event {
    /// A file is being dragged over the page, or no longer is.
    Hover(bool),
    /// An image was dropped or pasted.
    File(File),
    /// Text was pasted.
    Text(String),
    /// The address was edited to this fragment.
    Link(String),
}

#[cfg(target_family = "wasm")]
mod imp {
    use super::{Decoded, Event};
    use js_sys::{Array, Promise, Uint8Array};
    use wasm_bindgen::prelude::*;
    use wasm_bindgen_futures::JsFuture;

    pub type File = JsValue;

    /// Longest side an imported image is scaled down to.
    const MAX_SIDE: u32 = 1400;

    #[wasm_bindgen(module = "/src/platform.js")]
    extern "C" {
        pub fn load(key: &str) -> Option<String>;
        pub fn save(key: &str, value: &str);
        pub fn link() -> Option<String>;
        #[wasm_bindgen(js_name = setLink)]
        pub fn set_link(fragment: &str);
        pub fn ready();
        #[wasm_bindgen(js_name = paste)]
        fn js_paste() -> Promise;
        #[wasm_bindgen(js_name = hasEyedropper)]
        pub fn has_eyedropper() -> bool;
        #[wasm_bindgen(js_name = eyedrop)]
        fn js_eyedrop() -> Promise;
        #[wasm_bindgen(js_name = copy)]
        fn js_copy(text: &str) -> Promise;
        #[wasm_bindgen(js_name = choose)]
        fn js_choose() -> Promise;
        #[wasm_bindgen(js_name = rasterize)]
        fn js_rasterize(file: &JsValue, max: u32) -> Promise;
        #[wasm_bindgen(js_name = touch)]
        fn js_touch() -> Option<Vec<f64>>;
        #[wasm_bindgen(js_name = watch)]
        fn js_watch(f: &Closure<dyn FnMut(String, JsValue) -> bool>);
    }

    // These call into JS before returning their future: the browser only allows them while it
    // is still handling the press.

    pub fn eyedrop() -> impl Future<Output = Option<String>> {
        let answer = JsFuture::from(js_eyedrop());
        async { answer.await.ok()?.as_string() }
    }

    pub fn copy(text: &str) -> impl Future<Output = bool> + use<> {
        let answer = JsFuture::from(js_copy(text));
        async { answer.await.is_ok_and(|ok| ok.is_truthy()) }
    }

    pub fn paste() -> impl Future<Output = Option<String>> {
        let answer = JsFuture::from(js_paste());
        async { answer.await.ok()?.as_string() }
    }

    pub fn choose() -> impl Future<Output = Option<File>> {
        let answer = JsFuture::from(js_choose());
        async { answer.await.ok().filter(|file| !file.is_null()) }
    }

    pub async fn decode(file: File) -> Option<Decoded> {
        let parts: Array = JsFuture::from(js_rasterize(&file, MAX_SIDE)).await.ok()?.dyn_into().ok()?;
        Some(Decoded {
            width: parts.get(0).as_f64()? as u32,
            height: parts.get(1).as_f64()? as u32,
            rgba: parts.get(2).dyn_into::<Uint8Array>().ok()?.to_vec(),
        })
    }

    /// Calls `f` for the life of the page. It returns whether it took the event.
    pub fn watch(mut f: impl FnMut(Event) -> bool + 'static) {
        let closure = Closure::new(move |kind: String, value: JsValue| {
            f(match kind.as_str() {
                "hover" => Event::Hover(value.is_truthy()),
                "file" => Event::File(value),
                "text" => Event::Text(value.as_string().unwrap_or_default()),
                _ => Event::Link(value.as_string().unwrap_or_default()),
            })
        });
        js_watch(&closure);
        closure.forget();
    }

    /// Where the primary finger last touched the page.
    pub fn finger() -> Option<gpui::Point<gpui::Pixels>> {
        let at = js_touch()?;
        Some(gpui::point(gpui::px(at[0] as f32), gpui::px(at[1] as f32)))
    }

    pub fn random() -> f32 {
        js_sys::Math::random() as f32
    }
}

#[cfg(not(target_family = "wasm"))]
mod imp {
    use super::{Decoded, Event};

    pub type File = ();

    pub fn load(_: &str) -> Option<String> {
        None
    }
    pub fn save(_: &str, _: &str) {}
    pub fn set_link(_: &str) {}
    pub fn has_eyedropper() -> bool {
        false
    }
    pub async fn eyedrop() -> Option<String> {
        None
    }
    pub async fn paste() -> Option<String> {
        None
    }
    pub fn copy(_: &str) -> impl Future<Output = bool> + use<> {
        std::future::ready(true)
    }
    pub async fn choose() -> Option<File> {
        None
    }
    pub async fn decode((): File) -> Option<Decoded> {
        None
    }
    pub fn watch(_: impl FnMut(Event) -> bool + 'static) {}
    pub fn finger() -> Option<gpui::Point<gpui::Pixels>> {
        None
    }

    pub fn random() -> f32 {
        use std::hash::{BuildHasher, RandomState};
        (RandomState::new().hash_one(0) >> 40) as f32 / (1u64 << 24) as f32
    }
}

pub use imp::*;

/// A pleasant random color: mid lightness, real chroma, any hue.
pub fn random_color() -> Rgba {
    Oklch { l: 0.5 + 0.32 * random(), c: 0.07 + 0.14 * random(), h: 360.0 * random() }.rgb()
}
