//! rust-ui's hooks, as far as the page uses them: copy to the clipboard and
//! locking the body's scroll while an overlay is open.

use leptos::prelude::*;
use wasm_bindgen::{JsCast, JsValue};

/// Copies `text` (`use_copy_clipboard`). Uses the asynchronous clipboard API through
/// `Reflect`, so it works whatever web-sys features are enabled; a page opened from a file
/// is a secure context, so the API is there.
pub fn copy_text(text: &str) -> bool {
    let Some(w) = web_sys::window() else {
        return false;
    };
    let nav: JsValue = w.navigator().into();
    let Ok(clip) = js_sys::Reflect::get(&nav, &"clipboard".into()) else {
        return false;
    };
    if clip.is_undefined() {
        return false;
    }
    let Ok(f) = js_sys::Reflect::get(&clip, &"writeText".into()) else {
        return false;
    };
    let Ok(f) = f.dyn_into::<js_sys::Function>() else {
        return false;
    };
    f.call1(&clip, &JsValue::from_str(text)).is_ok()
}

/// Stops the page behind an overlay from scrolling while `locked` is true
/// (`use_lock_body_scroll`).
pub fn lock_body_scroll(locked: Signal<bool>) {
    Effect::new(move || {
        let lock = locked.get();
        if let Some(body) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.body())
        {
            let _ = if lock {
                body.style().set_property("overflow", "hidden")
            } else {
                body.style().remove_property("overflow").map(|_| ())
            };
        }
    });
}

/// Whether the focus is in a text field (shortcut keys must not fire while typing).
pub fn typing() -> bool {
    web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.active_element())
        .is_some_and(|e| {
            let tag = e.tag_name().to_ascii_lowercase();
            tag == "input"
                || tag == "textarea"
                || tag == "select"
                || e.has_attribute("contenteditable")
        })
}
