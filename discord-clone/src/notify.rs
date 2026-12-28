//! `notify` — the notification engine behind the "Notification Settings" screen.
//!
//! It is the glue between the settings picker's level (0 = all, 1 = mentions,
//! 2 = off) and the two delivery channels the app actually has:
//!
//! 1. the **in-app toast** (`crate::toast`), which opens the conversation when
//!    it is pressed and leaves by itself after a few seconds;
//! 2. **browser notifications** via the W3C `Notification` API (wasm/web only),
//!    gated on the `Notification.permission` grant. The app requests permission
//!    the first time a level-0/1 choice is made (see [`request_permission`]),
//!    so a granted permission makes real browser toasts appear alongside the
//!    in-app one.
//!
//! The picker's level is persisted to `localStorage` (web) / ignored (native)
//! so it survives a reload — the same "local preference" pattern the app uses
//! for other client-only state.
//!
//! Idioms: the wasm half is gated `#[cfg(target_arch = "wasm32")]` so the native
//! build never touches `web-sys`; the async permission path uses
//! `wasm_bindgen_futures::JsFuture` (the codebase's standard way to await a JS
//! `Promise`).

/// The three notification levels the picker exposes, matching the `Signal<u32>`
/// the settings screen holds (`0` = all messages, `1` = mentions only, `2` = off).
pub const ALL_MESSAGES: u32 = 0;
pub const MENTIONS_ONLY: u32 = 1;
pub const NOTHING: u32 = 2;

/// `localStorage` keys (namespaced so they can't collide with the backend).
const KEY_MODE: &str = "idealyst.discord.notifMode";
const KEY_ACCENT: &str = "idealyst.discord.accent";
const KEY_THEME: &str = "idealyst.discord.theme";
const KEY_CUSTOM: &str = "idealyst.discord.customTheme";

use runtime_shared::__serde_json as serde_json;

// ── browser notification (wasm/web only) ─────────────────────────────────────

thread_local! {
    static DO_NOT_DISTURB: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Do Not Disturb (the user panel's status) silences every notification.
pub fn set_do_not_disturb(on: bool) {
    DO_NOT_DISTURB.with(|d| d.set(on));
}

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_futures::JsFuture;
#[cfg(target_arch = "wasm32")]
use web_sys::{Notification, NotificationOptions};

/// Fire a notification for an inbound message, per the current level.
///
/// `author` is a handle and `channel` the channel's name (`None` for a direct
/// message). `is_mention` is true when the frame's `mentioned_user_ids`
/// contains the signed-in user. Level `ALL_MESSAGES` notifies for any message,
/// `MENTIONS_ONLY` for a mention and `NOTHING` never. A press on the in-app
/// toast runs `open`. Browser notifications are a bonus that only fire when
/// `Notification.permission` is granted.
///
/// Synchronous: the toast sets a signal, and the W3C `Notification` constructor
/// is itself synchronous — so the gateway effect (a sync `switch` arm) can call
/// this directly without an async hop. Permission is a separate, async, opt-in
/// step (see [`request_permission`]).
pub fn notify_message(
    author: &str,
    channel: Option<String>,
    content: &str,
    is_mention: bool,
    mode: u32,
    open: crate::icon_button::Press,
) {
    if mode == NOTHING || DO_NOT_DISTURB.with(|d| d.get()) {
        return;
    }
    if mode == MENTIONS_ONLY && !is_mention {
        return;
    }

    let place = place_line(channel.as_deref(), is_mention);
    let body_text = toast_body(content);

    // Browser notification: only if the user granted permission (web). The
    // constructor is synchronous; `permission()` is a cheap sync read.
    #[cfg(target_arch = "wasm32")]
    {
        let perm = Notification::permission();
        if perm == web_sys::NotificationPermission::Granted {
            let mut title = crate::auth::shown_name(author);
            if let Some(place) = &place {
                title = format!("{title} ({place})");
            }
            let mut opts = NotificationOptions::new();
            opts.body(&body_text);
            let _ = Notification::new_with_options(&title, &opts);
        }
    }

    crate::toast::message(author, place, body_text, open);
}

/// What stands after the author's name: the channel, and whether it names you.
fn place_line(channel: Option<&str>, is_mention: bool) -> Option<String> {
    match (channel, is_mention) {
        (Some(name), true) => Some(format!("mentioned you in #{name}")),
        (Some(name), false) => Some(format!("#{name}")),
        (None, true) => Some("mentioned you".to_string()),
        (None, false) => None,
    }
}

/// How many characters of a message the toast shows.
const TOAST_CHARS: usize = 80;

/// The toast's line for a message: its excerpt (a GIF reads as "GIF", not its
/// media URL), cut short between two characters.
fn toast_body(content: &str) -> String {
    let text = crate::reply_reference_strip::excerpt_text(content);
    match text.char_indices().nth(TOAST_CHARS) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text,
    }
}

/// Request the browser `Notification` permission (no-op on native). Called when
/// the user picks a notifying level, so browser toasts start working without a
/// separate "enable" step. Returns nothing — the permission is read lazily by
/// [`notify_message`] on each fire.
pub async fn request_permission() {
    #[cfg(target_arch = "wasm32")]
    {
        let perm = Notification::permission();
        if perm == web_sys::NotificationPermission::Default {
            if let Ok(promise) = Notification::request_permission() {
                let _ = JsFuture::from(promise).await;
            }
        }
    }
}

// ── persistence (storage SDK: localStorage on web, native store elsewhere)
// ─────────────────────────────────────────────────────────────────────────────

/// Read the stored notification level (0..=2). `None` when there is no stored
/// value (first run) or the storage is unavailable. Rides the shared
/// `discord-clone` storage-SDK store (see `crate::auth::STORE_NS`), not raw
/// web_sys localStorage — so the preference persists on native targets too.
pub fn load_mode() -> Option<u32> {
    crate::auth::store()
        .get_now(KEY_MODE)
        .ok()
        .flatten()
        .and_then(|v| v.trim().parse::<u32>().ok())
}

/// Read the stored accent-color hex (e.g. `"#5865f2"`), or `None` if unset.
pub fn load_accent() -> Option<String> {
    crate::auth::store().get_now(KEY_ACCENT).ok().flatten().filter(|a| !a.is_empty())
}

/// The stored theme, or `None` if unset.
pub fn load_theme() -> Option<crate::theme::ThemeName> {
    crate::auth::store().get_now(KEY_THEME).ok().flatten().and_then(|k| crate::theme::ThemeName::from_key(&k))
}

/// Store the theme, and forget any accent override (a theme brings its own).
/// A custom pick is forgotten too: the selection is either a built-in or a
/// custom theme, never both.
pub fn save_theme(name: crate::theme::ThemeName) {
    let _ = crate::auth::store().set_now(KEY_THEME, name.key());
    let _ = crate::auth::store().set_now(KEY_ACCENT, "");
    let _ = crate::auth::store().set_now(KEY_CUSTOM, "");
}

/// The stored custom-theme pick: name, base (`"dark"` or `"light"`) and the
/// colours in role order. Kept so a custom theme survives a reload without
/// a network call.
pub struct CustomChoice {
    pub name: String,
    pub base: String,
    pub colors: Vec<String>,
}

/// Encode a stored selection (the mirror of [`decode_choice`]).
pub fn encode_choice(name: &str, base: &str, colors: &[String]) -> String {
    serde_json::json!({ "name": name, "base": base, "colors": colors }).to_string()
}

/// Decode a stored selection. Anything the server's validators reject
/// (bad name, bad base, a palette that is not whole) decodes to
/// None, so a corrupt value is ignored rather than trusted.
pub fn decode_choice(text: &str) -> Option<CustomChoice> {
    let v = serde_json::from_str::<serde_json::Value>(text).ok()?;
    let name = v.get("name")?.as_str()?;
    let base = v.get("base")?.as_str()?;
    let colors = v.get("colors")?.as_array()?;
    let colors: Vec<String> = colors.iter().filter_map(|c| c.as_str().map(String::from)).collect();
    if !discord_server::custom_themes::name_ok(name)
        || !discord_server::custom_themes::BASES.contains(&base)
        || discord_server::custom_themes::palette_ok(&colors).is_err()
    {
        return None;
    }
    Some(CustomChoice { name: name.to_string(), base: base.to_string(), colors })
}

/// The stored custom-theme selection, or None when a built-in is active.
pub fn load_custom_choice() -> Option<CustomChoice> {
    let raw = crate::auth::store().get_now(KEY_CUSTOM).ok().flatten().filter(|v| !v.is_empty())?;
    decode_choice(&raw)
}

/// Store the picked custom theme (the whole selection, so startup needs no
/// network), and forget any accent override (the palette brings its own).
pub fn save_custom_choice(name: &str, base: &str, colors: &[String]) {
    let _ = crate::auth::store().set_now(KEY_CUSTOM, &encode_choice(name, base, colors));
    let _ = crate::auth::store().set_now(KEY_ACCENT, "");
}

/// Store the notification level. Best-effort: a full/absent store is ignored.
pub fn save_mode(mode: u32) {
    let _ = crate::auth::store().set_now(KEY_MODE, &mode.to_string());
}

/// Store the accent-color hex. Best-effort, same as [`save_mode`].
pub fn save_accent(hex: &str) {
    let _ = crate::auth::store().set_now(KEY_ACCENT, hex);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn palette() -> Vec<String> {
        (0..30).map(|i| format!("#{:06x}", i)).collect()
    }

    #[test]
    fn the_place_names_the_channel_and_a_mention() {
        assert_eq!(place_line(Some("general"), false).as_deref(), Some("#general"));
        assert_eq!(place_line(Some("general"), true).as_deref(), Some("mentioned you in #general"));
        assert_eq!(place_line(None, false), None);
    }

    #[test]
    fn a_long_message_is_cut_between_two_characters() {
        assert_eq!(toast_body("see you there"), "see you there");
        // Every character after the first takes two bytes, so byte 80 is inside one.
        let long = format!("a{}", "é".repeat(90));
        assert_eq!(toast_body(&long), format!("a{}…", "é".repeat(79)));
    }

    #[test]
    fn selection_round_trips() {
        let encoded = encode_choice("My Blue", "dark", &palette());
        let c = decode_choice(&encoded).unwrap();
        assert_eq!(c.name, "My Blue");
        assert_eq!(c.base, "dark");
        assert_eq!(c.colors, palette());
    }

    #[test]
    fn corrupt_selections_decode_to_none() {
        assert!(decode_choice("").is_none());
        assert!(decode_choice("not json").is_none());
        // A name the server validator rejects.
        assert!(decode_choice(r#"{"name":"a","base":"dark","colors":[]}"#).is_none());
        // A base that is not dark or light.
        assert!(decode_choice(r#"{"name":"ok name","base":"purple","colors":[]}"#).is_none());
        // A palette that is not the full hex set.
        assert!(decode_choice(&encode_choice("ok name", "light", &["#123456".to_string()])).is_none());
    }
}
