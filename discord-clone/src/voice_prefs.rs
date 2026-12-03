//! The voice settings a person picks for themselves: how the microphone is cleaned before it is sent. Stored on this device.
//!
//! DeepFilterNet 3 (a neural model, 8 MB fetched on the first join) is the default; the browser's own suppressor and "off" are
//! the alternatives. A test run (the robot bridge is on the page) defaults to the browser's, since its server serves no model.

pub const OFF: u32 = 0;
pub const BROWSER: u32 = 1;
pub const DEEPFILTER: u32 = 2;

const KEY: &str = "rwnd.voice.noise";

/// The chosen noise suppression: [`OFF`], [`BROWSER`] or [`DEEPFILTER`].
pub fn load() -> u32 {
    match crate::auth::store().get_now(KEY).ok().flatten().as_deref() {
        Some("off") => OFF,
        Some("browser") => BROWSER,
        Some("dfn3") => DEEPFILTER,
        _ => default_choice(),
    }
}

pub fn save(choice: u32) {
    let v = match choice {
        OFF => "off",
        BROWSER => "browser",
        _ => "dfn3",
    };
    let _ = crate::auth::store().set_now(KEY, v);
}

#[cfg(target_arch = "wasm32")]
fn default_choice() -> u32 {
    // A robot test run dials a relay the harness names in this page global; its server has no model to fetch.
    let robot = js_sys::Reflect::get(&js_sys::global(), &wasm_bindgen::JsValue::from_str("IDEALYST_ROBOT_RELAY_URL"))
        .map(|v| !v.is_undefined() && !v.is_null())
        .unwrap_or(false);
    if robot { BROWSER } else { DEEPFILTER }
}

#[cfg(not(target_arch = "wasm32"))]
fn default_choice() -> u32 {
    BROWSER
}
