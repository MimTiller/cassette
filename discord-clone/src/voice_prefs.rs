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

const KEY_SHARE_HEIGHT: &str = "rwnd.voice.share_height";
const KEY_SHARE_FPS: &str = "rwnd.voice.share_fps";

/// The screen share this device starts from: picture height (720 or 1080) and frames per second (15, 30 or 60). 720p at 30 until
/// changed in Settings > Voice & Video; the "Share your screen" dialog opens on it and can change it for one share.
pub fn share_options() -> (u32, u32) {
    let get = |key: &str| crate::auth::store().get_now(key).ok().flatten().and_then(|v| v.trim().parse::<u32>().ok());
    let height = match get(KEY_SHARE_HEIGHT) { Some(1080) => 1080, _ => 720 };
    let fps = match get(KEY_SHARE_FPS) { Some(15) => 15, Some(60) => 60, _ => 30 };
    (height, fps)
}

pub fn save_share_height(height: u32) {
    let _ = crate::auth::store().set_now(KEY_SHARE_HEIGHT, if height >= 1080 { "1080" } else { "720" });
}

pub fn save_share_fps(fps: u32) {
    let _ = crate::auth::store().set_now(KEY_SHARE_FPS, if fps >= 60 { "60" } else if fps >= 30 { "30" } else { "15" });
}

const KEY_INPUT: &str = "rwnd.voice.input";
const KEY_OUTPUT: &str = "rwnd.voice.output";

/// The chosen microphone and speaker (a device id; "" is the system default).
pub fn input_device() -> String {
    crate::auth::store().get_now(KEY_INPUT).ok().flatten().unwrap_or_default()
}

pub fn output_device() -> String {
    crate::auth::store().get_now(KEY_OUTPUT).ok().flatten().unwrap_or_default()
}

pub fn save_input_device(id: &str) {
    let _ = crate::auth::store().set_now(KEY_INPUT, id);
}

pub fn save_output_device(id: &str) {
    let _ = crate::auth::store().set_now(KEY_OUTPUT, id);
}
