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
    after_ms_detached, AlignItems, Cursor, Element,
    FlexDirection, FlexWrap, FontFamily, FontWeight, JustifyContent, KeyEvent, KeyOutcome, Overflow,
    Memo, PanEvent, PanRecognizer, Position, Ref, Signal, StyleRules,
    TextAreaHandle, Tokenized, TouchEvent, TouchPhase, TouchResponse, ViewHandle, memo,
    pan, signal, switch, ui, viewport_size, ObjectFit,
};
use runtime_core::{icon, rx};
use runtime_core::primitives::overlay::BackdropMode;
use runtime_core::primitives::portal::{AnchorTarget, ElementAlign, ElementSide};
// The file-picker SDK (also a `profile_settings` dep): the composer's attach
// button opens the platform's native multi-image picker and stages each
// picked file through `stage_attachment` (the same encode as avatars).
use file_picker::{FilePicker, PickRequest, PickOutcome};
use icons_lucide::{
    CHEVRON_DOWN, HASH, HEADPHONES,
    MIC, MIC_OFF, PIN, PLUS, SETTINGS, SMILE_PLUS,
    USER_PLUS, USERS, VOLUME_2, LOCK, BELL_OFF,
    VIDEO, SCREEN_SHARE,
};
use crate::server_settings_panel::ServerSettingsPanel;

use runtime_shared::time::local_offset_minutes;

use crate::data::Status;

use crate::verified_badge::VerifiedBadge;
use crate::connection_bar::ConnectionBar;
use crate::controls::ClickLayer;
use crate::friends_view::FriendsEntry;
use crate::message_scroller::{Follow, MessageScroller};
use crate::staged_files::StagedFile;
use crate::toast::Toasts;
use crate::missing_messages::MissingMessages;
use crate::edited_label::EditedLabel;
use crate::settings_suite::UserSettings;
use member_list::MembersPlace;
use crate::style_helpers::{borderless_input, col, pct, px, rounded, section_label};
use crate::join_modal::JoinServerModal;
use crate::create_server_modal::CreateServerModal;
use crate::create_channel_modal::{CreateChannelModal, NewChannel};
use crate::rename_channel_modal::{RenameChannelModal, Renamed};
use crate::typing_indicator::TypingIndicator;
use crate::voice_stage::VoiceStage;
use crate::emoji_picker::EmojiPicker;
use crate::invite_modal::InviteModal;

// Helpers split out of this file (see src/app/).
mod time_fmt;
pub(crate) use time_fmt::*;
pub(crate) mod message_view;
pub(crate) use message_view::*;
mod reactions_ui;
use reactions_ui::*;
mod member_panels;
mod user_panel;
use user_panel::*;
mod login_screen;
use login_screen::*;
mod layout;
use layout::*;
mod shell_state;
use shell_state::{ShellState, enter_live_server};
pub(crate) use shell_state::PresenceRole;
mod gateway_effects;
mod rail;
mod modals;
mod share_dialog;
pub(crate) mod user_popups;
pub(crate) mod keybinds;
mod popups;
pub(crate) mod friend_picker;
mod channel_list;
mod sidebar;
mod start;
mod voice_call;
mod voice_people;
mod voice_strip;
use voice_strip::StageStatus;
mod messages;
mod pinned;
pub(crate) mod dm_history;
pub(crate) mod drafts;
pub(crate) mod outbox;
pub(crate) mod pages;
pub(crate) mod typing;
mod jump;
mod unread;
mod index_shim;
mod keyboard_layout;

/// The message a jump is highlighting, for the robot suite's hooks (only a
/// robot build calls it, see `robot_hooks`).
#[allow(dead_code)]
pub(crate) fn jump_target() -> Option<i64> {
    jump::target()
}
mod search;
mod composer;
pub(crate) mod completions;
pub(crate) mod message_box;
mod message_editor;
pub(crate) mod member_list;
mod directs;
mod overlays;
pub(crate) mod mobile;

// Discord dark palette (Blurple-flavoured).
const BG_RAIL: &str = theme::BG_TERTIARY;
const BG_SIDEBAR: &str = theme::BG_SECONDARY;
const BG_MAIN: &str = theme::BG_PRIMARY;
/// Discord's row hover colour (lighter than `#2b2d31`, darker than active).
const BG_HOVER: &str = theme::BG_HOVER;
const TEXT: &str = theme::TEXT_STRONG;
const TEXT_MUTED: &str = theme::TEXT_MUTED;
const TEXT_CHANNEL: &str = theme::TEXT_NORMAL;
const BORDER: &str = theme::BG_TERTIARY;
const COMPOSER: &str = theme::BG_INPUT;
const BUTTON: &str = theme::ACCENT;
/// Discord's unread badge red (the pill on channels + the rail count).
const BADGE: &str = theme::DANGER;
/// The user-profile section at the bottom of the sidebar sits a shade darker
/// than the channel list above it.
const USER_BAR: &str = theme::BG_USER_PANEL;

/// Validate one file and stage it in the composer's pending list: the shared
/// client-side limits (see [`staged_file`] and [`add_file`]). Rejections land
/// visibly in the `err` signal; accepted files append to `pending` with a
/// fresh key from `next_key`. Reached by BOTH the file-picker callback and the
/// robot `attach.stage` hook, so an E2E test stages exactly what the picker
/// would.
pub(crate) fn stage_attachment(
    pending: Signal<Vec<StagedFile>>,
    next_key: Signal<i64>,
    err: Signal<String>,
    filename: String,
    mime: String,
    bytes: &[u8],
) {
    let mut added = Ok(());
    match staged_file(next_key, filename, mime, bytes) {
        // One pick stages several files in a row. `update` works on the list
        // with the files before this one in it, where `get` still answers the
        // list from before the pick.
        Ok(file) => pending.update(|staged| {
            let mut staged = staged.clone();
            added = add_file(&mut staged, file);
            staged
        }),
        Err(msg) => added = Err(msg),
    }
    if let Err(msg) = added {
        err.set(msg);
    }
}

/// Make one file ready to go with a message, or say what is wrong with it (the
/// size check in `crate::profile_settings::validate_and_encode_file`).
fn staged_file(next_key: Signal<i64>, filename: String, mime: String, bytes: &[u8]) -> Result<StagedFile, String> {
    let url = crate::profile_settings::validate_and_encode_file(filename.as_str(), mime.as_str(), bytes)?;
    // The mime the file will be stored under (sniffed or guessed), which the send path and the chip both read.
    let mime = crate::profile_settings::attachment_mime(filename.as_str(), mime.as_str(), bytes);
    let mut key = 0;
    next_key.update(|next| {
        key = *next;
        next + 1
    });
    let size = crate::picture_size::picture_size(bytes);
    Ok(StagedFile { key, name: filename, mime, data: url.into(), size })
}

/// Put `file` to the ones that go with a message, if it takes another
/// (`ATTACHMENT_MAX_COUNT`).
fn add_file(files: &mut Vec<StagedFile>, file: StagedFile) -> Result<(), String> {
    let max = crate::profile_settings::ATTACHMENT_MAX_COUNT;
    if files.len() >= max {
        return Err(format!("Too many files (max {max} per message)"));
    }
    files.push(file);
    Ok(())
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
    pending: runtime_core::Signal<Vec<StagedFile>>,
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

/// The server refused this browser's session: forget it and go back to the login screen with a note.
pub(crate) fn session_expired(authed: Signal<bool>) {
    crate::auth::clear_session();
    *SESSION_NOTE.lock().unwrap_or_else(|p| p.into_inner()) = Some("Session expired, please log in again.".to_string());
    authed.set(false);
}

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
    // the login screen is skipped entirely. If the server no longer knows the
    // session, it refuses the connection, and [`session_expired`] goes back to
    // the login screen.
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
    crate::moderation::install();
    crate::confirm::install();
    crate::settings_suite::install();
    crate::toast::install();
    drafts::install();
    pages::install();
    crate::avatar_crop::install();
    // Resizable column widths (CSS pixels), driven by the thin drag handles
    // between the channel sidebar / main view and the main view / member list.
    // Both start at 240px; the handles
    // clamp to 180..=400. `Signal` is `Copy`, so the drag closures and the
    // reactive style closures below each capture their own handle.
    let sidebar_width: Signal<f32> = signal(240.0);
    let member_panel_width: Signal<f32> = signal(240.0);
    let composer: Signal<String> = signal(String::new());
    // The files staged by the composer's attach button. The cards over the
    // message box show them (`StagedFiles`), an 'x' on a card removes one, and
    // Send takes them all with the text. Keys come from `attach_next_key`.
    let pending_attachment: Signal<Vec<StagedFile>> = signal(Vec::new());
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
    let joining: Signal<Option<voice_call::Joining>> = signal(None);
    let call_trouble: Signal<Option<String>> = signal(None);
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
    // Whose volume menu is open, by user id: on their row under the voice
    // channel, and on the tile with their video. LOCAL ONLY: the menu's
    // controls write to this tab's call session alone.
    let voice_row_menu: Signal<Option<i64>> = signal(None);
    let voice_tile_menu: Signal<Option<i64>> = signal(None);
    // The "Share your screen" dialog (resolution and frame rate), asked before a share starts.
    let share_dialog_open: Signal<bool> = signal(false);
    // The voice stage (Discord's big voice view): the joined channel whose stage is open, if any.
    let voice_stage: Signal<Option<i64>> = signal(None);
    // The tile of the stage that is large, if any.
    let stage_picked: Signal<crate::voice_stage::Picked> = signal(None);
    // Whose shared screens this tab watches, by user id. No other is sent to it.
    let stage_watching: Signal<Vec<i64>> = signal(Vec::new());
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
    // Mic-mute / deafen / camera / screen-share toggles for the user panel's
    // voice-action icon row. Pure local UI state, owned here and passed into
    // `user_panel`; the mic swaps to a slashed glyph when muted, deafen
    // colors the icon red, and camera/share draw their video-tile icons.
    let muted: Signal<bool> = signal(false);
    let deafened: Signal<bool> = signal(false);
    let camera: Signal<bool> = signal(false);
    let screen_share: Signal<bool> = signal(false);

    // --- live/real message state (composer image attachments ride this) ----
    // The message list reads from here when `active_live_channel` is `Some(id)`.
    // channel_id -> Vec<LiveMsg>, oldest-first (the gateway's History replies
    // arrive oldest-first, and new frames append in order). Mutating the Vec
    // does NOT trigger reactivity, so `live_revision` is bumped on every frame
    // the buffer absorbs and folded into the list `switch`'s key.
    let live_messages: Rc<RefCell<HashMap<i64, Vec<LiveMsg>>>> =
        Rc::new(RefCell::new(HashMap::new()));
    let live_revision: Signal<u32> = signal(0);
    crate::mentions::install(live_revision);
    crate::member_roles::install();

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
    // The channel message that is being changed (one at a time), and what is
    // typed for it (see `message_editor`).
    let live_editing: Signal<Option<i64>> = signal(None);
    let live_edit_text: Signal<String> = signal(String::new());
    // The categories whose channels the sidebar hides, by id.
    let live_collapsed: Signal<Vec<i64>> = signal(Vec::new());
    // The open profile card / user context menu and the profile it shows
    // (see `user_popups`); the async profile fetch writes here.
    let user_popup: Signal<Option<user_popups::UserPopup>> = signal(None);
    let user_profile: Signal<Option<discord_server::profiles::UserProfile>> = signal(None);
    // The signed-in user's blocked list, and the blocked messages they chose
    // to reveal this session (see `crate::blocks`).
    let blocked_users: Signal<Vec<crate::blocks::BlockedUser>> = signal(Vec::new());
    let revealed_blocked: Signal<Vec<i64>> = signal(Vec::new());
    // The picker over the message box of a channel and of a direct
    // conversation, and which message's "⋯" menu is open (see `popups`).
    let message_picker: Signal<Option<message_box::BoxPicker>> = signal(None);
    let direct_picker: Signal<Option<message_box::BoxPicker>> = signal(None);
    let friend_picker: Signal<Option<friend_picker::PickFor>> = signal(None);
    // The header search panel's results (see `search`): the panel is open
    // while they are set, and `popups` closes it — outside click, Escape,
    // navigation, Settings — by clearing them.
    let search_results: Signal<Option<search::Search>> = signal(None);
    // The member list: `None` = automatic (shown when the window is wide
    // enough, see `members_visible`), `Some` = the header toggle's choice.
    let members_pref: Signal<Option<bool>> = signal(None);
    let group_members_pref: Signal<Option<bool>> = signal(None);
    let msg_menu: Signal<Option<MessageKey>> = signal(None);
    // The live sidebar header's server dropdown.
    let server_menu_open: Signal<bool> = signal(false);
    // The servers the user is in.
    let live_servers: Signal<Vec<crate::servers::ServerSummary>> = signal(Vec::new());
    let loaded: Signal<bool> = signal(false);
    // The open server. `None` until one is picked, or if the user is in none.
    let active_live_server: Signal<Option<i64>> = signal(None);
    let live_channels: Signal<Vec<crate::servers::ChannelSummary>> = signal(Vec::new());
    // The open channel of that server. Opening another server closes it.
    let active_live_channel: Signal<Option<i64>> = signal(None);
    crate::mentions::install_channel(active_live_channel);
    // Live per-channel UNREAD COUNTS: `count` = messages not yet read;
    // `unread_mentions` = the subset that @mention the signed-in user
    // (0..=count). Every server's are read when the connection opens and
    // again when a server is entered (`unread_counts`), each `Message` frame
    // counts on from there, and a `ChannelRead` frame takes in what another
    // device read; `unread` has the rules. The marks in the rail and the sidebar
    // read it. Mutating the HashMap does not trigger reactivity, so
    // `live_unread_rev` is bumped on every change.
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

    // The members of the open server. Fetched when a server is entered and
    // again whenever somebody joins, leaves or gets another role.
    let live_members: Signal<Vec<crate::moderation::MemberInfo>> = signal(Vec::new());
    // Which channel row's management menu (Rename / Delete) is currently open
    // (`Some(channel_id)`; `None` = closed). A gear tap on a hovered channel
    // row sets it; the gear itself renders ONLY while the row is hovered and
    // the acting user is moderator+ (the per-row idiom `message_action_bar`
    // uses for message rows — a per-row `hovered` signal fed by `on_hover`).
    let live_chan_menu: Signal<Option<i64>> = signal(None);
    // Live presence: `user_id -> status string`. A new connection starts with
    // `WsServerMsg::WhoIsOnline`, and the backend broadcasts
    // `WsServerMsg::Presence` ('online' on socket auth + activity, 'away' after
    // `PRESENCE_IDLE_SECS` of no inbound frames, 'offline' on the user's last
    // socket disconnect) over the gateway, so every avatar can show a status
    // dot. Mutating the `Rc` does not trigger reactivity, so
    // `live_presence_rev` is bumped on every frame and folded into the member
    // panel's `switch` key (the `live_revision` idiom). Somebody absent from it
    // is offline.
    let live_presence: Rc<RefCell<HashMap<i64, String>>> =
        Rc::new(RefCell::new(HashMap::new()));
    let live_presence_rev: Signal<u32> = signal(0);

    // Friends and requests, and the open tab of the friends page.
    let friends_snap: Signal<Vec<crate::friends_view::FriendRow>> = signal(Vec::new());
    let friends_tab: Signal<crate::friends_view::FriendsTab> = signal(Default::default());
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
    // Closed/Error.
    let gateway = crate::backend::connect(
        crate::auth::current_token(),
    );

    // Whether the profile page is open, and the User Settings (see `overlays`).
    let profile_mode: Signal<bool> = signal(false);
    let notif_mode: Signal<bool> = signal(false);

    // Reaction state (`reactions` / `reaction_rev` / `picker`) is declared up
    // with the live state before `gateway_incoming_effect` — see that block.

    // Reply context for the channel composer: `Some((author, snippet))` while a
    // message row's hover "Reply" button is composing a reply (the
    // `ReplyPreviewBar` strip reads it); `None` while not.
    let reply_ctx: Signal<Option<(String, String)>> = signal(None);
    // The wire id of the message the composer is replying to. Set by a row's
    // Reply action (from its `MessageKey`) and read by `do_send` (below) to
    // attach it to the outbound `Send` frame; cleared after a successful send
    // and by the preview bar's "×". Kept separate from `reply_ctx` (the display
    // author + snippet) so the server needs only the id, not the display text.
    let reply_target: Signal<Option<i64>> = signal(None);
    // The open channel's pinned messages (see `pinned`).
    let pins_open: Signal<bool> = signal(false);
    let pin_counts: pinned::PinCounts = signal(HashMap::new());

    // --- direct messages ----------------------------------------------------
    // `live_dm_mode` opens them (see `directs`). `live_dms` is the list of
    // conversations; `live_dm_active` the selected one's channel id (None =
    // none); `live_dm_messages` the messages of those that were opened.
    let live_dm_mode: Signal<bool> = signal(false);
    let live_dms: Signal<Vec<crate::dms::Dm>> = signal(Vec::new());
    let live_dm_active: Signal<Option<i64>> = signal(None);
    let live_dm_messages = dm_history::DmHistory::new();
    // The "Friends" row over the conversations. The page it opens takes the
    // DM screen's main area while `friends_open` is on. A factory, because the
    // DM list builds its own (`Element` is not `Clone`).
    let friends_entry = Rc::new(move || ui! {
        FriendsEntry(
            open = friends_open,
            requests = rx!(crate::friends_view::requests_in(&friends_snap.get())),
            on_press = move || {
                friends_open.set(true);
                mobile::show(mobile::Pane::Chat);
            },
        )
    });
    // The settings of the server in front, full-screen (`ServerSettingsPanel`).
    let ss_open: Signal<bool> = signal(false);
    // "Message" on the friends page and on a profile card: the conversation
    // with that person takes the main area. The card may be one of a member in
    // the server's settings.
    let on_dm_message: Rc<dyn Fn(i64)> = {
        let msgs = live_dm_messages.clone();
        Rc::new(move |user_id| {
            let show = move || {
                ss_open.set(false);
                friends_open.set(false);
                live_dm_mode.set(true);
            };
            crate::live_dm_view::open_dm_with(user_id, live_dms, live_dm_active, msgs.clone(), show);
        })
    };

    // [Feature 10] Notification wiring. `notif_level` (all/mentions/nothing) is
    // the single source of truth shared with the `UserSettings` Notifications
    // tab — seeded from localStorage (falling back to 0 = all) so a user who
    // last picked "Nothing" isn't flooded before re-confirming their choice.
    let notif_level: Signal<u32> =
        signal(crate::notify::load_mode().unwrap_or(crate::notify::ALL_MESSAGES));
    // --- Live channel management (create / rename / delete) -----------------
    // What each dialog is open for, with the server it was opened in. There is
    // no client-side permission logic: the backend decides, and the dialog
    // shows what it says.
    let new_channel: Signal<Option<NewChannel>> = signal(None);
    let renaming: Signal<Option<(Renamed, String)>> = signal(None);
    // The server that the dialog "Invite People" is open for.
    let invite_to: Signal<Option<crate::servers::ServerSummary>> = signal(None);

    // The dialogs "Add a Server" and "Join a Server", which own what is typed
    // into them.
    let create_open: Signal<bool> = signal(false);
    let join_open: Signal<bool> = signal(false);

    let stage_shown = memo(move || crate::voice_stage::open_channel(voice_stage.get(), joined_voice.get()));

    let page_shows = runtime_core::app_visible();
    // Everything the section builders below read, gathered once.
    let on_screen = memo(move || {
        let covered = !page_shows.get()
            || notif_mode.get()
            || profile_mode.get()
            || ss_open.get()
            || mobile::hidden(mobile::Pane::Chat);
        if covered {
            None
        } else if live_dm_mode.get() {
            live_dm_active.get().filter(|_| !friends_open.get())
        } else {
            active_live_channel.get().filter(|_| stage_shown.get().is_none())
        }
    });
    let s = ShellState {
        user_popup: user_popup.clone(),
        blocked_users: blocked_users.clone(),
        server_menu_open: server_menu_open.clone(),
        message_picker,
        direct_picker,
        friend_picker,
        search_results: search_results.clone(),
        server_in_front: memo(move || active_live_server.get().filter(|_| !live_dm_mode.get())),
        members_pref: members_pref.clone(),
        group_members_pref,
        msg_menu: msg_menu.clone(),
        revealed_blocked: revealed_blocked.clone(),
        user_profile: user_profile.clone(),
        live_collapsed: live_collapsed.clone(),
        create_open: create_open.clone(),
        join_open: join_open.clone(),
        active_live_channel: active_live_channel.clone(),
        active_live_server: active_live_server.clone(),
        attach_busy: attach_busy.clone(),
        attach_error: attach_error.clone(),
        attach_next_key: attach_next_key.clone(),
        authed: authed.clone(),
        composer: composer.clone(),
        deafened: deafened.clone(),
        camera: camera.clone(),
        screen_share: screen_share.clone(),
        friends_entry: friends_entry.clone(),
        friends_open: friends_open.clone(),
        friends_snap: friends_snap.clone(),
        friends_tab: friends_tab.clone(),
        gateway: gateway.clone(),
        invite_to,
        joined_voice: joined_voice.clone(),
        joining,
        call_trouble,
        live_voice_roster: live_voice_roster.clone(),
        live_voice_rev: live_voice_rev.clone(),
        voice_error: voice_error.clone(),
        voice_row_menu,
        voice_tile_menu: voice_tile_menu.clone(),
        share_dialog_open: share_dialog_open.clone(),
        voice_stage: voice_stage.clone(),
        stage_shown,
        stage_picked,
        stage_watching,
        live_attachments: live_attachments.clone(),
        live_chan_menu: live_chan_menu.clone(),
        live_channels: live_channels.clone(),
        live_dm_active: live_dm_active.clone(),
        live_dm_messages: live_dm_messages.clone(),
        live_dm_mode: live_dm_mode.clone(),
        live_dms: live_dms.clone(),
        live_edit_text: live_edit_text.clone(),
        live_editing: live_editing.clone(),
        live_members: live_members.clone(),
        live_messages: live_messages.clone(),
        live_presence: live_presence.clone(),
        live_presence_rev: live_presence_rev.clone(),
        live_revision: live_revision.clone(),
        live_servers: live_servers.clone(),
        live_unread: live_unread.clone(),
        live_unread_rev: live_unread_rev.clone(),
        loaded,
        arrived: memo(move || {
            let known = |open: i64| live_servers.with(|all| all.iter().any(|server| server.id == open));
            loaded.get() && active_live_server.get().is_none_or(known)
        }),
        member_panel_width: member_panel_width.clone(),
        muted: muted.clone(),
        new_channel,
        notif_level: notif_level.clone(),
        notif_mode: notif_mode.clone(),
        on_dm_message: on_dm_message.clone(),
        on_screen,
        pending_attachment: pending_attachment.clone(),
        picker: picker.clone(),
        pin_counts,
        pins_open,
        profile_mode: profile_mode.clone(),
        rail_unread: rail_unread.clone(),
        unread_channel_server: unread_channel_server.clone(),
        channels_left: Rc::default(),
        reaction_rev: reaction_rev.clone(),
        reactions: reactions.clone(),
        renaming,
        reply_ctx: reply_ctx.clone(),
        reply_target: reply_target.clone(),
        sidebar_width: sidebar_width.clone(),
        ss_open: ss_open.clone(),
        user_status: user_status.clone(),
        status_menu,
    };
    // Before any section builds its rows: they read the outbox, and
    // `popups::msg_menu`.
    outbox::install(on_screen);
    typing::install(gateway);
    pinned::install(&s);
    let popups::PopupsParts { catcher_el: popup_catcher_el, exclusive_el: popup_exclusive_el } = popups::build(&s);

    let gateway_incoming_effect = gateway_effects::build(&s);
    unread::follow_screen(&s);
    let rail::RailParts { rail_style, rail_top, rail_list } = rail::build(&s);
    // Android's Back button and gesture go back inside the app instead of closing it.
    // The popups and dialogs it closes first are the ONE list Escape closes
    // (`popups::entries`), so Back never closes a smaller set; the share layers
    // and the phone's settings nav / DM screen stay Back-only.
    mobile::install_back(&s);
    let modals::ModalsParts { join_el, create_el, cc_el, rc_el, invite_el, ss_el, dialog_el } = modals::build(&s);
    let friend_picker_el = friend_picker::dialog(&s);
    let channel_perms_el = crate::channel_permissions::dialog();
    let notif_menu_el = crate::notif_menu::dialog();
    let moderation_el = crate::moderation::dialog();
    let confirm_el = crate::confirm::dialog();
    let avatar_crop_el = crate::avatar_crop::dialog();
    let user_popups::UserPopupsParts { user_popup_el } = user_popups::build(&s);
    let sidebar::SidebarParts { sidebar } = sidebar::build(&s);
    let messages::MessagesParts { header, sent_messages, instead, typing_row, unread_bar } = messages::build(&s);
    let composer::ComposerParts { composer_area } = composer::build(&s);
    let members_el = member_list::build(&s);

    // On a phone the chat column gives way to the channel list (see `mobile`).
    // Not inside an extra view: the stage is a full-size absolute layer, and on Android a percentage resolves against the
    // direct parent, so a zero-size wrapper made it 0x0 there.
    voice_call::follow(&s);
    let voice_stage_el = ui! {
        VoiceStage(
            shown = stage_shown,
            on_mute = voice_call::press(&s, voice_call::toggle_mute),
            on_camera = voice_call::press(&s, voice_call::toggle_camera),
            on_share = voice_call::press(&s, voice_call::toggle_share),
            on_leave = voice_call::press(&s, voice_call::leave),
            rev = live_voice_rev,
            muted = muted,
            deafened = deafened,
            camera = camera,
            screen_share = screen_share,
            picked = stage_picked,
            watching = stage_watching,
            channels = live_channels,
            roster = live_voice_roster.clone(),
        )
    };
    let stage_status_el = {
        let shell = s.clone();
        ui! { StageStatus(shell = shell) }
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
    let overlays::OverlaysParts { profile_region, notif_region } = overlays::build(&s);
    keybinds::install(&s);
    let directs_el = directs::build(&s);

    // The message list keeps to its newest message until the reader scrolls up
    // (see `message_scroller`). Another channel opens at its newest message,
    // unless a search result is being opened in it.
    let msg_follow = Follow::new();
    msg_follow.hold_for_older(active_live_channel);
    jump::install(msg_follow.clone());
    {
        let follow = msg_follow.clone();
        runtime_core::effect!({
            if !jump::goes_to(active_live_channel.get()) {
                follow.open_at_newest();
            }
        });
    }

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
                view(style = rail_style) { rail_top rail_list gateway_incoming_effect }
                sidebar
                // Drag handle on the channel sidebar's right edge: dragging it
                // left/right resizes `sidebar_width` (right = grow, so sign `+1`).
                resize_handle(sidebar_width, 1.0, "resize-sidebar")
            }
            view(style = main_style) {
                ConnectionBar(gateway = gateway)
                header
                view(style = StyleRules {
                    position: Some(Position::Relative),
                    flex_grow: Some(grow(1.0)),
                    overflow: Some(Overflow::Hidden),
                    ..Default::default()
                }) {
                    MessageScroller(test_id = "msg-scroll", follow = msg_follow) { sent_messages }
                    instead
                    // "N new messages since …" over the top of the list.
                    unread_bar
                }
                typing_row
                // Positioning ancestor for the @-mention dropdown and the
                // emoji popover (both anchor above the input via
                // `Position::Absolute`). A Column so the in-flow
                // staged-attachment chip stacks directly above the composer row.
                composer_area
                voice_stage_el
                stage_status_el
                // Swipe right from the left edge: back to the channel list (phones only).
                swipe_back
            }
            // The member list, with a drag handle on its left edge: dragging it
            // left resizes `member_panel_width` (left = grow, so sign `-1`).
            MembersPlace(pref = members_pref, away = rx!(stage_shown.get().is_some())) {
                { resize_handle(member_panel_width, -1.0, "resize-members") }
                { members_el }
            }
            // Painted last so it sits on top of everything when open.
            profile_region
            // The direct messages, over the open server.
            directs_el
            // User Settings paints after the DM screen: its gear lives in the
            // profile bar the home/Friends view shows, so the settings screen
            // must cover that screen instead of stacking under it.
            notif_region
            // The dialogs: full-screen layers over all of the above, each in
            // the tree only while it is open (see `modals`).
            join_el
            create_el
            friend_picker_el
            cc_el
            rc_el
            ss_el
            invite_el
            dialog_el
            channel_perms_el
            notif_menu_el
            moderation_el
            confirm_el
            avatar_crop_el
            // The reaction picker: a full-window emoji grid, nothing while
            // `picker` is `None`.
            reaction_picker_overlay(picker, reactions.clone(), reaction_rev)
            // New messages and confirmations, over every full-screen page.
            Toasts(aside = rx!((notif_mode.get() || ss_open.get()) && !mobile::is_phone()))
            // Click-outside layer for open dropdowns, and the one-popup-at-a-
            // time rule (see `popups`).
            popup_catcher_el
            popup_exclusive_el
            // Profile card / user context menu: last, so it floats above
            // everything else.
            user_popup_el
            ClickLayer()
        }
    }
}

/// Show the channel's newest message, wherever the reader has scrolled to.
pub(crate) fn request_scroll_to_latest() {
    jump::to_newest();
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
