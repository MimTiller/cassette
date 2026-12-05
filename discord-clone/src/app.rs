//! `app()` — the Discord-style layout: a server rail, a channel sidebar (with
//! category sections and voice-channel presence rows), a main message view with
//! a composer, and a member list. State is a few signals (active server,
//! active channel, composer text) plus a per-session log of sent messages; the
//! tree is declarative around them.
//!
//! Idioms, each verified against a working example in `examples/`:
//! - styles are plain `StyleRules` (via `crate::style_helpers` `px` / `pct` /
//!   `col`) — one pass of static CSS, no live style engine;
//! - active-state highlight is a *reactive* style closure
//!   (`move || StyleRules { … }`), re-run on every signal change — the
//!   `IntoStyleProp for Fn()->StyleRules` dynamic path (`style_attach.rs`);
//! - clickable rows are the `view` builder's `.on_touch(|ev| …)` chain (the
//!   `ui!` macro's `view` tag is `style` + children only) — `whiteboard-demo`;
//! - the channel list, header, and message list are `switch(key, render)`
//!   keyed on `(server_id, channel_id)` so they rebuild when the selection
//!   changes — the same pattern `whiteboard-demo` uses to rebuild its canvas
//!   list (and `switch`'s render is `Fn`, so captured `StyleRules` are cloned
//!   inside the closure, exactly as whiteboard does);
//! - a precomputed `Element` / `Vec<Element>` splices in as a bare child —
//!   `whiteboard-demo` `scroll_view { rows }`.
//!
//! Timestamps: message rows show "Today at …" / "Yesterday at …" lines,
//! computed at rebuild from the runtime's wall clock (`runtime_shared::time`
//! — `epoch_millis()` / `local_offset_minutes()`; the web backend installs a
//! `js Date`-backed source during bootstrap). No `chrono`/`time` needed: a
//! days-ago comparison plus a civil-time formatter is all a "Today at" label
//! needs.

use crate::theme;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use runtime_core::{
    after_ms_detached, AlignItems, AlignSelf, Cursor, Element,
    FlexDirection, FlexWrap, FontFamily, FontWeight, JustifyContent, KeyEvent, KeyOutcome, Overflow,
    PanEvent, PanRecognizer, Position, Ref, ScrollViewHandle, Signal, StyleRules,
    TextAlign, TextTransform, Tokenized, TouchEvent, TouchPhase, TouchResponse, ViewHandle, memo,
    pan, signal, switch, ui, viewport_size, ObjectFit,
};
use runtime_core::icon;
use runtime_core::primitives::overlay::BackdropMode;
use runtime_core::primitives::portal::{AnchorTarget, ElementAlign, ElementSide};
// The file-picker SDK (also a `profile_settings` dep): the composer's attach
// button opens the platform's native multi-image picker and stages each
// picked file through `stage_attachment` (the same encode as avatars).
use file_picker::{FilePicker, PickRequest, PickOutcome};
use icons_lucide::{
    CHEVRON_DOWN, CHEVRON_RIGHT, HASH, HEADPHONES,
    MIC, MIC_OFF, PIN, PLUS, SETTINGS, SMILE_PLUS,
    USER_PLUS, USERS, VOLUME_2, LOCK, BELL_OFF,
    VIDEO, VIDEO_OFF, SCREEN_SHARE,
};
use crate::server_settings_panel::ServerSettingsPanel;

use runtime_shared::time::local_offset_minutes;

use crate::data::Status;

use crate::timeout_duration_picker::TimeoutDurationPicker;
use crate::verified_badge::VerifiedBadge;
use crate::send_failed_indicator::SendFailedIndicator;
use crate::jump_to_bottom_button::JumpToBottomButton;
use crate::load_earlier_button::load_earlier_button;
use crate::edited_label::EditedLabel;
use crate::settings_suite::UserSettings;
use crate::keyboard_shortcuts_overlay::keyboard_shortcuts_overlay;
use crate::style_helpers::{borderless_input, col, pct, px, rounded, section_label};
use crate::join_modal::JoinServerModal;
use crate::create_server_modal::create_server_modal;
use crate::create_channel_modal::CreateChannelModal;
use crate::rename_channel_modal::RenameChannelModal;
use crate::delete_channel_modal::DeleteChannelModal;
use crate::typing_indicator::TypingIndicator;
use crate::invite_link_display::InviteLinkDisplay;
use crate::invite_expiry_selector::InviteExpirySelector;
use crate::share_viewer::ShareViewer;
use crate::voice_stage::VoiceStage;
use crate::slash_command_dropdown::SlashCommandDropdown;
use crate::emoji_picker::EmojiPicker;
use crate::invite_modal::InviteModal;

// Helpers split out of this file (see src/app/).
mod time_fmt;
pub(crate) use time_fmt::*;
mod message_view;
pub(crate) use message_view::*;
mod reactions_ui;
use reactions_ui::*;
mod member_panels;
use member_panels::*;
mod user_panel;
use user_panel::*;
mod login_screen;
use login_screen::*;
mod layout;
use layout::*;
mod shell_state;
use shell_state::{ShellState, enter_live_server};
mod gateway_effects;
mod rail;
mod modals;
mod share_dialog;
mod user_popups;
mod popups;
mod sidebar;
mod messages;
mod jump;
mod unread;

/// The message a jump is highlighting, for the robot suite's hooks (only a
/// robot build calls it, see `robot_hooks`).
#[allow(dead_code)]
pub(crate) fn jump_target() -> Option<i64> {
    jump::target()
}
mod search;
mod composer;
mod member_list;
mod overlays;
pub(crate) mod mobile;

// Discord dark palette (Blurple-flavoured).
const BG_RAIL: &str = theme::BG_TERTIARY;
const BG_SIDEBAR: &str = theme::BG_SECONDARY;
const BG_MAIN: &str = theme::BG_PRIMARY;
const BG_ACTIVE: &str = theme::BG_SELECTED;
/// Discord's row hover colour (lighter than `#2b2d31`, darker than active).
const BG_HOVER: &str = theme::BG_HOVER;
/// Discord's elevated surface — one step above `BG_MAIN`, for the channel
/// anchor chip and other small raised elements that should sit visually above
/// the message pane background.
const BG_ELEVATED: &str = theme::BG_INPUT;
const TEXT: &str = theme::TEXT_STRONG;
const TEXT_MUTED: &str = theme::TEXT_MUTED;
const TEXT_CHANNEL: &str = theme::TEXT_NORMAL;
const BORDER: &str = theme::BG_TERTIARY;
const COMPOSER: &str = theme::BG_INPUT;
const BUTTON: &str = theme::ACCENT;
/// Active-server indicator pill on the rail (Discord's white sliver).
const PILL: &str = theme::TEXT_STRONG;
/// Discord's unread badge red (the pill on channels + the rail count).
const BADGE: &str = theme::DANGER;
/// The user-profile section at the bottom of the sidebar sits a shade darker
/// than the channel list above it.
const USER_BAR: &str = theme::BG_USER_PANEL;
/// One staged composer attachment: a unique staging key (for the thumbnail
/// strip's `switch` so an 'x' removes exactly that entry), the file name
/// (shown in the mock fallback line + carried to the wire frame), the MIME
/// type, and the encoded `data:image/…;base64,` URL.
type PendingImage = (i64, String, String, String);

/// Validate one image and stage it in the composer's pending list: the
/// shared client-side limit gate (max 4 per message, and the type/size
/// checks via `crate::profile_settings::validate_and_encode_attachment`,
/// the same encode the avatar upload uses). Rejections land visibly in the
/// `err` signal; accepted images append to `pending` with a fresh key from
/// `next_key`. Reached by BOTH the file-picker callback and the robot
/// `attach.stage` hook, so an E2E test stages exactly what the picker would.
pub(crate) fn stage_attachment(
    pending: Signal<Vec<PendingImage>>,
    next_key: Signal<i64>,
    err: Signal<String>,
    filename: String,
    mime: String,
    bytes: &[u8],
) {
    if pending.get().len() >= crate::profile_settings::ATTACHMENT_MAX_COUNT {
        err.set(format!("Too many files (max {} per message)", crate::profile_settings::ATTACHMENT_MAX_COUNT));
        return;
    }
    match crate::profile_settings::validate_and_encode_file(filename.as_str(), mime.as_str(), bytes) {
        Ok(url) => {
            let key = next_key.get();
            next_key.set(key + 1);
            // The mime the file will be stored under (sniffed or guessed), which the send path and the chip both read.
            let mime = crate::profile_settings::attachment_mime(filename.as_str(), mime.as_str(), bytes);
            let mut staged = pending.get();
            staged.push((key, filename, mime, url));
            pending.set(staged);
            err.set(String::new());
        }
        Err(msg) => err.set(msg),
    }
}

// Robot test hook (`attach.stage`): stage one composer image attachment
// from base64 bytes — the file-picker callback's validate → encode path
// (`stage_attachment` above, which the picker's async callback runs),
// callable through the robot bridge so an E2E test can attach a real
// image without driving the native file-open dialog (which no in-page
// tool can tap). Compiled only into robot builds.
runtime_vocabulary::robot_only! {
use runtime_vocabulary::robot_fn::{RobotArg, RobotCall, RobotFunction, RobotReply, register as robot_register};
use runtime_shared::__serde_json as robot_json;

pub(crate) fn register_send_now_hook(on_send: Rc<dyn Fn()>) {
    let hook: RobotCall = Rc::new(
        move |args: &robot_json::Value| -> Result<RobotReply, String> {
            (on_send)();
            Ok(RobotReply::Ready(robot_json::Value::Null))
        },
    );
    robot_register(
        RobotFunction {
            name: "send.now",
            doc: "Fire the composer's send action (the same Rc Enter's on_key_down calls — body + staged attachments). No args.",
            args: &[],
            returns: "()",
            is_async: false,
            call: Some(hook),
        },
    );
}

pub(crate) fn register_attach_stage_hook(
    pending: runtime_core::Signal<Vec<PendingImage>>,
    next_key: runtime_core::Signal<i64>,
    err: runtime_core::Signal<String>,
) {
    let hook: RobotCall = Rc::new(
        move |args: &robot_json::Value| -> Result<RobotReply, String> {
            let mime = args.get("mime").and_then(|v| v.as_str()).ok_or("attach.stage: 'mime' must be a string")?;
            let data_b64 = args.get("data_b64").and_then(|v| v.as_str()).ok_or("attach.stage: 'data_b64' must be a string")?;
            let filename = args.get("filename").and_then(|v| v.as_str()).unwrap_or("image");
            let bytes = crate::profile_settings::b64_decode(data_b64)?;
            stage_attachment(pending.clone(), next_key.clone(), err.clone(), filename.to_string(), mime.to_string(), &bytes);
            let reply = RobotReply::Ready(robot_json::Value::Null);
            Ok(reply)
        },
    );
    robot_register(
        RobotFunction {
            name: "attach.stage",
            doc: "Stage a composer image attachment from base64 bytes ({mime, data_b64, filename?}) — the file-picker callback's encode path for tests that cannot drive the native file dialog.",
            args: &[
                RobotArg { name: "mime", ty: "String" },
                RobotArg { name: "data_b64", ty: "String" },
                RobotArg { name: "filename", ty: "String" },
            ],
            returns: "()",
            is_async: false,
            call: Some(hook),
        },
    );
}
}

fn grow(v: f32) -> Tokenized<f32> {
    Tokenized::Literal(v)
}

fn border_width(px: f32) -> Tokenized<f32> {
    Tokenized::Literal(px)
}

// --- timestamps --------------------------------------------------------------

// --- mock login screen -------------------------------------------------------

/// True for this process only when `app()` re-seeded the statics from a
/// persisted (localStorage) session. Distinguishes a *stale restored* token —
/// which must sign the user back out on the first failed call — from a
/// transient blip on a *freshly issued* token (network drop, brief 500), which
/// must NOT log a working session out. Set once in `app()`, read (and consumed)
/// by the app shell's first authenticated fetch.
/// The server refused this browser's session: forget it and go back to the login screen with a note.
pub(crate) fn session_expired(authed: Signal<bool>) {
    crate::auth::clear_session();
    *SESSION_NOTE.lock().unwrap_or_else(|p| p.into_inner()) = Some("Session expired, please log in again.".to_string());
    authed.set(false);
}

static RESTORED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// One-shot note handed to the next login screen when a persisted session is
/// dropped as stale. The app shell writes "Session expired, please log in
/// again" here before flipping `authed` back to false; `login_screen` consumes
/// it (taking `None`) when it mounts, so a fresh login or an explicit logout
/// shows a clean form. `Mutex` (not atomic) because it carries a `String`.
static SESSION_NOTE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

pub fn app() -> Element {
    // Android: the status bar takes the app's colour instead of the system's light default (at startup, before the login screen).
    crate::android_ui::tint_system_bars();
    crate::robot_hooks::register();
    // Minted HERE (the app root's scope, not the shell's): the shell
    // unmounts on every log out, and a signal scoped to a dead shell makes
    // every later login's `capabilities_impl::refresh` write trap, killing
    // the login callback before it can flip `authed`. The root lives for
    // the whole session, so login N+1's refresh writes a live signal.
    crate::backend::capabilities_impl::install();
    // The app root's scope, for calls whose results land in root state but
    // start from a screen that unmounts mid-flight (the login screen flipping
    // `authed`): see [`root_alive`].
    ROOT_ALIVE.with(|s| *s.borrow_mut() = Some(runtime_core::ScopeAlive::current()));
    // The colour theme (tokens for every role), with the saved accent. A
    // stored custom selection restores from storage alone (no network): the
    // name and colours are saved together at pick time.
    if let Some(c) = crate::notify::load_custom_choice() {
        crate::theme::install_custom(&c.base, &c.colors, None);
    } else {
        crate::theme::install(crate::notify::load_theme(), crate::notify::load_accent());
    }
    crate::app_icon::show(crate::app_icon::current());
    // Point the backend `#[server]` RPC stubs at a base URL and attach the
    // signed-in user id as the `x-user-id` header on every outgoing call.
    // Runs once per process (the `app()` entry), so no "only once" guard is
    // needed.
    crate::auth::configure_server();
    #[cfg(feature = "idea-chat")]
    // The idea-chat wire's schema gate is an open question (wire doc §7):
    // seed any persisted `x-srv-schema` value so the header rides calls only
    // when it has actually been configured.
    crate::backend::install_idea_chat_config();
    // Root-level document font: publish a system-sans stack so web text does
    // NOT fall back to the browser's serif default (Times). Without this the
    // whole app renders in serif — the single biggest "off" feel vs real
    // Discord, which is 100% sans (gg sans / system sans fallback). This is
    // the one global control: it cascades to every `text` node (heading,
    // channel names, message bodies) instead of patching each `text()` style.
    // Runs once per process, exactly like `configure_server` above.
    runtime_core::set_default_text_font(Some(FontFamily::System(
        "-apple-system, BlinkMacSystemFont, \"Segoe UI\", Roboto, Helvetica, Arial, sans-serif"
            .to_string(),
    )));
    // Restore a persisted session before defaulting `authed`: a refresh wipes
    // the WASM statics, but `localStorage` still holds the token + user id a
    // successful login saved. If present, re-seed them and start signed in —
    // the login screen is skipped entirely. If the restored token turns out
    // to be stale, the first authenticated backend call fails and the app
    // shell routes the failure back here (see `live_servers` fetch), clearing
    // the saved session and showing "session expired" on the login screen.
    let restored = matches!(crate::auth::load_session(), Some((_, user_id, _, _))
        if user_id != 0)
        // A reset link opens the reset form even where someone is signed in,
        // and so does an emailed `/verify` or `/reset` link: the code it
        // carries is only ever spent by a tap, never by a page load.
        && crate::auth::reset_token_in_url().is_none()
        && crate::auth::email_link_in_url().is_none();
    // On web the restored token slot is intentionally EMPTY — the httpOnly
    // session cookie the browser replays authenticates every backend call
    // (and the WS upgrade). Identity keys alone decide the restore; a dead
    // cookie means the first authed call fails and routes back here.
    if restored {
        if let Some((token, user_id, username, avatar)) = crate::auth::load_session() {
            crate::auth::CURRENT_USER_ID
                .store(user_id, std::sync::atomic::Ordering::SeqCst);
            *crate::auth::CURRENT_TOKEN
                .lock()
                .unwrap_or_else(|p| p.into_inner()) = token;
            // The username segment is absent in sessions persisted before it
            // was saved (they restore with an empty name) — skip the write
            // then so a stale empty value can't clobber anything.
            if !username.is_empty() {
                *crate::auth::CURRENT_USERNAME
                    .lock()
                    .unwrap_or_else(|p| p.into_inner()) = username.clone();
                // The avatar rides the same persisted session so the signed-in
                // user's uploaded image comes back on a refresh without waiting
                // for a roster fetch.
                crate::auth::remember_avatar(username.as_str(), avatar.clone());
            }
        }
        RESTORED.store(true, std::sync::atomic::Ordering::SeqCst);
    }
    let authed: Signal<bool> = signal(restored);
    // The login screen's in-flight flag: `true` between a submit and the
    // backend call landing (login or signup). Root-scoped so it outlives the
    // screen; threaded in and consumed by the form's submit button (its
    // `disabled` state + in-flight label) and the handlers' double-submit
    // guard. See `login_screen`.
    let busy: Signal<bool> = signal(false);
    ui! {
        if authed.get() {{
            app_shell(authed)
        }} else {{
            login_screen(authed, busy)
        }}
    }
}

// --- @-mention autocomplete helpers (pure) --------------------------------
// These are `&`-free, no-capture functions so the autocomplete closures in
// `app_shell` can be `Fn` (callable from both the composer's `on_key_down` and
// the dropdown rows' `on_touch`). They operate on explicit args, never on
// captured locals.

/// The active `@`-mention token in the input: the text after the LAST `@`
/// that is immediately followed by a non-whitespace run (e.g. `"hi @jo"` ->
/// `Some("jo")`, `"hi @ "` -> `None`). `None` means there is no active mention
/// token — the signal that a space has closed the dropdown.
fn mention_active_query(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let at = bytes.iter().rposition(|&b| b == b'@')?;
    let after = &text[at + 1..];
    if after.is_empty() {
        return Some(String::new());
    }
    for b in after.bytes() {
        if b.is_ascii_whitespace() {
            return None;
        }
    }
    Some(after.to_string())
}

thread_local! {
    /// The app shell's scope (see [`shell_alive`]).
    static SHELL_ALIVE: std::cell::RefCell<Option<runtime_core::ScopeAlive>> = const { std::cell::RefCell::new(None) };
    /// The app root's scope (see [`root_alive`]): captured in `app()` before
    /// the login/shell branch, so it outlives the login screen unmounting.
    static ROOT_ALIVE: std::cell::RefCell<Option<runtime_core::ScopeAlive>> = const { std::cell::RefCell::new(None) };
}

/// The app shell's lifetime, for server calls whose results land in shell
/// state but start from a short-lived node (a menu that closes, a row that
/// rebuilds): a `spawn_then_in(&shell_alive(), …)` callback runs while the
/// user is signed in and is dropped after logout.
pub(crate) fn shell_alive() -> runtime_core::ScopeAlive {
    SHELL_ALIVE.with(|s| s.borrow().clone()).unwrap_or_else(runtime_core::ScopeAlive::current)
}

/// The app root's lifetime (see [`app`]): for login/signup calls whose
/// callbacks write root state (`authed`, `busy`) but start from the login
/// screen, which unmounts the moment `authed` flips — the login screen's own
/// scope is gone by the time the call lands, so anchor to the root instead.
pub(crate) fn root_alive() -> runtime_core::ScopeAlive {
    ROOT_ALIVE.with(|s| s.borrow().clone()).unwrap_or_else(runtime_core::ScopeAlive::current)
}

thread_local! {
    /// The live tab's tile-menu signal, registered by `app()` so the robot
    /// hook can flip it: the web bridge never delivers a secondary press.
    static VOICE_TILE_MENU: std::cell::RefCell<Option<Signal<Option<i64>>>> =
        const { std::cell::RefCell::new(None) };
}

/// Remember the tab's tile-menu signal (called once where it is born).
pub(crate) fn register_voice_tile_menu(s: Signal<Option<i64>>) {
    VOICE_TILE_MENU.with(|t| *t.borrow_mut() = Some(s));
}

/// Flip `user_id`'s tile menu open/closed on the registered signal — the
/// same write a secondary press on the tile's name row makes.
pub(crate) fn open_voice_tile(user_id: i64) {
    VOICE_TILE_MENU.with(|t| {
        if let Some(s) = t.borrow().clone() {
            if s.get() == Some(user_id) {
                s.set(None)
            } else {
                s.set(Some(user_id))
            };
        }
    });
}

fn app_shell(authed: Signal<bool>) -> Element {
    SHELL_ALIVE.with(|s| *s.borrow_mut() = Some(runtime_core::ScopeAlive::current()));
    mobile::install(signal(mobile::Pane::default()), signal(true), signal(false));
    crate::channel_permissions::install();
    crate::notif_prefs::install();
    crate::notif_menu::install();
    crate::avatar_crop::install();
    // [Feature 16] `active_server`/`active_channel` are the *mock* selection
    // signals: every pane renders live (backend) content now, so these keep a
    // `0` default that no real user path ever displays (see each
    // pane's live/empty-state gate below).
    let active_server: Signal<u32> = signal(0);
    let active_channel: Signal<u32> = signal(0);
    // Resizable column widths (CSS pixels), driven by the thin drag handles
    // between the channel sidebar / main view and the main view / member list.
    // Both start at 240px; the handles
    // clamp to 180..=400. `Signal` is `Copy`, so the drag closures and the
    // reactive style closures below each capture their own handle.
    let sidebar_width: Signal<f32> = signal(240.0);
    let member_panel_width: Signal<f32> = signal(240.0);
    let composer: Signal<String> = signal(String::new());
    // Emoji-picker popover: `true` = the floating emoji grid is open above the
    // smile button. Pure local UI state (no backend), toggled by the smile
    // icon and closed by picking an emoji or tapping elsewhere.
    let emoji_open: Signal<bool> = signal(false);
    // Pending message-image attachments staged by the composer's attach
    // button: each entry is `(staging_key, filename, mime, data_url)` where
    // `data_url` is the encoded `data:image/…;base64,` URL, already filled by
    // the file-picker callback BEFORE the entry is staged (staging happens
    // when the async pick completes), so the string never mutates in place.
    // The thumbnail strip above the composer reads this signal (keyed
    // `for …, key =` loop); an 'x' on a thumbnail removes that entry; Send
    // consumes the list alongside the composer text. Keys are unique via
    // `attach_next_key`.
    let pending_attachment: Signal<Vec<PendingImage>> = signal(Vec::new());
    let attach_next_key: Signal<i64> = signal(0);
    // The attach flow's in-flight flag and visible rejection line (same
    // triple idiom as the profile screen's avatar upload).
    let attach_busy: Signal<bool> = signal(false);
    let attach_error: Signal<String> = signal(String::new());
    // Persisted/live attachments per wire message id (`message_id` ->
    // attachments carried on the `WsServerMsg::Message` frames — history
    // pages and live fan-out alike). Plain buffer (not a signal): the
    // message-list `switch` already rebuilds on `live_revision`, which the
    // gateway effect bumps whenever a message (and its attachments) land.
    let live_attachments: Rc<RefCell<HashMap<i64, Vec<discord_server::server_settings::MessageAttachment>>>> =
        Rc::new(RefCell::new(HashMap::new()));
    // The voice channel the user is currently joined to, keyed by (server_id,
    // voice_channel_id). Joining a voice row in the sidebar sets it; leaving
    // (from the profile strip) or switching servers clears it. `None` = not
    // in a voice channel. Drives the voice-row membership lists AND the
    // profile strip's voice-connection bar.
    let joined_voice: Signal<Option<(u32, u32)>> = signal(None);
    // Who is connected to each live voice channel, per the `VoiceRoster`
    // frames the backend pushes on every join/leave: a whole-list per channel
    // buffer (like the presence buffer) redrawn via `live_voice_rev`, so the
    // sidebar's voice rows drop stale names when the roster arrives.
    let live_voice_roster: Rc<RefCell<HashMap<i64, Vec<discord_server::voice::VoiceUser>>>> =
        Rc::new(RefCell::new(HashMap::new()));
    let live_voice_rev: Signal<u32> = signal(0);
    // The backend's refusal from the last voice join attempt, painted under
    // the channel row in red (user-facing text, shown verbatim).
    let voice_error: Signal<Option<(i64, String)>> = signal(None);
    // Which voice tile's per-person volume menu is open (keyed by the remote
    // user id; one at a time, like the channel rows' `chan_menu`). LOCAL
    // ONLY: the menu's controls write to this tab's call session alone.
    let voice_tile_menu: Signal<Option<i64>> = signal(None);
    // The screen-share viewer (a big layer for watching remote shares): open flag and the picked sharers.
    let share_viewer_open: Signal<bool> = signal(false);
    // The "Share your screen" dialog (resolution and frame rate), asked before a share starts.
    let share_dialog_open: Signal<bool> = signal(false);
    // The voice stage (Discord's big voice view): the joined channel whose stage is open, if any.
    let voice_stage: Signal<Option<i64>> = signal(None);
    let share_watch: Signal<Vec<i64>> = signal(Vec::new());
    // The web robot bridge never delivers a secondary press, so the suite
    // drives the tile's opener through `cassette.open_voice_tile`: the hook
    // flips this same signal, and registering it here keeps the tab's one
    // live copy (the signal is born at the app root, above the shell).
    crate::app::register_voice_tile_menu(voice_tile_menu.clone());
    // The signed-in user's live presence status, as a signal because the
    // profile strip can change it; the member panel renders the user under
    // this status, so a change regroups them there too.
    let user_status: Signal<Status> = signal(Status::Online);
    // The status menu the user panel's avatar opens.
    let status_menu: Signal<bool> = signal(false);
    // A send failed: `true` = the most recent live send was rejected by the
    // backend (the gateway replies with an `Error` frame, handled below in
    // `gateway_incoming_effect`). The "Failed to send - Retry" banner above the
    // composer reads this; clicking it clears the signal to dismiss the banner
    // (the user resends to retry). Pure UI state — the gateway `send` itself is
    // fire-and-forget, so this is the app's signal for a failed send.
    let send_failed: Signal<bool> = signal(false);
    // Mic-mute / deafen / camera / screen-share toggles for the user panel's
    // voice-action icon row. Pure local UI state, owned here and passed into
    // `user_panel`; the mic swaps to a slashed glyph when muted, deafen
    // colors the icon red, and camera/share draw their video-tile icons.
    let muted: Signal<bool> = signal(false);
    let deafened: Signal<bool> = signal(false);
    let camera: Signal<bool> = signal(false);
    let screen_share: Signal<bool> = signal(false);
    // Bumped on every send. `switch` dedups on its scrutinee VALUE (equal
    // re-fire keeps the mounted arm), so re-setting `active_channel` to its
    // current value does NOT rebuild the message list — this counter does.
    let revision: Signal<u32> = signal(0);

    // --- live/real message state (composer image attachments ride this) ----
    // Separate from the mock `sent`/`revision` above: when `active_live_channel`
    // is `Some(id)` the message list reads from here instead of the mock path.
    // channel_id -> Vec<LiveMsg>, oldest-first (the gateway's History replies
    // arrive oldest-first, and new frames append in order). Mutating the Vec
    // does NOT trigger reactivity, so `live_revision` is bumped on every frame
    // the buffer absorbs and folded into the list `switch`'s key — exactly the
    // mock `revision` idiom.
    let live_messages: Rc<RefCell<HashMap<i64, Vec<LiveMsg>>>> =
        Rc::new(RefCell::new(HashMap::new()));
    let live_revision: Signal<u32> = signal(0);
    crate::mentions::install(live_revision);
    // A saved session doesn't carry the signed-in user's avatar decoration, so
    // ask for it: the user panel draws it even with no roster to learn it from.
    {
        let me = crate::auth::CURRENT_USER_ID.load(std::sync::atomic::Ordering::SeqCst);
        runtime_core::spawn_then_in(&crate::app::shell_alive(), crate::backend::get_user_profile(me, None), |result| {
            if let Ok(p) = result {
                crate::auth::remember_avatar_decoration(&p.username, p.avatar_decoration);
                crate::mentions::names_changed();
            }
        });
    }

    // --- message reactions (shared by the MOCK and the LIVE message lists) --
    // Per-message reaction state: `reactions` is the pill map (see the `ReactionMap`
    // doc for the keying), `picker` names the message whose add-reaction overlay
    // is open (`None` while closed), and `reaction_rev` is the rebuild counter the
    // message-list `switch` folds into its key so a pill change re-renders the
    // list. MOCK pills are session-local (seed demo); LIVE pills are persisted
    // server-side via the `add_reaction` / `remove_reaction` RPCs and restored
    // on cold loads from `WsServerMsg::Message.reactions` (history frames) plus
    // updated live by the `ReactionAdd` / `ReactionRemove` broadcast frames.
    // Declared HERE (before `gateway_incoming_effect`, whose `move` closure
    // captures these handles — a `switch` effect cannot see a binding defined
    // after its own call) and read by both paths.
    let reactions: Rc<RefCell<ReactionMap>> = Rc::new(RefCell::new(HashMap::new()));
    let reaction_rev: Signal<u32> = signal(0);
    let picker: Signal<Option<MessageKey>> = signal(None);
    // Scroll-back state for the live message list:
    // - `live_at_bottom` is `true` while the scroll view is at (or near) the
    //   content bottom — the "follow the live tail" mode the list starts in.
    //   Flipped to `false` the moment the user scrolls up away from the bottom
    //   (the `on_scroll` max-offset heuristic) and back to `true` on
    //   `on_end_reached`. Drives the floating "jump to bottom" button.
    // - `live_scroll_handle` holds the `ScrollViewHandle` the scroll view hands
    //   us in its `on_handle` callback, so the "load earlier" and "jump to
    //   bottom" buttons can scroll the pane programmatically (and, when
    //   prepending, restore the user's reading position).
    let live_at_bottom: Signal<bool> = signal(true);
    let live_scroll_handle: Rc<RefCell<Option<ScrollViewHandle>>> =
        Rc::new(RefCell::new(None));
    // The maximum scroll offset the live pane has reported, kept so the
    // `on_scroll` max-offset heuristic can tell a scroll UP (away from the
    // bottom) from a scroll DOWN (back to the live tail). An offset-only
    // signal — `on_scroll` only reports the absolute `scrollTop`, never the
    // content height (that is `on_end_reached`'s job), so "scrolled up from
    // the bottom" is detected as `y < max_seen - threshold`, not as
    // `y > content - viewport`.
    let _live_max_offset: Rc<RefCell<f32>> = Rc::new(RefCell::new(0.0));
    // Per-message edit mode: the wire `message_id` whose row currently shows
    // the inline edit input (None = none). One at a time — switching rows
    // just overwrites it, and the list rebuild (keyed on `live_revision` and
    // this signal's value) tears down the old input and mounts the new one.
    // It must be a top-level `Signal` (not a `Rc<RefCell>`) because the
    // `text_input value = …` prop needs a reactive `Signal<String>`.
    let live_editing: Signal<Option<i64>> = signal(None);
    // The draft text for the row being edited. A top-level `Signal` because the
    // inline `text_input value = …` prop needs a reactive handle; it is seeded
    // with the row's content the moment a row enters edit mode (below) and read
    // back on confirm. Reset to `""` after a confirmed edit so the next edit
    // starts from the row's (now-updated) content, not a stale draft.
    let live_edit_text: Signal<String> = signal(String::new());
    // Per-message delete confirm: the wire `message_id` whose row is showing
    // "are you sure?" (None = none). One step, mirroring the composer's
    // "simple confirm" ask — no two-step kick-style confirm.
    let live_delete_confirm: Signal<Option<i64>> = signal(None);
    // Channel-category collapse state: one signal per category id, all
    // starting expanded (false). Held in an Rc<HashMap> so both the sidebar
    // `switch` key and its render loop can reach it. The key reads every
    // category's collapsed value (see below), so when the CategoryHeader
    // toggles its signal the key changes and the (non-reactive, plain-Rust)
    // row loop re-runs, re-gating each category's rows on its collapsed flag.
    // The map lives in `app_shell` scope, so state survives `switch` rebuilds
    // across server/channel/voice changes.
    let collapsed: Rc<RefCell<HashMap<u32, Signal<bool>>>> = Rc::new(RefCell::new(HashMap::new()));
    // The live sidebar's collapsed categories (channel ids). Plain data in one
    // app_shell-owned signal: a per-category signal created inside the
    // sidebar's render would be freed on the next rebuild.
    let live_collapsed: Signal<Vec<i64>> = signal(Vec::new());
    // The open profile card / user context menu and the profile it shows
    // (see `user_popups`); the async profile fetch writes here.
    let user_popup: Signal<Option<user_popups::UserPopup>> = signal(None);
    let user_profile: Signal<Option<discord_server::profiles::UserProfile>> = signal(None);
    // The signed-in user's blocked list, and the blocked messages they chose
    // to reveal this session (see `crate::blocks`).
    let blocked_users: Signal<Vec<crate::blocks::BlockedUser>> = signal(Vec::new());
    let revealed_blocked: Signal<Vec<i64>> = signal(Vec::new());
    // The composer's GIF picker, and which message's "⋯" menu is open (see
    // `popups`).
    let gif_open: Signal<bool> = signal(false);
    // The member list: `None` = automatic (shown when the window is wide
    // enough, see `members_visible`), `Some` = the header toggle's choice.
    let members_pref: Signal<Option<bool>> = signal(None);
    let msg_menu: Signal<Option<MessageKey>> = signal(None);
    // The live sidebar header's server dropdown.
    let server_menu_open: Signal<bool> = signal(false);
    crate::blocks::load(blocked_users, live_revision);
    // Live (backend) servers the signed-in user belongs to, fetched once from
    // the `#[server]` RPC after `configure_server()` has pointed the stubs at
    // a base URL. Rendered as its own section below the mock rows; see the
    // rail for why these rows are not yet interactive.
    let live_servers: Signal<Vec<crate::servers::ServerSummary>> = signal(Vec::new());
    runtime_core::spawn_then(async move { crate::backend::list_servers().await }, move |result| {
        match result {
            Ok(servers) => {
                live_servers.set(servers);
            }
            // The first authenticated backend call after a refresh. If the
            // restored token is no longer valid, this fails: clear the saved
            // session and sign the user back to the login screen with a "session
            // expired" note. Guarded by `RESTORED` so a transient blip on a
            // freshly issued token (network drop, brief 500) does NOT log a
            // working session out.
            Err(_) => {
                if crate::app::RESTORED
                    .compare_exchange(
                        true,
                        false,
                        std::sync::atomic::Ordering::SeqCst,
                        std::sync::atomic::Ordering::SeqCst,
                    )
                    .is_ok()
                {
                    crate::auth::clear_session();
                    *SESSION_NOTE
                        .lock()
                        .unwrap_or_else(|p| p.into_inner()) =
                        Some("Session expired, please log in again.".to_string());
                    authed.set(false);
                }
            }
        }
    });
    // Live-mode selection, parallel to (and independent of) the mock
    // `active_server`/`active_channel` signals. `active_live_server` is the id
    // of a *real* backend server the user tapped (None = mock path is active);
    // `live_channels` holds that server's channels, fetched on demand. Tapping
    // a mock rail row sets `active_live_server` back to None, so the two modes
    // never overlap and the mock path keeps its exact existing behaviour.
    let active_live_server: Signal<Option<i64>> = signal(None);
    let live_channels: Signal<Vec<crate::servers::ChannelSummary>> = signal(Vec::new());
    // The live channel the user tapped inside the active live server. Reset to
    // None whenever `active_live_server` changes (new live server selected, or
    // mock mode re-entered) — a channel id from a different server is stale.
    let active_live_channel: Signal<Option<i64>> = signal(None);
    crate::mentions::install_channel(active_live_channel);
    // Scrollback paging for the live message list. `load_busy` is `true` while a
    // `History { before_id }` request is in flight (gates the "Load earlier"
    // pill's tap so a double-tap can't fire a second page; the pill's label
    // goes muted while `true`). The gateway effect clears it on the
    // `WsServerMsg::History` marker frame (which arrives before the page's
    // `Message { new: false }` frames). `has_more_earlier` is set by the same
    // marker frame from the server's `has_more` field (a full page = more
    // older messages exist). Both signals are declared HERE — before the
    // gateway effect below captures them — because Rust requires a value in
    // scope at the point a closure captures it (same pattern as `notif_level`
    // etc. above).
    let load_busy: Signal<bool> = signal(false);
    let has_more_earlier: Signal<bool> = signal(true);
    // Live @mention indicator state, driven by the real backend data (the
    // mock path's `c.mentions`/`total_mentions` is its own, untouched copy).
    // `live_mentioned` maps a live channel id -> count of UNREAD messages that
    // mention the signed-in user. It is bumped by the gateway's inbound
    // `Message { mentioned_user_ids, new: true }` frames and zeroed when the
    // user opens the channel (the local "read" reset — the backend's own
    // per-channel unread-mentions is exposed via `unread_counts(server_id)`,
    // but a live client that is actively watching only needs the local count).
    // Mutating the HashMap does not trigger reactivity, so `live_mention_rev`
    // is bumped on every change and folded into the sidebar `switch` key —
    // exactly the `live_revision` idiom used for the message buffer.
    let live_mentioned: Rc<RefCell<HashMap<i64, i64>>> = Rc::new(RefCell::new(HashMap::new()));
    let live_mention_rev: Signal<u32> = signal(0);
    // Live per-channel UNREAD COUNTS from the backend, fetched alongside the
    // channel list whenever a live server is selected (`unread_counts` RPC).
    // `count` = messages not yet read; `unread_mentions` = the subset that
    // @mention the signed-in user (0..=count). This is the REAL data source
    // for the live sidebar's badges — independent of `live_mentioned` above,
    // which stays the gateway-incrementing local indicator for the currently
    // open session. Mutating the HashMap does not trigger reactivity, so
    // `live_unread_rev` is bumped on every change and folded into the
    // sidebar `switch` key — exactly the `live_mention_rev` idiom.
    let live_unread: Rc<RefCell<HashMap<i64, (i64, i64)>>> = Rc::new(RefCell::new(HashMap::new()));
    let live_unread_rev: Signal<u32> = signal(0);
    // Which live server a channel row belongs to (channel_id -> server_id),
    // filled from the entry fetch's channel list and from the `server_id`
    // every live `Message` frame carries. The rail sums `live_unread` per
    // server through it for its tile badges.
    let unread_channel_server: Rc<RefCell<HashMap<i64, i64>>> =
        Rc::new(RefCell::new(HashMap::new()));
    // A second `Rc` handle for the rail's live-section fetch closure: both
    // that `move` closure and the sidebar `switch`'s `move` render closure
    // need the map, and `Rc` is not `Copy`, so each captures its own clone
    // (the clones share the same `RefCell` — that's the point).
    let rail_unread: Rc<RefCell<HashMap<i64, (i64, i64)>>> = live_unread.clone();

    // Live typing-indicator state, keyed per live channel: the user most
    // recently seen typing in that channel, as `(user_id, display_label, gen)`.
    // `gen` is bumped on every inbound `Typing` frame for the channel; it is the
    // guard that lets a 5-second auto-clear `after_ms_detached` task
    // self-cancel — it fires only if the captured `gen` still matches the map's
    // current entry for that channel, so a newer frame (which bumps `gen`)
    // turns the older, still-pending clear into a no-op instead of wiping a
    // fresh indicator. Only one user per channel is tracked — the latest typer
    // — which matches a single "… is typing…" line (the server fans out every
    // member's typing to the whole channel audience). Mutating the `Rc` does
    // not trigger reactivity, so `live_typing_rev` is bumped on every change
    // and folded into the typing row's `switch` key (the `live_revision` idiom).
    let live_typing: Rc<RefCell<HashMap<i64, (i64, String, i64)>>> =
        Rc::new(RefCell::new(HashMap::new()));
    let live_typing_rev: Signal<u32> = signal(0);

    // Live member-roster state for the moderation panel (LIVE mode only). The
    // roster is fetched via the new backend `list_members` endpoint when a live
    // server is selected (see the rail on_touch below) and re-fetched after a
    // successful kick/role-change. `live_kick_confirm` is the two-step inline
    // confirm for a kick: None = no pending kick, Some(user_id) = "are you
    // sure?" is shown for that member's row. `live_member_error` surfaces a
    // backend authorization error (e.g. "you need moderator privileges") as
    // inline text rather than a modal.
    let live_members: Signal<Vec<crate::moderation::MemberInfo>> = signal(Vec::new());
    let live_kick_confirm: Signal<Option<i64>> = signal(None);
    // The two-step inline confirm for a ban (the ban is the more severe
    // action, so it gets its own confirm rather than sharing the kick one —
    // a mis-tap that confirms a ban is harder to undo than a mis-tap kick).
    let live_ban_confirm: Signal<Option<i64>> = signal(None);
    // The two-step inline confirm for a timeout: None = no pending timeout,
    // Some(user_id) = "Timeout? [Yes/No]" is shown for that member's row. A
    // timeout silences a member from posting for `live_timeout_duration`
    // without removing their membership (the milder of the three severities).
    let live_timeout_confirm: Signal<Option<i64>> = signal(None);
    // The chosen timeout duration in seconds, shared with the duration picker
    // the confirm branch renders. Defaults to 60s (the picker's first option)
    // so a bare Timeout tap still has a sensible duration. The picker writes
    // to this signal as the user taps an option; the confirm's "Yes" reads it.
    let live_timeout_duration: Signal<i64> = signal(60);
    let live_member_error: Signal<String> = signal(String::new());
    // Which member row's Kick/Ban/Timeout popup menu is currently open
    // (`Some(user_id)` = that member's menu; `None` = closed). A member-row
    // tap sets it; a menu entry arms the per-action confirm signal above and
    // clears this. Part of the member panel's `switch` key so the portal
    // mounts/unmounts on tap.
    let live_member_menu: Signal<Option<i64>> = signal(None);
    // Which channel row's management menu (Rename / Delete) is currently open
    // (`Some(channel_id)`; `None` = closed). A gear tap on a hovered channel
    // row sets it; the gear itself renders ONLY while the row is hovered and
    // the acting user is moderator+ (the per-row idiom `message_action_bar`
    // uses for message rows — a per-row `hovered` signal fed by `on_hover`).
    let live_chan_menu: Signal<Option<i64>> = signal(None);
    // Live presence: `user_id -> status string`. The backend broadcasts
    // `WsServerMsg::Presence` ('online' on socket auth + activity, 'away' after
    // `PRESENCE_IDLE_SECS` of no inbound frames, 'offline' on the user's last
    // socket disconnect) over the gateway, so the member panel can show a
    // per-row status dot. Mutating the `Rc` does not trigger reactivity, so
    // `live_presence_rev` is bumped on every frame and folded into the member
    // panel's `switch` key (the `live_revision` / `live_typing_rev` idiom). A
    // member with no frame yet (just after the roster loads) reads as absent
    // and is rendered as a grey "offline" dot.
    let live_presence: Rc<RefCell<HashMap<i64, String>>> =
        Rc::new(RefCell::new(HashMap::new()));
    let live_presence_rev: Signal<u32> = signal(0);

    // Friends panel (live): the panel snapshot of `list_friends`, flat + tagged
    // (`0 = incoming / 1 = outgoing / 2 = accepted`) so the panel's `switch`
    // can key on the whole vector. The ACTOR half of the server's sync path is
    // in `friends_view` (each mutating RPC re-fetches and `set()`s this); the
    // OTHER user's half is the `FriendChanged` gateway branch below, which
    // re-fetches into the same signal — the snapshot IS the rebuild key. The
    // tab selector (0 = Online, 1 = All, 2 = Pending, 3 = Add Friend) and the
    // Add Friend draft + inline server error are owned here so a panel rebuild
    // never drops the typed username.
    let friends_snap: Signal<Vec<crate::friends_view::FriendRow>> = signal(Vec::new());
    let friends_tab: Signal<u8> = signal(1);
    let friends_add_username: Signal<String> = signal(String::new());
    let friends_add_error: Signal<String> = signal(String::new());
    // Whether the Friends panel is showing in the live-DM main area (the
    // "Friends" entry at the top of the live DM column toggles it; while
    // false the main area shows the selected DM conversation as before).
    let friends_open: Signal<bool> = signal(false);

    // Realtime gateway: the signed session token authenticates the connect
    // (the backend verifies it). It rides the connect URL's `?args=` query —
    // a browser websocket cannot set request headers, so the token can't go on
    // an Authorization header here the way the REST calls do. Non-async hook;
    // call it once here. An empty token (guest, before a successful login)
    // simply gets no working socket, so the status label below shows
    // Closed/Error. Declared BEFORE the auto-enter effect below because that
    // effect sends the saved channel's initial `History` frame over the
    // gateway (same as a manual channel-row tap), and `UseSocket` is `Copy`
    // so the effect's `async move` block just captures it.
    let gateway = crate::backend::connect(
        crate::auth::current_token(),
    );

    // [Feature 16] A real account lands on its own live server, not the mock
    // demo. When the list resolves and the user has at least one live server,
    // auto-enter one of them (select it + pull its channels / roster /
    // unread), mirroring the rail live-tile enter handler. Guests have no
    // backend identity, so `list_servers` returns empty and this is a no-op —
    // they keep the mock default. A real account with zero servers stays on
    // the onboarding empty state (no live server to enter).
    //
    // Which server/channel: prefer the exact spot `crate::auth::save_last_view_*`
    // recorded the last time this account entered a live server / selected a
    // live channel (or opened a live DM) — so a refresh lands back where the
    // user left off, not wherever `list_servers` happens to put first. The key
    // is per user id, so two accounts in one browser each restore THEIR OWN
    // last view. Falls back to the first server's first text channel when
    // there's nothing saved, or the saved ids are stale (the server/channel is
    // gone or the channel isn't a text channel in this server), or the saved
    // value is unparseable.
    {
        let ls = live_servers.clone();
        let als = active_live_server.clone();
        let alc = active_live_channel.clone();
        let lch = live_channels.clone();
        let lmbrs = live_members.clone();
        let lmbr_err = live_member_error.clone();
        let lkick = live_kick_confirm.clone();
        let lbcm = live_ban_confirm.clone();
        let ltcm = live_timeout_confirm.clone();
        let jv_restore = joined_voice.clone();
        let lunread = rail_unread.clone();
        let lunread_rev = live_unread_rev.clone();
        let lunread_owner = unread_channel_server.clone();
        // The live list's scroll state re-arms for the restored channel exactly
        // as the channel-row select handler does (the pane starts "following
        // the live tail" at the bottom, and the fresh pane's `on_handle` gets
        // to capture its own scroll handle).
        let latbot = live_at_bottom.clone();
        let lhandle = live_scroll_handle.clone();
        runtime_core::spawn_then_in(
            // Anchored on the app shell: the restore writes shell-owned
            // signals (live servers, channel, member roster, unread buffer)
            // and this block runs while the shell is being built. All fetches
            // run in the future; the callback does the signal writes in the
            // same order the old body had.
            &crate::app::shell_alive(),
            async move {
                // Fetch directly rather than reading `ls.get()`: `live_servers`
                // is populated by a SEPARATE spawn_then_in'd fetch above with no
                // ordering guarantee relative to this one, so reading the signal
                // here raced it and (near-)always saw the pre-fetch empty `Vec`,
                // silently no-op'ing this whole effect. Awaiting our own fetch
                // makes the decision authoritative regardless of scheduling.
                let Ok(servers) = crate::backend::list_servers().await else {
                    return (None, None);
                };
                // The saved last view (kind 0 = server+channel, kind 1 = open DM).
                // A DM-form save carries no server preference: the channel half of
                // the restore then follows the plain first-server fallback.
                let saved = crate::auth::load_last_view();
                let saved_sid = match saved {
                    Some((0, sid, _)) => Some(sid),
                    _ => None
                };
                let Some(sid) = saved_sid
                    .filter(|id| servers.iter().any(|s| s.id == *id))
                    .or_else(|| servers.first().map(|s| s.id))
                else {
                    return (Some(servers), None); // no live servers: nothing to auto-enter
                };
                // Already entered (e.g. a rail tap beat this) — don't clobber it.
                if als.get().is_some() {
                    return (Some(servers), None);
                }
                // Fetch the unread counts BEFORE selecting the landing channel:
                // selecting it fires the channel-open effect, which reads the
                // unread buffer to offer the "N new messages" bar, so the buffer
                // must already hold the counts when that effect runs.
                let counts: Vec<crate::servers::UnreadCount> = match crate::backend::unread_counts(sid).await {
                    Ok(c) => c,
                    Err(_) => Vec::new(),
                };
                let channels = crate::backend::list_channels(sid).await;
                let members = crate::backend::list_members(sid).await;
                // A fresh browser restores an in-progress voice call without a
                // new click: ask the backend, for each of the server's voice
                // channels, whether this caller is already connected (voice_state
                // re-issues the ticket only then) and record the join below.
                let voice_restored: i64 = {
                    let mut restored = 0;
                    match &channels {
                        Ok(cs) => {
                            for c in cs {
                            if c.kind != "voice" {
                                    continue;
                            }
                            let state = crate::backend::voice_state(c.id).await;
                            let connected = match state {
                                Ok(v) => v.ticket.is_some(),
                                Err(_) => false,
                            };
                            if connected {
                                restored = c.id;
                                break;
                            }
                        }
                        }
                        Err(_) => {}
                    };
                    restored
                };
                (Some(servers), Some((sid, counts, channels, members, saved, voice_restored)))
            },
            move |fetched| {
                let (servers_opt, payload) = fetched;
                if let Some(servers) = servers_opt {
                    ls.set(servers);
                }
                let Some((sid, counts, channels, members, saved, voice_restored)) = payload else { return; };
                {
                    let buf = lunread.clone();
                    buf.borrow_mut()
                        .extend(counts.into_iter().map(|c| (c.channel_id, (c.count, c.unread_mentions))));
                    lunread_rev.set(lunread_rev.get() + 1);
                }
                if let Ok(chs) = &channels {
                    // Record which server these channels belong to, so the rail
                    // can sum the per-channel unread map into per-server tallies
                    // for its tile badges.
                    {
                        let mut own = lunread_owner.borrow_mut();
                        for c in chs.iter() {
                            own.insert(c.id, sid);
                        }
                    }
                }
                lkick.set(None);
                lbcm.set(None);
                ltcm.set(None);
                lmbr_err.set(String::new());
                lmbrs.set(Vec::new());
                if let Ok(channels) = channels {
                    let first = channels
                        .iter()
                        .find(|c| c.kind == "text")
                        .map(|c| c.id);
                    // Prefer the SAVED channel over the first text channel — but
                    // only when it belongs to the server we actually entered and
                    // is a text channel there (a deleted/renamed channel or a
                    // server change makes the saved half stale; stale halves fall
                    // back independently).
                    let saved_cid = match saved {
                        Some((0, s, c))
                            if s == sid && channels.iter().any(|ch| ch.kind == "text" && ch.id == c) =>
                            Some(c),
                        _ => None
                    };
                    lch.set(channels);
                    let chosen = saved_cid.or_else(|| first);
                    if let Some(id) = chosen {
                        alc.set(Some(id));
                        // Re-arm the live list's scroll state for the restored
                        // channel — identical to the channel-row select handler
                        // (start "following the live tail" at the bottom, and
                        // drop the old pane's captured scroll handle so the
                        // fresh pane's `on_handle` callback can capture its own).
                        latbot.set(true);
                        *lhandle.borrow_mut() = None;
                        gateway.request_history(id, None);
                    }
                }
                if let Ok(fresh) = members {
                    crate::mentions::members_loaded(sid, &fresh);
                    lmbrs.set(fresh);
                }
                if voice_restored != 0 {
                    jv_restore.set(Some((sid as u32, voice_restored as u32)));
                }
                als.set(Some(sid));
            },
        );
    }

    // A `History` request sent while the gateway is still connecting is
    // dropped (`send` returns false). After a refresh the auto-enter above
    // usually selects the restored channel before the socket opens, which
    // left that channel open with an empty pane until it was clicked again.
    // So each time the socket reaches `Open` (first connect and every
    // reconnect), ask again for the open channel's history. History frames
    // are de-duplicated by message id, so a repeat request is harmless. The
    // channel is read untracked: channel switches send their own request.
    {
        let alc = active_live_channel.clone();
        runtime_core::effect!({
            if gateway.connection_status() == server::SocketStatus::Open {
                if let Some(id) = runtime_core::Reactive::from(alc).get_untracked() {
                    gateway.request_history(id, None);
                }
            }
        });
    }

    // Profile Settings screen: a "Profile" entry in the user panel opens it as
    // a full-screen overlay (built once, shown/hidden by this signal — the same
    // toggle idiom as the DM rail). No re-mount, no rebuild of the underlying tree.
    let profile_mode: Signal<bool> = signal(false);

    // Notification Settings screen: the user panel's settings gear opens it as
    // a full-screen overlay, the same build-once/toggle idiom as `profile_mode`.
    let notif_mode: Signal<bool> = signal(false);

    // Keyboard Shortcuts overlay: the user panel's '?' icon opens it as a
    // full-screen overlay, the same build-once/toggle idiom as `profile_mode`.
    let shortcuts_mode: Signal<bool> = signal(false);

    // Direct Messages are LIVE only (see the `live_dm_*` state below); the mock
    // DM screen and its state were removed with it.

    // Reaction state (`reactions` / `reaction_rev` / `picker`) is declared up
    // with the live state before `gateway_incoming_effect` — see that block.

    // Reply context for the channel composer: `Some((author, snippet))` while a
    // message row's hover "Reply" button is composing a reply (the
    // `ReplyPreviewBar` strip reads it); `None` while not. `PinConfirmToast`'s
    // `visible` flag, flashed by the "Pin message" overflow-menu entry.
    let reply_ctx: Signal<Option<(String, String)>> = signal(None);
    // The wire id of the message the composer is replying to. Set by a row's
    // Reply action (from its `MessageKey`) and read by `do_send` (below) to
    // attach it to the outbound `Send` frame; cleared after a successful send
    // and by the preview bar's "×". Kept separate from `reply_ctx` (the display
    // author + snippet) so the server needs only the id, not the display text.
    let reply_target: Signal<Option<i64>> = signal(None);
    let pin_visible: Signal<bool> = signal(false);
    // Pinned-messages panel state (LIVE / backend). `pinned_panel_open` is the
    // full-screen overlay's show flag; `pinned_messages` the fetched list;
    // `pinned_count` the header badge value; `pinned_revision` the rebuild
    // trigger (bumped after every list/count mutation); `pinned_error` a
    // rejection surfaced in the panel body. The header pin icon opens the
    // panel and fetches the list; each row's Unpin button updates the count
    // and list (and bumps `pinned_revision`) after a backend round trip.
    let pinned_panel_open: Signal<bool> = signal(false);
    let pinned_messages: Signal<Vec<crate::pins::PinnedMessage>> = signal(Vec::new());
    let pinned_count: Signal<i64> = signal(0);
    let pinned_revision: Signal<u32> = signal(0);
    let pinned_error: Signal<String> = signal(String::new());

    // --- live (backend) DM state -------------------------------------------
    // Parallel to (and independent of) the mock `dm_*` state above, and to the
    // `live_servers`/`live_channels` live-mode idiom. A separate, new entry
    // point: `live_dm_mode` toggles its own full-screen overlay region, and
    // the mock DM screen is left untouched.
    // `live_dms` holds the fetched conversation list (populated on first open
    // via `spawn_then_in` calling `list_dms`); `live_dm_active` the selected DM
    // channel id (None = none); `live_dm_messages`/`live_dm_revision` the
    // fetched history buffer + its rebuild counter (the `revision` bump is the
    // rebuild trigger, the same idiom as `live_messages`/`live_revision`).
    let live_dm_mode: Signal<bool> = signal(false);
    let live_dms: Signal<Vec<crate::dms::Dm>> = signal(Vec::new());
    let live_dm_active: Signal<Option<i64>> = signal(None);
    let live_dm_messages: Rc<RefCell<Vec<(String, String, i64, Option<i64>)>>> =
        Rc::new(RefCell::new(Vec::new()));
    let live_dm_revision: Signal<u32> = signal(0);
    // The "start a new DM" draft (a numeric user id), owned here so the typed
    // value survives a list rebuild (when `start_dm` lands, `live_dms` is
    // updated and the list `switch` re-creates its rows — an in-row signal
    // would drop the draft at exactly that moment).
    // --- friends panel (live) ----------------------------------------------
    // The "Friends" entry at the TOP of the live DM list column (see the
    // `friends_entry` splice in `live_dm_view::live_dm_list`) + the panel
    // itself (built once in app_shell scope; see `friends_panel` below its
    // render site) + the `on_message` callback above. `friends_open` toggles
    // which of the two the DM screen's main area shows. Both the entry and
    // the panel are `Rc<dyn Fn() -> Element>` factories (`Element` is not
    // `Clone`; the live DM list's rows rebuild on every `live_dms` change, so
    // the entry must be re-buildable inside that `Fn` render). The signals the
    // factories touch are cloned into locals first (a `move` factory must own
    // them; the clones share the same backing cells, so a `.set` from inside
    // reaches the panes exactly as on the canonical names).
    let friends_open_entry = friends_open.clone();
    let friends_add_username_entry = friends_add_username.clone();
    let friends_add_error_entry = friends_add_error.clone();
    let friends_snap_entry = friends_snap.clone();
    let friends_entry = Rc::new(
        move || ui! {
            view(
                style = StyleRules {
                    height: Some(px(40.0)),
                    margin_left: Some(px(8.0)),
                    margin_right: Some(px(8.0)),
                    margin_bottom: Some(px(6.0)),
                    padding_left: Some(px(10.0)),
                    padding_right: Some(px(10.0)),
                    align_items: Some(AlignItems::Center),
                    flex_direction: Some(FlexDirection::Row),
                    gap: Some(px(8.0)),
                    background: Some(col(BG_SIDEBAR)),
                    ..rounded(8.0)
                },
                test_id = "friends-entry",
            ) {
                icon(USERS).color(|| theme::live(TEXT_MUTED)).size(18.0)
                text(
                    style = StyleRules {
                        font_size: Some(px(14.0)),
                        font_weight: Some(FontWeight::SemiBold),
                        color: Some(col(TEXT)),
                        ..Default::default()
                    },
                ) { "Friends".to_string() }
            }
            .on_touch(move |ev| {
                if ev.phase == TouchPhase::Ended {
                    let now_open = !friends_open_entry.get();
                    friends_open_entry.set(now_open);
                    if now_open {
                        mobile::show(mobile::Pane::Chat);
                    }
                    if now_open {
                        // On open: reset the Add Friend draft + error (the same
                        // per-open reset the join/create modals apply to their
                        // fields) and re-fetch the relationship list so the
                        // panel reflects the backend's current state
                        // immediately.
                        friends_add_username_entry.set(String::new());
                        friends_add_error_entry.set(String::new());
                        let snap = friends_snap_entry.clone();
                        runtime_core::spawn_then_in(
                            // Anchored on the app shell: the friends snapshot
                            // is shell-owned state and this handler rebuilds
                            // the entry panel that owns it.
                            &crate::app::shell_alive(),
                            async move {
                                Some(crate::backend::list_friends().await)
                            },
                            move |fetched| {
                                if let Some(Ok(list)) = fetched {
                                    snap.set(crate::friends_view::snapshot(list));
                                }
                            },
                        );
                    }
                }
                TouchResponse::CONSUMED
            })
        },
    );
    let live_dm_new_id: Signal<String> = signal(String::new());
    // Friends panel's "Message" action: open/create the live DM with `uid`
    // through the EXISTING DM functions (mirrors `live_dm_new_row`'s start:
    // `start_dm` is idempotent, the returned channel id is selected, history
    // is fetched + the revision bumped so the conversation pane renders, and
    // `live_dm_mode` flips on so the panel is on screen). Owned here (app_shell
    // scope) and handed to `friends_screen` via `on_message`; a `Rc<dyn Fn>` so
    // each row's closure captures only a `Copy` uid + this shared handle.
    let live_dm_msgs_rc = live_dm_messages.clone();
    let friends_open_panel = friends_open.clone();
    let on_dm_message: Rc<dyn Fn(i64)> = Rc::new(
        move |uid: i64| {
            let dms_sig = live_dms.clone();
            let act = live_dm_active.clone();
            let buf = live_dm_msgs_rc.clone();
            let rev = live_dm_revision.clone();
            let mode = live_dm_mode.clone();
            runtime_core::spawn_then_in(
                // Anchored on the app shell: the DM signals (list, active,
                // history buffer, revision, mode) live there and this handler
                // can rebuild the Friends panel. start_dm and the history
                // fetch run in the future; the callback does the writes in the
                // same order.
                &crate::app::shell_alive(),
                async move {
                    let dm = crate::backend::start_dm(uid).await;
                    let history = match &dm {
                        Ok(d) => Some(crate::backend::list_dm_messages(d.channel_id, None).await),
                        Err(_) => None,
                    };
                    (dm, history)
                },
                move |started| {
                    let (dm, history) = started;
                    match dm {
                        Ok(dm) => {
                            mode.set(true);
                            // Message closes the Friends panel so the DM
                            // conversation the panel opened becomes visible
                            // (the panel shares the live-DM screen's main
                            // area; leaving it open would bury the DM).
                            friends_open_panel.set(false);
                            let dm_id = dm.channel_id;
                            if !dms_sig.get().iter().any(|d| d.channel_id == dm_id) {
                                let mut list = dms_sig.get();
                                list.insert(0, dm);
                                dms_sig.set(list);
                            }
                            act.set(Some(dm_id));
                            crate::auth::save_last_view_dm(dm_id);
                            if let Some(Ok(msgs)) = history {
                                buf.borrow_mut().clear();
                                buf.borrow_mut()
                                    .extend(msgs.into_iter().map(|msg| (
                                        msg.author_username,
                                        msg.content,
                                        msg.created_at,
                                        msg.edited_at,
                                    )));
                                rev.set(rev.get() + 1);
                            }
                        }
                        Err(_) => {
                            // A failed start leaves the selection untouched.
                        }
                    }
                },
            );
        },
    );
    // Refresh restore: when the persisted per-user last view is the DM form,
    // re-open the DM panel on THAT conversation — the same state a live-DM
    // row tap sets (`live_dm_active` + fetched history + revision bump), so
    // the user lands with the conversation's messages visible and no click.
    // Validate against the freshly fetched list first: a deleted conversation
    // or one the user lost access to is ignored (falls back to the closed
    // panel + the server fallback the auto-enter effect already applied).
    {
        let saved = crate::auth::load_last_view();
        let mode = live_dm_mode.clone();
        let list = live_dms.clone();
        let act = live_dm_active.clone();
        let buf = live_dm_messages.clone();
        let rev = live_dm_revision.clone();
        runtime_core::spawn_then_in(
            // Anchored on the app shell: the restore writes shell-owned DM
            // signals (list, active, mode, history buffer, revision).
            &crate::app::shell_alive(),
            async move {
                let Some((kind, dm_id, _)) = saved.filter(|(k, _, _)| *k == 1) else { return (None, None); };
                if kind != 1 {
                    return (None, None);
                }
                let Ok(dms_list) = crate::backend::list_dms().await else { return (None, None); };
                if !dms_list.iter().any(|d| d.channel_id == dm_id) {
                    return (None, None); // stale saved DM: keep the default (closed panel)
                }
                (Some(dms_list), Some((dm_id, crate::backend::list_dm_messages(dm_id, None).await)))
            },
            move |fetched| {
                let (dms_list, payload) = fetched;
                if let Some(list_) = dms_list {
                    list.set(list_);
                    if let Some((dm_id, history)) = payload {
                        act.set(Some(dm_id));
                        mode.set(true);
                        // History: identical to the row's `live_dm_row` select handler
                        // (clear + refill the one-conversation buffer, bump the rebuild
                        // counter) — the fetch is the click path's fetch.
                        if let Ok(msgs) = history {
                            buf.borrow_mut().clear();
                            buf.borrow_mut().extend(msgs.into_iter().map(|m| {
                                let body = crate::sticker_msgs::dm_body(m.message_id, m.sticker.as_ref(), &m.content);
                                (m.author_username, body, m.created_at, m.edited_at)
                            }));
                            rev.set(rev.get() + 1);
                        }
                    }
                }
            },
        );
    }

    // Live "Invite People" flow (real backend, live mode only): the `USER_PLUS`
    // action in the live channel header opens this overlay, which mints a real
    // invite via `crate::backend::create_invite` against `active_live_server` and shows
    // the resulting code in `InviteLinkDisplay` (whose Copy button now writes
    // the link to the system clipboard). `live_invite_code` holds the freshly
    // minted code (None until created); `live_invite_error` carries a backend
    // rejection message. Built once here, painted last (full-screen overlay
    // idiom), inert outside live mode (no header action to open
    // it, and `active_live_server` is None when a mock server is active).
    let live_invite_mode: Signal<bool> = signal(false);
    let live_invite_code: Signal<Option<String>> = signal(None);
    let live_invite_error: Signal<String> = signal(String::new());

    // [Feature 10] Notification wiring. `notif_level` (all/mentions/nothing) is
    // the single source of truth shared with the `UserSettings` Notifications
    // tab — seeded from localStorage (falling back to 0 = all) so a user who
    // last picked "Nothing" isn't flooded before re-confirming their choice.
    // The three transient signals drive the top-right in-app toast, read
    // reactively by `notification_toast::notification_toast` (built once at the
    // root). Declared HERE — before the gateway effect below captures them —
    // because Rust requires a value in scope at the point a closure captures
    // it (the effect reads them inside its `move |frame|` arm).
    let notif_level: Signal<u32> =
        signal(crate::notify::load_mode().unwrap_or(crate::notify::ALL_MESSAGES));
    let notif_toast_visible: Signal<bool> = signal(false);
    let notif_toast_title: Signal<String> = signal(String::new());
    let notif_toast_body: Signal<String> = signal(String::new());
    // --- Live channel management (create / rename / delete) -----------------
    // Only active in live mode: the `server_id` for every call is read from
    // `active_live_server` at submit time (the modals are built once and live
    // across re-opens, so a `None` server is a no-op). The three modals reuse
    // the build-once/toggle backdrop idiom of `join_modal.rs`; the live channel
    // list they refresh is the same `live_channels` the live sidebar renders,
    // so a successful op re-fetches `list_channels` and the sidebar's `switch`
    // (keyed on the channel fingerprint) rebuilds with the new rows. There is
    // no client-side permission logic — the backend decides and its message is
    // surfaced inline by the modal on failure.
    let cc_open: Signal<bool> = signal(false);
    let cc_name: Signal<String> = signal(String::new());
    let cc_kind: Signal<String> = signal("text".to_string());
    let cc_busy: Signal<bool> = signal(false);
    let cc_err: Signal<String> = signal(String::new());
    let rc_open: Signal<bool> = signal(false);
    let rc_cid: Signal<Option<i64>> = signal(None);
    let rc_name: Signal<String> = signal(String::new());
    let rc_busy: Signal<bool> = signal(false);
    let rc_err: Signal<String> = signal(String::new());
    let dc_open: Signal<bool> = signal(false);
    let dc_cid: Signal<Option<i64>> = signal(None);
    let dc_name: Signal<String> = signal(String::new());
    let dc_busy: Signal<bool> = signal(false);
    let dc_err: Signal<String> = signal(String::new());
    // --- "Invite People" (mint a server invite) ------------------------------
    // LIVE mode only: the USERS icon in the live sidebar header opens this
    // full-screen overlay. `server_id` is `active_live_server` (read at submit
    // time, `None` outside live mode = a no-op, the same inert-outside-live
    // idiom as the channel-management modals above). `expiry` is the selected
    // option (0 = 30 min, 1 = 1 day, 2 = never), `created` / `created_err` are
    // the RPC outcome; on a successful mint the modal switches to the
    // copy-the-link view. All four state signals are owned here so the modal
    // survives sidebar rebuilds, and reset on re-open (see the header trigger
    // below).
    let invite_mode: Signal<bool> = signal(false);
    let invite_expiry: Signal<usize> = signal(0);
    let invite_created: Signal<Option<discord_server::invites::Invite>> = signal(None);
    let invite_err: Signal<String> = signal(String::new());
    // --- Live Server Settings (rename / icon / add member / transfer) --------
    // LIVE mode only: the gear in the live sidebar's header opens this full-screen
    // overlay. `server_id` is `active_live_server` (read at submit time, `None`
    // outside live mode = a no-op, the same inert-outside-live idiom as the
    // channel-management modals above). `name`/`icon`/`new_owner_id` are the
    // inputs, seeded from the active live server on open; `add_member_user_id`
    // seeds the add-member section; `busy`/`error` are the RPC state;
    // `servers` is re-fetched by the panel on any successful op so the rail's
    // live section shows the new name/icon. The panel shows only the sections
    // the user's permissions allow; the backend enforces them.
    let ss_open: Signal<bool> = signal(false);
    let ss_name: Signal<String> = signal(String::new());
    let ss_icon: Signal<String> = signal(String::new());
    let ss_owner: Signal<String> = signal(String::new());
    // Add-member section input: the numeric user id. Seeded on open, below,
    // like `ss_owner`.
    let ss_add_user_id: Signal<String> = signal(String::new());
    let ss_busy: Signal<bool> = signal(false);
    let ss_err: Signal<String> = signal(String::new());

    // --- "Create a Server" reactive plumbing -------------------------------
    // `create_open` gates the overlay; `create_name` is the typed name, and
    // `create_error` / `create_busy` are the inline rejection text and
    // in-flight guard the modal switches on. Owned here (app_shell scope) and
    // reset per-open by whoever opens the modal.
    let create_open: Signal<bool> = signal(false);
    let create_name: Signal<String> = signal(String::new());
    let create_error: Signal<String> = signal(String::new());
    let create_busy: Signal<bool> = signal(false);

    // --- "Join a Server" (redeem an invite code) ---------------------------
    // The rail's green "+" opens the Create modal; the Create modal's
    // "Have an invite already? Join a Server" link opens this one. The
    // modal's state lives here in `app_shell` scope so it
    // survives rail rebuilds; `join_open` gates the overlay, `join_code` is the
    // typed code, `join_result`/`join_error`/`join_busy` are the three state
    // signals the modal switches on (the `invite_modal.rs` ownership idiom).
    // On a successful redeem the backend membership is persisted, so we
    // re-fetch `live_servers` (the same RPC the rail's live section already
    // uses) to make the newly-joined server appear without a reload.
    let join_open: Signal<bool> = signal(false);
    let join_code: Signal<String> = signal(String::new());
    let join_result: Signal<Option<discord_server::invites::RedeemResult>> = signal(None);
    let join_error: Signal<String> = signal(String::new());
    let join_busy: Signal<bool> = signal(false);

    // Everything the section builders below read, gathered once.
    let s = ShellState {
        user_popup: user_popup.clone(),
        blocked_users: blocked_users.clone(),
        server_menu_open: server_menu_open.clone(),
        gif_open: gif_open.clone(),
        members_pref: members_pref.clone(),
        msg_menu: msg_menu.clone(),
        revealed_blocked: revealed_blocked.clone(),
        user_profile: user_profile.clone(),
        live_collapsed: live_collapsed.clone(),
        create_open: create_open.clone(),
        create_name: create_name.clone(),
        create_error: create_error.clone(),
        create_busy: create_busy.clone(),
        join_open: join_open.clone(),
        join_code: join_code.clone(),
        join_result: join_result.clone(),
        join_error: join_error.clone(),
        join_busy: join_busy.clone(),
        active_live_channel: active_live_channel.clone(),
        active_live_server: active_live_server.clone(),
        active_server: active_server.clone(),
        attach_busy: attach_busy.clone(),
        attach_error: attach_error.clone(),
        attach_next_key: attach_next_key.clone(),
        authed: authed.clone(),
        cc_busy: cc_busy.clone(),
        cc_err: cc_err.clone(),
        cc_kind: cc_kind.clone(),
        cc_name: cc_name.clone(),
        cc_open: cc_open.clone(),
        collapsed: collapsed.clone(),
        composer: composer.clone(),
        dc_busy: dc_busy.clone(),
        dc_cid: dc_cid.clone(),
        dc_err: dc_err.clone(),
        dc_name: dc_name.clone(),
        dc_open: dc_open.clone(),
        deafened: deafened.clone(),
        camera: camera.clone(),
        screen_share: screen_share.clone(),
        emoji_open: emoji_open.clone(),
        friends_add_error: friends_add_error.clone(),
        friends_add_username: friends_add_username.clone(),
        friends_entry: friends_entry.clone(),
        friends_open: friends_open.clone(),
        friends_snap: friends_snap.clone(),
        friends_tab: friends_tab.clone(),
        gateway: gateway.clone(),
        has_more_earlier: has_more_earlier.clone(),
        invite_created: invite_created.clone(),
        invite_err: invite_err.clone(),
        invite_expiry: invite_expiry.clone(),
        invite_mode: invite_mode.clone(),
        joined_voice: joined_voice.clone(),
        live_voice_roster: live_voice_roster.clone(),
        live_voice_rev: live_voice_rev.clone(),
        voice_error: voice_error.clone(),
        voice_tile_menu: voice_tile_menu.clone(),
        share_viewer_open: share_viewer_open.clone(),
        share_dialog_open: share_dialog_open.clone(),
        voice_stage: voice_stage.clone(),
        share_watch: share_watch.clone(),
        live_at_bottom: live_at_bottom.clone(),
        live_attachments: live_attachments.clone(),
        live_ban_confirm: live_ban_confirm.clone(),
        live_chan_menu: live_chan_menu.clone(),
        live_channels: live_channels.clone(),
        live_delete_confirm: live_delete_confirm.clone(),
        live_dm_active: live_dm_active.clone(),
        live_dm_messages: live_dm_messages.clone(),
        live_dm_mode: live_dm_mode.clone(),
        live_dm_new_id: live_dm_new_id.clone(),
        live_dm_revision: live_dm_revision.clone(),
        live_dms: live_dms.clone(),
        live_edit_text: live_edit_text.clone(),
        live_editing: live_editing.clone(),
        live_invite_code: live_invite_code.clone(),
        live_invite_error: live_invite_error.clone(),
        live_invite_mode: live_invite_mode.clone(),
        live_kick_confirm: live_kick_confirm.clone(),
        live_member_error: live_member_error.clone(),
        live_member_menu: live_member_menu.clone(),
        live_members: live_members.clone(),
        live_mention_rev: live_mention_rev.clone(),
        live_mentioned: live_mentioned.clone(),
        live_messages: live_messages.clone(),
        live_presence: live_presence.clone(),
        live_presence_rev: live_presence_rev.clone(),
        live_revision: live_revision.clone(),
        live_scroll_handle: live_scroll_handle.clone(),
        live_servers: live_servers.clone(),
        live_timeout_confirm: live_timeout_confirm.clone(),
        live_timeout_duration: live_timeout_duration.clone(),
        live_typing: live_typing.clone(),
        live_typing_rev: live_typing_rev.clone(),
        live_unread: live_unread.clone(),
        live_unread_rev: live_unread_rev.clone(),
        load_busy: load_busy.clone(),
        member_panel_width: member_panel_width.clone(),
        muted: muted.clone(),
        notif_level: notif_level.clone(),
        notif_mode: notif_mode.clone(),
        notif_toast_body: notif_toast_body.clone(),
        notif_toast_title: notif_toast_title.clone(),
        notif_toast_visible: notif_toast_visible.clone(),
        on_dm_message: on_dm_message.clone(),
        pending_attachment: pending_attachment.clone(),
        picker: picker.clone(),
        pin_visible: pin_visible.clone(),
        pinned_count: pinned_count.clone(),
        pinned_error: pinned_error.clone(),
        pinned_messages: pinned_messages.clone(),
        pinned_panel_open: pinned_panel_open.clone(),
        pinned_revision: pinned_revision.clone(),
        profile_mode: profile_mode.clone(),
        rail_unread: rail_unread.clone(),
        unread_channel_server: unread_channel_server.clone(),
        rc_busy: rc_busy.clone(),
        rc_cid: rc_cid.clone(),
        rc_err: rc_err.clone(),
        rc_name: rc_name.clone(),
        rc_open: rc_open.clone(),
        reaction_rev: reaction_rev.clone(),
        reactions: reactions.clone(),
        reply_ctx: reply_ctx.clone(),
        reply_target: reply_target.clone(),
        send_failed: send_failed.clone(),
        shortcuts_mode: shortcuts_mode.clone(),
        sidebar_width: sidebar_width.clone(),
        ss_add_user_id: ss_add_user_id.clone(),
        ss_busy: ss_busy.clone(),
        ss_err: ss_err.clone(),
        ss_icon: ss_icon.clone(),
        ss_name: ss_name.clone(),
        ss_open: ss_open.clone(),
        ss_owner: ss_owner.clone(),
        user_status: user_status.clone(),
        status_menu,
    };
    // Before any section builds its rows: they read `popups::msg_menu`.
    let popups::PopupsParts { catcher_el: popup_catcher_el, exclusive_el: popup_exclusive_el } = popups::build(&s);

    let gateway_effects::GatewayEffectsParts { gateway_incoming_effect, mention_reset_effect } = gateway_effects::build(&s);
    let rail::RailParts { rail_style, rail_top, rail_list } = rail::build(&s);
    // Android's Back button and gesture go back inside the app instead of closing it.
    // The listed dialogs close first, exactly as their own close buttons do.
    mobile::install_back(profile_mode, notif_mode, live_dm_mode, s.ss_open, vec![
        popups::opt(crate::channel_permissions::open_signal()),
        popups::opt(crate::notif_menu::open_signal()),
        // The crop dialog's close also releases its object URL.
        popups::Entry {
            open: Rc::new(|| crate::avatar_crop::open_signal().get().is_some()),
            close: Rc::new(crate::avatar_crop::close),
        },
        popups::flag(s.status_menu),
        popups::flag(s.server_menu_open),
        popups::flag(s.share_dialog_open),
        popups::flag(s.share_viewer_open),
        popups::flag(s.invite_mode),
        popups::flag(s.join_open),
        popups::flag(s.create_open),
        popups::flag(s.cc_open),
        popups::flag(s.rc_open),
        popups::flag(s.dc_open),
    ]);
    let modals::ModalsParts { join_el, create_el, cc_el, rc_el, dc_el, invite_el, ss_el, viewer_el, dialog_el } = modals::build(&s);
    let channel_perms_el = crate::channel_permissions::dialog();
    let notif_menu_el = crate::notif_menu::dialog();
    let avatar_crop_el = crate::avatar_crop::dialog();
    let user_popups::UserPopupsParts { user_popup_el } = user_popups::build(&s);
    let sidebar::SidebarParts { sidebar } = sidebar::build(&s);
    let messages::MessagesParts { header, sent_messages, typing_row, unread_bar } = messages::build(&s);
    let composer::ComposerParts { composer_area } = composer::build(&s);
    let member_list::MemberListParts { members_switch } = member_list::build(&s);

    // On a phone the chat column gives way to the channel list (see `mobile`).
    // Not inside an extra view: the stage is a full-size absolute layer, and on Android a percentage resolves against the
    // direct parent, so a zero-size wrapper made it 0x0 there.
    let voice_stage_el = ui! {
        VoiceStage(
            stage = voice_stage,
            joined = joined_voice,
            rev = live_voice_rev,
            muted = muted,
            deafened = deafened,
            camera = camera,
            screen_share = screen_share,
            err = voice_error,
            viewer_open = share_viewer_open,
            share_dialog = share_dialog_open,
            watch = share_watch,
            channels = live_channels,
            roster = live_voice_roster.clone(),
        )
    };
    let main_style = move || StyleRules {
        flex_grow: Some(grow(if mobile::hidden(mobile::Pane::Chat) { 0.0 } else { 1.0 })),
        width: mobile::hidden(mobile::Pane::Chat).then(|| px(0.0)),
        // Without this a long message's min-content width would squeeze the
        // member list instead of wrapping.
        min_width: Some(px(0.0)),
        background: Some(col(BG_MAIN)),
        flex_direction: Some(FlexDirection::Column),
        overflow: Some(Overflow::Hidden),
        position: Some(Position::Relative),
        ..Default::default()
    };
    let overlays::OverlaysParts { profile_region, instance_region, notif_region, shortcuts_region, live_dm_region, live_invite_region } = overlays::build(&s);

    // --- "jump to bottom" scroll tracking ---------------------------------
    // The floating "Jump to bottom" pill only appears while the reader has
    // scrolled UP away from the newest messages. The `scroll_view`'s `on_scroll`
    // callback reports the raw offset, so the two heights needed to test
    // "how far from the bottom?" are read live from bound `ViewHandle`s each
    // time (the same idiom as the website shell's scroll-spy: `absolute_frame()`
    // is a Backend-trait primitive, uniform across backends, `None` until the
    // first layout pass). `show` is a dumb `Signal<bool>` the component renders
    // against — no derived-height signals to keep in sync.
    let msg_show_jump: Signal<bool> = signal(false);
    let msg_scroll_ref: Ref<ScrollViewHandle> = Ref::<ScrollViewHandle>::new();
    let msg_viewport_ref: Ref<ViewHandle> = Ref::<ViewHandle>::new();
    let msg_content_ref: Ref<ViewHandle> = Ref::<ViewHandle>::new();
    jump::install(msg_scroll_ref, msg_content_ref);
    // Recompute "away from bottom?" from the live measured sizes. `on_scroll`
    // only delivers the offset, so read the content column and the scroll
    // viewport boxes here; both are read on every scroll, which also refreshes
    // the state after a channel switch (the `when` content rebuild resets the
    // scroll offset, firing a fresh `on_scroll`). The closure is wrapped in `Rc`
    // so it can be shared by the `on_scroll` handler and the post-layout nudge
    // without being moved into both.
    let msg_recompute_jump: Rc<dyn Fn(f32)> = Rc::new({
        let show = msg_show_jump;
        let viewport_ref = msg_viewport_ref;
        let content_ref = msg_content_ref;
        move |scroll_y: f32| {
            let viewport_h = viewport_ref
                .with(|v| v.absolute_frame().map(|r| r.height))
                .flatten()
                .unwrap_or(0.0);
            let content_h = content_ref
                .with(|v| v.absolute_frame().map(|r| r.height))
                .flatten()
                .unwrap_or(0.0);
            // "At the bottom" ⇔ the reader's viewport bottom reaches (or
            // passes) the content bottom. Away ⇔ there's a visible gap of more
            // than ~48px of unread content below. Guard `content_h <= viewport_h`
            // (no scroll possible ⇒ always "at the bottom" ⇒ hide).
            let away = viewport_h > 0.0
                && content_h > viewport_h
                && scroll_y + viewport_h < content_h - 48.0;
            show.set(away);
        }
    });
    // First read happens before the column has laid out (`absolute_frame()` is
    // `None` then), so it reads "at the bottom" (content_h 0) — the correct
    // pill-hidden state. Nudge once after layout so the measured sizes settle
    // even if the reader's initial offset is non-zero (e.g. a channel that
    // restores a scroll position). A dropped `after_animation_frame` handle
    // cancels its callback, so this is a detached 50 ms timer.
    after_ms_detached(50, {
        let r = msg_recompute_jump.clone();
        move || r(0.0)
    });
    // The floating pill. `msg_show_jump` is driven by the scroll tracking above
    // (only `true` while the reader is away from the newest messages). `on_jump`
    // scrolls the message list back to the bottom — `ScrollViewHandle` has no
    // `scroll_to_bottom`, but the web backend's `scroll_to` clamps `scrollTop` to
    // the scrollable range, so a large `y` lands exactly on the last message.
    // Follow the newest message: after each list update, scroll to the
    // bottom when the reader was already there (the jump pill hidden), when
    // they just sent something (`request_scroll_to_latest`), or when the
    // channel changed. A reader scrolled up into history stays put.
    let follow_el = {
        let scroll = msg_scroll_ref.clone();
        let away = msg_show_jump;
        let last_channel: Rc<Cell<Option<(Option<i64>, u32)>>> = Rc::new(Cell::new(None));
        let render =
            move |key: &(u32, u32, Option<i64>, u32)| -> Element {
                let (_, _, live_cid, mock_cid) = key;
                let channel = (*live_cid, *mock_cid);
                let switched = last_channel.replace(Some(channel)) != Some(channel);
                let forced = FOLLOW_LATEST.with(|f| f.replace(false));
                // Detached timers: a dropped `after_animation_frame` handle
                // cancels its callback. The first pass runs once the rebuilt
                // list has laid out; a channel open or a send gets a second
                // pass for rows that settle late.
                // A jump to a search result does its own scrolling.
                if jump::target().is_none() && (switched || forced || !away.get()) {
                    let passes: &[i32] = if switched || forced { &[30, 300] } else { &[30] };
                    for &ms in passes {
                        let scroll = scroll.clone();
                        let away_t = away.clone();
                        runtime_core::after_ms_detached(ms, move || {
                            // Re-read the flag when the pass FIRES: a reader who
                            // scrolled up into history while the pass was queued
                            // must stay put, so a stale pass is a no-op.
                            if !away_t.get() {
                                scroll.with(|h| h.scroll_to(0.0, 1_000_000.0));
                            }
                        });
                    }
                }
                ui! { view(style = StyleRules { width: Some(px(0.0)), height: Some(px(0.0)), ..Default::default() }) {} }
            };
        ui! {
            match (live_revision.get(), revision.get(), active_live_channel.get(), active_channel.get()) {
                key => {{ (render)(&key) }},
            }
        }
    };
    let msg_scroll_handle = msg_scroll_ref.clone();
    let msg_jump_el = JumpToBottomButton(
        msg_show_jump.clone(),
        Rc::new(move || {
            msg_scroll_handle.with(|h| h.scroll_to(0.0, 1_000_000.0));
        }),
    );

    // Phones: a swipe right from the chat's left edge goes back to the channel list.
    let swipe_back = mobile::swipe_back_edge("chat-swipe-back", || mobile::show(mobile::Pane::List));
    ui! {
        view(style = StyleRules {
            width: Some(pct(100.0)),
            height: Some(pct(100.0)),
            background: Some(col(BG_MAIN)),
            flex_direction: Some(FlexDirection::Row),
            // Positioned ancestor for the full-screen Profile overlay, so
            // `Position::Absolute` children anchor to the whole window.
            position: Some(Position::Relative),
            overflow: Some(Overflow::Hidden),
            ..Default::default()
        }) {
            // The rail and channel list; on a phone they fill the window
            // while the list pane shows and fold away while the chat does.
            view(style = move || StyleRules {
                flex_direction: Some(FlexDirection::Row),
                flex_shrink: Some(grow(0.0)),
                flex_grow: Some(grow(if mobile::is_phone() && !mobile::hidden(mobile::Pane::List) { 1.0 } else { 0.0 })),
                width: mobile::hidden(mobile::Pane::List).then(|| px(0.0)),
                overflow: Some(Overflow::Hidden),
                ..Default::default()
            }) {
                view(style = rail_style) { rail_top rail_list gateway_incoming_effect mention_reset_effect }
                sidebar
                // Drag handle on the channel sidebar's right edge: dragging it
                // left/right resizes `sidebar_width` (right = grow, so sign `+1`).
                resize_handle(sidebar_width, 1.0, "resize-sidebar")
            }
            view(style = main_style) {
                header
                // `Position::Relative` wrapper around the scroll surface: it
                // tightly wraps the `scroll_view` (which fills it via
                // `flex_grow`), so its measured box is the visible scroll
                // viewport — the "bottom" the pill measures against. The floating
                // pill is anchored here (a sibling of the scroll surface, so it
                // does NOT scroll with content).
                view(style = StyleRules {
                    position: Some(Position::Relative),
                    flex_grow: Some(grow(1.0)),
                    overflow: Some(Overflow::Hidden),
                    ..Default::default()
                }) {
                    // Content column: a plain (non-`flex_grow`) column that sizes
                    // to its content, so its measured height is the total
                    // scrollable height. The `sent_messages` switch is the only
                    // real child (the graveyard WelcomeBanner is gone).
                    scroll_view(style = StyleRules {
                        flex_grow: Some(grow(1.0)),
                        ..Default::default()
                    }, test_id = "msg-scroll") {
                        view(style = StyleRules {
                            flex_direction: Some(FlexDirection::Column),
                            ..Default::default()
                        }) {
                            sent_messages
                        }.bind(msg_content_ref)
                    }
                        .bind(msg_scroll_ref)
                        .on_scroll({
                            let recompute = msg_recompute_jump.clone();
                            move |_x, y| recompute(y)
                        })
                    // Floating "Jump to bottom" pill (anchored to this wrapper);
                    // shown only while the reader is away from the newest
                    // messages.
                    msg_jump_el
                    follow_el
                    // "N new messages since …" over the top of the list.
                    unread_bar
                }.bind(msg_viewport_ref)
                typing_row
                // Positioning ancestor for the @-mention dropdown and the
                // emoji popover (both anchor above the input via
                // `Position::Absolute`). A Column so the in-flow
                // staged-attachment chip stacks directly above the composer row.
                composer_area
                voice_stage_el
                // Swipe right from the left edge: back to the channel list (phones only).
                swipe_back
            }
            // Drag handle on the member panel's left edge: dragging it left
            // resizes `member_panel_width` (left = grow, so sign `-1`).
            // The member list and its drag handle, collapsed to nothing while
            // hidden (the header toggle, or automatically on narrow windows).
            // On a phone the list slides over the chat from the right, with
            // a dimmed strip to its left that closes it.
            view(style = move || {
                let shown = members_visible(members_pref);
                // A phone or a tablet: the list slides over the chat (a column beside it only where there is room).
                let phone = mobile::members_overlay();
                StyleRules {
                    flex_direction: Some(FlexDirection::Row),
                    width: if !shown { Some(px(0.0)) } else if phone { Some(pct(100.0)) } else { None },
                    height: phone.then(|| pct(100.0)),
                    position: phone.then_some(Position::Absolute),
                    top: phone.then(|| px(0.0)),
                    right: phone.then(|| px(0.0)),
                    background: phone.then(|| col(theme::OVERLAY)),
                    flex_shrink: Some(grow(0.0)),
                    overflow: Some(Overflow::Hidden),
                    ..Default::default()
                }
            }) {
                view(style = move || StyleRules {
                    flex_grow: Some(grow(if mobile::members_overlay() { 1.0 } else { 0.0 })),
                    ..Default::default()
                }, test_id = "members-scrim") {}
                    .on_touch(move |ev| {
                        if ev.phase == TouchPhase::Ended {
                            members_pref.set(None);
                        }
                        TouchResponse::CONSUMED
                    })
                resize_handle(member_panel_width, -1.0, "resize-members")
                members_switch
            }
            // Painted last so it sits on top of everything when open.
            profile_region
            notif_region
            instance_region
            shortcuts_region
            // Direct Messages (LIVE / backend): full-screen, same paint-last
            // idiom; an independent entry point (the mock DM screen is gone).
            live_dm_region
            // "Join a Server" overlay: full-screen, painted last so it sits on
            // top when open (collapses to zero size when closed).
            join_el
            // "Create a Server" overlay: same full-screen, paint-last idiom.
            create_el
            // Live channel management overlays (create / rename / delete): same
            // full-screen, paint-last idiom. Each collapses to zero size when
            // closed; `server_id` is read from `active_live_server` at submit
            // time, so they're inert outside live mode.
            cc_el
            rc_el
            dc_el
            ss_el
            invite_el
            viewer_el
            dialog_el
            channel_perms_el
            notif_menu_el
            avatar_crop_el
            // Reaction picker (mock, session-local): full-window emoji grid,
            // painted last so it covers everything while open (collapses to
            // zero size while `picker` is `None`).
            reaction_picker_overlay(picker, reactions.clone(), reaction_rev)
            // "Message pinned!" toast: floats top-right (a `Position::Absolute`
            // child of the root `Relative` ancestor) while `pin_visible` is
            // true. Set by a message's "Pin message" overflow entry; auto-
            // dismisses after a beat, or manually via its "x". Collapses to
            // nothing while hidden.
            crate::pin_confirm_toast::pin_confirm_toast(pin_visible)
            // "Invite People" (LIVE / backend): full-screen, same paint-last
            // full-screen overlay idiom. Reached only from the live channel
            // header's invite action; inert outside live mode (no entry point +
            // `active_live_server` is None on a mock server).
            live_invite_region
            // "Pinned messages" panel (LIVE / backend): full-screen, paint-last
            // (same idiom as `live_invite_region`).
            // `pinned_panel_open` is set by the live header's pin icon; the
            // panel lists the channel's real pinned rows (each with an Unpin
            // button) and collapses to zero size while closed.
            crate::pinned_messages_panel::pinned_messages_panel(
                pinned_panel_open,
                pinned_messages,
                pinned_error,
                pinned_count,
                pinned_revision,
            )
            // [Feature 10] New-message notification toast: floats top-right
            // (a `Position::Absolute` child of the root `Relative` ancestor),
            // exactly like the pin toast above. The gateway effect sets
            // `notif_toast_visible` (and the title / body) when a matching
            // message lands on a non-open channel; `notification_toast` reads
            // all three reactively, so its copy updates in place on each new
            // message and the banner auto-dismisses ~4.5 s later (or via its
            // "x"). Collapses to nothing while hidden.
            crate::notification_toast::notification_toast(
                notif_toast_visible,
                notif_toast_title,
                notif_toast_body,
            )
            // Click-outside layer for open dropdowns, and the one-popup-at-a-
            // time rule (see `popups`).
            popup_catcher_el
            popup_exclusive_el
            // Profile card / user context menu: last, so it floats above
            // everything else.
            user_popup_el
        }
    }
}

thread_local! {
    /// Set by a send; the message list's follow effect scrolls to the newest
    /// message on its next update even if the reader had scrolled up.
    static FOLLOW_LATEST: Cell<bool> = const { Cell::new(false) };
}

/// Scroll the message list to the newest message on its next update.
pub(crate) fn request_scroll_to_latest() {
    FOLLOW_LATEST.with(|f| f.set(true));
}

/// Below this window width the member list starts hidden.
const MEMBERS_AUTO_MIN_WIDTH: f32 = 1200.0;

/// Whether the member list shows: the header toggle's choice, or, until the
/// toggle is used, whether the window is wide enough.
pub(super) fn members_visible(pref: Signal<Option<bool>>) -> bool {
    // A phone shows the member slide-over only over the chat: while the List
    // pane is up the overlay would sit on top of the rail and channel list,
    // so it is impossible there — whatever the header toggle asked for.
    if mobile::hidden(mobile::Pane::Chat) {
        return false;
    }
    pref.get().unwrap_or_else(|| viewport_size().get().width >= MEMBERS_AUTO_MIN_WIDTH)
}
