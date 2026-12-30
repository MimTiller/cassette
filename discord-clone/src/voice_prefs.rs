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
    match store().get_now(KEY).ok().flatten().as_deref() {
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
    let _ = store().set_now(KEY, v);
}

/// The store this module persists through: `crate::auth::store()` normally,
/// but under `cargo test` a shared in-memory one instead, so the tests never
/// touch the real platform store (the same pattern as
/// `backend::idea_chat::idmap`).
fn store() -> std::sync::Arc<dyn storage::Storage> {
    #[cfg(test)]
    return TEST_STORE
        .get_or_init(|| std::sync::Arc::new(storage::MemoryStorage::new()))
        .clone();
    #[cfg(not(test))]
    crate::auth::store()
}

#[cfg(test)]
static TEST_STORE: std::sync::OnceLock<std::sync::Arc<dyn storage::Storage>> =
    std::sync::OnceLock::new();

#[cfg(target_arch = "wasm32")]
fn default_choice() -> u32 {
    // A robot test run dials a relay the harness names in this page global; its server has no model to fetch.
    let robot = js_sys::Reflect::get(&js_sys::global(), &wasm_bindgen::JsValue::from_str("IDEALYST_ROBOT_RELAY_URL"))
        .map(|v| !v.is_undefined() && !v.is_null())
        .unwrap_or(false);
    // A phone cleans the microphone itself, and well, when it takes the echo out. The model on top of that hurts more than it
    // helps, and is most of what the phone has to give.
    if robot || on_phone() { BROWSER } else { DEEPFILTER }
}

#[cfg(not(target_arch = "wasm32"))]
fn default_choice() -> u32 {
    BROWSER
}

/// Whether this is a phone or a tablet, which plays calls through a speaker next to its microphone.
#[cfg(target_arch = "wasm32")]
pub fn on_phone() -> bool {
    let of = |key: &str| {
        let navigator = js_sys::Reflect::get(&js_sys::global(), &"navigator".into()).unwrap_or_default();
        js_sys::Reflect::get(&navigator, &key.into()).unwrap_or_default()
    };
    is_phone(&of("userAgent").as_string().unwrap_or_default(), of("maxTouchPoints").as_f64().unwrap_or(0.0))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn on_phone() -> bool {
    cfg!(any(target_os = "android", target_os = "ios"))
}

/// By what the browser says of itself. An iPad says it is a Mac, and no Mac has a touch screen.
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
fn is_phone(agent: &str, touches: f64) -> bool {
    ["iPhone", "iPad", "iPod", "Android"].iter().any(|name| agent.contains(name)) || (agent.contains("Macintosh") && touches > 1.0)
}

const KEY_SHARE_HEIGHT: &str = "rwnd.voice.share_height";
const KEY_SHARE_FPS: &str = "rwnd.voice.share_fps";
const KEY_SHARE_SMOOTH: &str = "rwnd.voice.share_smooth";

/// The screen share this device starts from: picture height (720 or 1080), frames per second (15, 30 or 60), and
/// whether smoothness goes before quality. 1080p at 30, smooth, until
/// changed in Settings > Voice & Video; the "Share your screen" dialog opens on it and can change it for one share.
pub fn share_options() -> (u32, u32, bool) {
    let get = |key: &str| store().get_now(key).ok().flatten().and_then(|v| v.trim().parse::<u32>().ok());
    let height = match get(KEY_SHARE_HEIGHT) { Some(720) => 720, _ => 1080 };
    let fps = match get(KEY_SHARE_FPS) { Some(15) => 15, Some(60) => 60, _ => 30 };
    (height, fps, get(KEY_SHARE_SMOOTH) != Some(0))
}

pub fn save_share_height(height: u32) {
    let _ = store().set_now(KEY_SHARE_HEIGHT, if height >= 1080 { "1080" } else { "720" });
}

pub fn save_share_smooth(smooth: bool) {
    let _ = store().set_now(KEY_SHARE_SMOOTH, if smooth { "1" } else { "0" });
}

pub fn save_share_fps(fps: u32) {
    let _ = store().set_now(KEY_SHARE_FPS, if fps >= 60 { "60" } else if fps >= 30 { "30" } else { "15" });
}

const KEY_GATE: &str = "rwnd.voice.gate";
const KEY_GATE_DB: &str = "rwnd.voice.gate_db";

/// The quietest and the loudest a microphone's threshold can be set to, in dB below full scale, and where it starts.
pub const GATE_LEAST: i8 = -80;
pub const GATE_MOST: i8 = 0;
pub const GATE_START: i8 = -45;

/// How loud the microphone has to be to be sent. `None`: that is decided for the person, which is so until they turn it off.
pub fn gate() -> Option<i8> {
    let by_hand = store().get_now(KEY_GATE).ok().flatten().as_deref() == Some("hand");
    by_hand.then(gate_db)
}

/// The threshold last set by hand, which stays while another decides.
pub fn gate_db() -> i8 {
    let saved = store().get_now(KEY_GATE_DB).ok().flatten().and_then(|v| v.trim().parse::<i8>().ok());
    saved.unwrap_or(GATE_START).clamp(GATE_LEAST, GATE_MOST)
}

pub fn save_gate(by_hand: bool, db: i8) {
    let _ = store().set_now(KEY_GATE, if by_hand { "hand" } else { "auto" });
    let _ = store().set_now(KEY_GATE_DB, &db.clamp(GATE_LEAST, GATE_MOST).to_string());
}

// Not "rwnd.voice.gain": what is saved there was held to 12 dB.
const KEY_GAIN: &str = "rwnd.voice.mic-gain";

/// The gain, in dB, that the chosen microphone ended up with. Another one starts from none.
pub fn mic_gain() -> i8 {
    let saved = store().get_now(KEY_GAIN).ok().flatten().unwrap_or_default();
    match saved.split_once(' ') {
        Some((db, device)) if device == input_device() => db.parse::<i8>().unwrap_or(0).clamp(-12, 24),
        _ => 0,
    }
}

pub fn save_mic_gain(db: i8) {
    let _ = store().set_now(KEY_GAIN, &format!("{db} {}", input_device()));
}

// Not "rwnd.voice.even": the switch used to save the opposite there.
const KEY_EVEN: &str = "rwnd.voice.even-out";

/// Whether the voice is brought to the loudness of everybody else's before it is sent. So unless turned off.
pub fn even_volume() -> bool {
    store().get_now(KEY_EVEN).ok().flatten().as_deref() != Some("off")
}

pub fn save_even_volume(on: bool) {
    let _ = store().set_now(KEY_EVEN, if on { "on" } else { "off" });
}

const KEY_SIBILANTS: &str = "rwnd.voice.sibilants";

/// How much S and T are softened: 0 not at all, 1 (unless chosen otherwise), or 2 for more.
pub fn sibilants() -> u32 {
    match store().get_now(KEY_SIBILANTS).ok().flatten().as_deref() {
        Some("0") => 0,
        Some("2") => 2,
        _ => 1,
    }
}

pub fn save_sibilants(how: u32) {
    let _ = store().set_now(KEY_SIBILANTS, &how.min(2).to_string());
}

const KEY_ECHO: &str = "rwnd.voice.echo";

/// Whether the browser takes what this device plays out of the microphone. It cannot tell the owner's own voice, played back, from
/// an echo, and cuts it up: in the microphone test, and with two accounts on one computer. So unless turned off.
pub fn echo_removal() -> bool {
    store().get_now(KEY_ECHO).ok().flatten().as_deref() != Some("off")
}

pub fn save_echo_removal(on: bool) {
    let _ = store().set_now(KEY_ECHO, if on { "on" } else { "off" });
}

const KEY_INPUT: &str = "rwnd.voice.input";
const KEY_OUTPUT: &str = "rwnd.voice.output";

/// The chosen microphone and speaker (a device id; "" is the system default).
pub fn input_device() -> String {
    store().get_now(KEY_INPUT).ok().flatten().unwrap_or_default()
}

pub fn output_device() -> String {
    store().get_now(KEY_OUTPUT).ok().flatten().unwrap_or_default()
}

pub fn save_input_device(id: &str) {
    let _ = store().set_now(KEY_INPUT, id);
}

pub fn save_output_device(id: &str) {
    let _ = store().set_now(KEY_OUTPUT, id);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// The tests share one in-memory store (as one process), so they run one
    /// at a time and each starts from a store with none of these keys set —
    /// the stand for "a device that never saved a preference".
    static LOCK: Mutex<()> = Mutex::new(());

    fn isolated(f: impl FnOnce()) {
        let _guard = LOCK.lock().unwrap();
        for key in [KEY, KEY_SHARE_HEIGHT, KEY_SHARE_FPS, KEY_SHARE_SMOOTH, KEY_INPUT, KEY_OUTPUT, KEY_GATE, KEY_GATE_DB, KEY_EVEN, KEY_GAIN, KEY_SIBILANTS, KEY_ECHO] {
            let _ = store().remove_now(key);
        }
        f();
    }

    #[test]
    fn a_device_that_never_saved_a_preference_gets_the_defaults() {
        isolated(|| {
            assert_eq!(load(), default_choice());
            assert_eq!(share_options(), (1080, 30, true));
            assert_eq!(gate(), None);
            assert!(even_volume());
            assert_eq!(input_device(), "");
            assert_eq!(output_device(), "");
        });
    }

    #[test]
    fn the_noise_choice_round_trips() {
        isolated(|| {
            for choice in [OFF, BROWSER, DEEPFILTER] {
                save(choice);
                assert_eq!(load(), choice);
            }
        });
    }

    #[test]
    fn an_unknown_choice_saves_as_dfn3() {
        isolated(|| {
            save(99);
            assert_eq!(load(), DEEPFILTER);
        });
    }

    #[test]
    fn garbage_in_storage_falls_back_to_the_default_choice() {
        isolated(|| {
            for junk in ["", "dfn4", "off ", "OFF", "browser "] {
                let _ = store().set_now(KEY, junk);
                assert_eq!(load(), default_choice(), "junk {junk:?}");
            }
        });
    }

    #[test]
    fn share_options_round_trip_and_snap_to_their_choices() {
        isolated(|| {
            save_share_height(1080);
            save_share_fps(60);
            assert_eq!(share_options(), (1080, 60, true));
            save_share_height(720);
            save_share_fps(15);
            assert_eq!(share_options(), (720, 15, true));
            // Anything else snaps to the nearest offered step.
            save_share_height(400);
            save_share_fps(24);
            assert_eq!(share_options(), (720, 15, true));
            save_share_height(30);
            save_share_fps(30);
            assert_eq!(share_options(), (720, 30, true));
            save_share_height(1080);
            save_share_fps(45);
            assert_eq!(share_options(), (1080, 30, true));
            save_share_smooth(false);
            assert_eq!(share_options(), (1080, 30, false));
            save_share_smooth(true);
            assert_eq!(share_options(), (1080, 30, true));
        });
    }

    #[test]
    fn a_phone_is_told_by_what_its_browser_says() {
        assert!(is_phone("Mozilla/5.0 (iPhone; CPU iPhone OS 26_4 like Mac OS X)", 5.0));
        assert!(is_phone("Mozilla/5.0 (Linux; Android 16; Pixel 10)", 5.0));
        assert!(is_phone("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)", 5.0), "an iPad");
        assert!(!is_phone("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)", 0.0));
        assert!(!is_phone("Mozilla/5.0 (Windows NT 10.0; Win64; x64)", 10.0), "a laptop with a touch screen");
    }

    #[test]
    fn echo_is_removed_unless_turned_off() {
        isolated(|| {
            assert!(echo_removal());
            save_echo_removal(false);
            assert!(!echo_removal());
            save_echo_removal(true);
            assert!(echo_removal());
        });
    }

    #[test]
    fn sibilants_are_softened_unless_chosen_otherwise() {
        isolated(|| {
            assert_eq!(sibilants(), 1);
            for how in [0, 2, 1] {
                save_sibilants(how);
                assert_eq!(sibilants(), how);
            }
        });
    }

    #[test]
    fn a_gain_belongs_to_the_microphone_it_was_learned_on() {
        isolated(|| {
            assert_eq!(mic_gain(), 0);
            save_mic_gain(-9);
            assert_eq!(mic_gain(), -9);
            save_input_device("headset");
            assert_eq!(mic_gain(), 0);
            save_mic_gain(5);
            assert_eq!(mic_gain(), 5);
            save_input_device("");
            assert_eq!(mic_gain(), 0, "one is kept, for the one in use");
            let _ = store().set_now(KEY_GAIN, "loud ");
            assert_eq!(mic_gain(), 0);
        });
    }

    #[test]
    fn evening_the_volume_out_can_be_turned_off_and_on() {
        isolated(|| {
            for on in [false, true] {
                save_even_volume(on);
                assert_eq!(even_volume(), on);
            }
        });
    }

    #[test]
    fn a_threshold_set_by_hand_is_kept_while_it_is_not_used() {
        isolated(|| {
            save_gate(true, -52);
            assert_eq!(gate(), Some(-52));
            save_gate(false, -52);
            assert_eq!((gate(), gate_db()), (None, -52));
            save_gate(true, -120);
            assert_eq!(gate(), Some(GATE_LEAST));
            let _ = store().set_now(KEY_GATE_DB, "loud");
            assert_eq!(gate(), Some(GATE_START));
        });
    }

    #[test]
    fn garbage_in_storage_falls_back_to_the_default_share_options() {
        isolated(|| {
            let _ = store().set_now(KEY_SHARE_HEIGHT, "tall");
            let _ = store().set_now(KEY_SHARE_FPS, "x");
            assert_eq!(share_options(), (1080, 30, true));
            // A number that parses but is not an offered choice: the default.
            let _ = store().set_now(KEY_SHARE_HEIGHT, "900");
            let _ = store().set_now(KEY_SHARE_FPS, "24");
            assert_eq!(share_options(), (1080, 30, true));
        });
    }

    #[test]
    fn the_device_ids_round_trip() {
        isolated(|| {
            save_input_device("mic-1");
            save_output_device("spk-1");
            assert_eq!(input_device(), "mic-1");
            assert_eq!(output_device(), "spk-1");
            // An empty id (the system default) also comes back as "".
            save_input_device("");
            save_output_device("");
            assert_eq!(input_device(), "");
            assert_eq!(output_device(), "");
        });
    }
}
