//! `live_dm_view` — the LIVE direct-messages surface: a list of the
//! signed-in user's real DM conversations (fetched from the backend's
//! `list_dms`) plus a conversation view with a working composer (sends via
//! `send_dm_message`) and a "Find or start a conversation" search that
//! starts a DM with a friend or a member of the open server (`start_dm`).
//!
//! This is separate from the mock `dm_view` module (which renders the
//! `&'static` data in `crate::data`) and is a *new, independent* entry
//! point: it has its own `open` toggle signal, its own list/message state,
//! and its own full-screen overlay region. It does not touch or remove the
//! mock DM screen.
//!
//! Live-mode conventions (mirroring `app.rs`'s `live_servers` /
//! `live_channels`):
//! - `live_dms` is a `Signal<Vec<Dm>>` populated via `spawn_then_in` calling
//!   the `#[server]` fn, on first open.
//! - `live_dm_messages` / `live_dm_revision` hold the fetched history for
//!   the currently-selected DM (the `revision` bump is the rebuild trigger,
//!   the same idiom as `live_messages` / `live_revision`).
//! - Rows reuse `crate::app::message_row` for visual consistency with the
//!   live channel message list.
//!
//! Sending: the composer calls `send_dm_message`, and the message appears
//! through the realtime gateway's inbound `WsServerMsg::DmMessage` handling
//! (see `dm_incoming_effect` below) — the same "server echoes it back as a
//! frame, the effect buffers and bumps the revision" path as the live
//! channel composer in `app.rs`.

use crate::avatar_chip::AvatarFrame;
use crate::theme;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use runtime_core::{
    AlignItems, Element, FlexDirection, FontWeight, JustifyContent, KeyEvent,
    KeyOutcome, Overflow, Position, Signal, StyleRules, Tokenized,
    TouchEvent, TouchPhase, TouchResponse, signal, ui,
};

use crate::app::{format_when, message_row, same_group};
use crate::dms::Dm;
use crate::gif_picker::{GifPicker, gif_button};
use crate::sticker_picker::{StickerPicker, StickerButton};
use crate::send_failed_indicator::SendFailedIndicator;
use crate::style_helpers::{col, pct, px, section_label, rounded};

// --- palette -----------------------------------------------------------------
// The same Discord dark palette as `app.rs` / `dm_view.rs`, kept local so the
// module is self-contained (mirrors how `dm_view.rs` keeps its own constants).

fn grow(v: f32) -> Tokenized<f32> {
    Tokenized::Literal(v)
}

fn border_width(px: f32) -> Tokenized<f32> {
    Tokenized::Literal(px)
}

/// One buffered live DM message: the wire fields needed to render a row —
/// `author_username`, `content`, `created_at` (UTC epoch ms), and
/// `edited_at` (UTC epoch ms, `None` until the first edit).
pub(crate) type LiveDmMsg = (String, String, i64, Option<i64>);
/// How far above the composer strip the floating GIF picker anchors (same
/// offset as the channel composer in `app/composer.rs`).
const GIF_PICKER_BOTTOM_PX: f32 = 76.0;

/// Convert the wire's UTC epoch *milliseconds* to the unix *seconds*
/// `format_when` expects (the gateway path does the same `/1000` on ingest).
fn ms_to_secs(ms: i64) -> i64 {
    ms / 1000
}

/// The signed-in user's numeric id (`0` = not logged in). Used to decide
/// which participant of a DM is "the other" one to show in the list.
fn current_user_id() -> i64 {
    crate::auth::CURRENT_USER_ID.load(std::sync::atomic::Ordering::SeqCst)
}

// --- conversation list -------------------------------------------------------

/// Open the DM with `user_id`, starting it if needed, and select it.
/// `start_dm` is idempotent (an existing conversation comes back as-is); the
/// history is then fetched into `msgs` the same way a list-row tap does.
pub(crate) fn open_dm_with(
    user_id: i64,
    live_dms: Signal<Vec<Dm>>,
    active: Signal<Option<i64>>,
    msgs: Rc<RefCell<Vec<LiveDmMsg>>>,
    rev: Signal<u32>,
) {
    // Called from popups that close, so the reply is anchored to the shell
    // (which owns the DM state).
    runtime_core::spawn_then_in(&crate::app::shell_alive(), crate::backend::start_dm(user_id), move |result| {
        let Ok(dm) = result else {
            return;
        };
        let dm_id = dm.channel_id;
        if !live_dms.get().iter().any(|d| d.channel_id == dm_id) {
            let mut list = live_dms.get();
            list.insert(0, dm);
            live_dms.set(list);
        }
        active.set(Some(dm_id));
        crate::app::mobile::show(crate::app::mobile::Pane::Chat);
        crate::auth::save_last_view_dm(dm_id);
        crate::group_dm::load_history(dm_id, msgs, rev);
    });
}

/// The people the signed-in user can start a DM with: accepted friends
/// first, then members of the open server, without duplicates or themselves.
fn dm_candidates(
    friends: &[crate::friends_view::FriendRow],
    members: &[crate::moderation::MemberInfo],
) -> Vec<(i64, String)> {
    let me = current_user_id();
    let friend_rows = friends.iter().filter(|f| f.0 == 2).map(|f| (f.1, f.2.clone()));
    let member_rows = members.iter().map(|m| (m.user_id, m.username.clone()));
    let mut out: Vec<(i64, String)> = Vec::new();
    for (id, name) in friend_rows.chain(member_rows) {
        if id != me && !out.iter().any(|(seen, _)| *seen == id) {
            out.push((id, name));
        }
    }
    out
}

/// The candidates whose name contains `query` (case-insensitive), at most
/// `limit` of them.
fn dm_matches(candidates: &[(i64, String)], query: &str, limit: usize) -> Vec<(i64, String)> {
    let q = query.trim().to_lowercase();
    candidates
        .iter()
        .filter(|(_, name)| name.to_lowercase().contains(&q))
        .take(limit)
        .cloned()
        .collect()
}

/// The restore decision for a failed DM send: the draft goes back into the
/// composer only when the send failed, the composer is still empty (the user
/// has not retyped in the meantime), and the same conversation is still open
/// — so a late error never overwrites a new draft or another conversation's
/// box.
fn restores_failed_draft(failed: bool, composer_empty: bool, same_open: bool) -> bool {
    failed && composer_empty && same_open
}

/// "Find or start a conversation" at the top of the DM list: typing filters
/// friends and members of the open server, and tapping a match opens (or
/// starts) the DM with them and clears the box.
///
/// One search result row: avatar chip, name, and a tap that opens that
/// person's DM.
fn live_dm_result_row(
    user_id: i64,
    name: String,
    live_dms: Signal<Vec<Dm>>,
    active: Signal<Option<i64>>,
    msgs: Rc<RefCell<Vec<LiveDmMsg>>>,
    rev: Signal<u32>,
    query: Signal<String>,
    friends_open: Signal<bool>,
) -> Element {
    ui! {
        view(style = StyleRules {
            height: Some(px(34.0)),
            flex_direction: Some(FlexDirection::Row),
            align_items: Some(AlignItems::Center),
            gap: Some(px(8.0)),
            padding_left: Some(px(6.0)),
            padding_right: Some(px(6.0)),
            ..rounded(4.0)
        }, test_id = "live-dm-find-result") {
            { crate::avatar_chip::avatar_chip(name.as_str(), theme::ACCENT, 24.0) }
            text(style = StyleRules {
                font_size: Some(px(14.0)),
                color: Some(col(theme::TEXT_STRONG)),
                ..Default::default()
            }) { crate::auth::shown_name(&name) }
        }
        .on_touch(move |ev| {
            if ev.phase == TouchPhase::Ended {
                open_dm_with(user_id, live_dms, active, msgs.clone(), rev);
                // Starting a DM from search means the user wanted
                // the conversation, so the Friends panel (if open)
                // closes and the DM takes the main area.
                friends_open.set(false);
                query.set(String::new());
            }
            TouchResponse::CONSUMED
        })
    }
}

/// `query` is owned in `app_shell` scope (not here) so the draft survives a
/// list rebuild: when a DM starts, `live_dms` changes and the list `switch`
/// re-runs its arm, re-creating this row.
fn live_dm_find_row(
    live_dms: Signal<Vec<Dm>>,
    active: Signal<Option<i64>>,
    msgs: Rc<RefCell<Vec<LiveDmMsg>>>,
    rev: Signal<u32>,
    query: Signal<String>,
    friends: Signal<Vec<crate::friends_view::FriendRow>>,
    members: Signal<Vec<crate::moderation::MemberInfo>>,
    friends_open: Signal<bool>,
) -> Element {
    let on_change = move |s: String| {
        query.set(s);
    };
    let input_style = StyleRules {
        font_size: Some(px(13.0)),
        ..crate::style_helpers::text_field_style()
    };
    let render =
        move |q: &String| -> Element {
            if q.trim().is_empty() {
                return ui! { view(style = StyleRules { height: Some(px(0.0)), ..Default::default() }) {} };
            }
            let found = dm_matches(&dm_candidates(&friends.get(), &members.get()), q, 8);
            if found.is_empty() {
                return ui! {
                    text(style = StyleRules {
                        font_size: Some(px(12.0)),
                        color: Some(col(theme::TEXT_MUTED)),
                        padding_top: Some(px(6.0)),
                        padding_left: Some(px(4.0)),
                        ..Default::default()
                    }) { "No friends or members match".to_string() }
                };
            }
            let msgs_h = Rc::clone(&msgs);
            ui! {
                view(style = StyleRules {
                    flex_direction: Some(FlexDirection::Column),
                    padding_top: Some(px(4.0)),
                    ..Default::default()
                }) {
                    // Keyed on user_id so a per-row DM handler stays on its own
                    // person when the search results change.
                    for (user_id, name) in found, key = user_id {
                        { live_dm_result_row(user_id, name.clone(), live_dms, active, msgs_h.clone(), rev, query, friends_open) }
                    }
                }
            }
        };

    let results = ui! {
        match query.get() {
            key => {{ (render)(&key) }},
        }
    };
    ui! {
        view(style = StyleRules {
            flex_direction: Some(FlexDirection::Column),
            padding_top: Some(px(10.0)),
            padding_bottom: Some(px(8.0)),
            padding_left: Some(px(10.0)),
            padding_right: Some(px(10.0)),
            border_bottom_width: Some(border_width(1.0)),
            border_bottom_color: Some(col(theme::BG_TERTIARY)),
            ..Default::default()
        }) {
            text_input(value = query, on_change = on_change, placeholder = "Find or start a conversation", style = input_style, test_id = "live-dm-find")
            results
        }
    }
}

#[cfg(test)]
mod dm_find_tests {
    use super::{dm_candidates, dm_matches, restores_failed_draft};

    fn member(user_id: i64, username: &str) -> crate::moderation::MemberInfo {
        crate::moderation::MemberInfo {
            user_id,
            username: username.to_string(),
            display_name: None,
            role: "member".to_string(),
            avatar_url: None,
            avatar_decoration: None,
            presence: None,
            joined_at: None,
        }
    }

    #[test]
    fn friends_come_first_and_pending_requests_are_left_out() {
        let friends = vec![
            (2u8, 7, "zed".to_string(), None),
            (0u8, 8, "incoming".to_string(), None),
            (1u8, 9, "outgoing".to_string(), None),
        ];
        let members = vec![member(3, "amy"), member(7, "zed")];
        assert_eq!(dm_candidates(&friends, &members), vec![(7, "zed".to_string()), (3, "amy".to_string())]);
    }

    #[test]
    fn matching_is_a_case_insensitive_substring_with_a_limit() {
        let all = vec![(1, "Blake".to_string()), (2, "casey".to_string()), (3, "blakely".to_string())];
        assert_eq!(dm_matches(&all, " BLA ", 8), vec![(1, "Blake".to_string()), (3, "blakely".to_string())]);
        assert_eq!(dm_matches(&all, "a", 2).len(), 2);
        assert!(dm_matches(&all, "zz", 8).is_empty());
    }

    #[test]
    fn a_failed_send_restores_only_an_empty_box_of_the_open_conversation() {
        assert!(restores_failed_draft(true, true, true));
        assert!(!restores_failed_draft(false, true, true));
        assert!(!restores_failed_draft(true, false, true));
        assert!(!restores_failed_draft(true, true, false));
    }
}

/// One row in the live DM list: an avatar chip (the other participant's
/// initial), their username, and a "live" hint line. Tapping it selects the
/// DM (fetches its history into `live_dm_messages` + bumps `live_dm_revision`).
fn live_dm_row(
    dm: Dm,
    active: Signal<Option<i64>>,
    msgs: Rc<RefCell<Vec<LiveDmMsg>>>,
    rev: Signal<u32>,
    presence: Rc<RefCell<HashMap<i64, String>>>,
) -> Element {
    // The "other" participant: the one whose id isn't the signed-in user.
    // If the id isn't known yet (rare; the list is only fetched post-login),
    // fall back to the first participant.
    let me = current_user_id();
    let other = dm
        .participants
        .iter()
        .find(|p| p.user_id != me)
        .cloned()
        .or_else(|| dm.participants.first().cloned());
    let dm_id = dm.channel_id;
    let is_group = dm.is_group;
    let title = crate::group_dm::dm_title(&dm);
    let subtitle = is_group.then(|| format!("{} Members", dm.participants.len()));
    // A 1:1 row is keyed by the other person's username (avatar lookups); a
    // group row has no avatar, just the group icon.
    let name = if is_group {
        String::new()
    } else {
        other.as_ref().map(|p| p.username.clone()).unwrap_or_else(|| format!("user #{}", dm_id))
    };
    let initial = title.chars().next().unwrap_or('?').to_string();
    // The other participant's uploaded avatar (from the shared client
    // registry, fed by `list_dms`), gated: only a resolvable URL (data:/http(s):)
    // may mount — an unresolvable src is what rendered a broken-image
    // placeholder whose alt text leaked onto the row.
    let avatar_img = crate::avatar_chip::registered_avatar(name.as_str());
    // The participant's presence status drives the row's dot. A 1:1 row's
    // other participant falls back: the signed-in user (their own presence
    // is in the map once the socket is up) reads online before any frame.
    let other_id = other.as_ref().map(|p| p.user_id).unwrap_or(0);
    let status_str = presence.borrow().get(&other_id).cloned()
        .unwrap_or((if other_id == me { "online" } else { "offline" }).to_string());
    let status_role = crate::avatar_chip::presence_status_role(status_str.as_str());

    let hovered = signal(false);
    let row_style = move || {
        let on = active.get() == Some(dm_id);
        StyleRules {
            height: Some(px(56.0)),
            margin_left: Some(px(8.0)),
            margin_right: Some(px(8.0)),
            padding_left: Some(px(10.0)),
            padding_right: Some(px(10.0)),
            flex_direction: Some(FlexDirection::Row),
            align_items: Some(AlignItems::Center),
            gap: Some(px(10.0)),
            background: Some(crate::style_helpers::selected_fill(on, hovered.get())),
            ..rounded(8.0)
        }
    };
    let avatar_style = StyleRules {
        width: Some(px(34.0)),
        height: Some(px(34.0)),
        flex_shrink: Some(grow(0.0)),
        align_items: Some(AlignItems::Center),
        justify_content: Some(JustifyContent::Center),
        background: Some(col(theme::ACCENT)),
        ..rounded(17.0)
    };
    let initial_style = StyleRules {
        font_size: Some(px(15.0)),
        font_weight: Some(FontWeight::SemiBold),
        color: Some(col(theme::TEXT_STRONG)),
        ..Default::default()
    };
    let name_style = StyleRules {
        font_size: Some(px(15.0)),
        font_weight: Some(FontWeight::SemiBold),
        color: Some(col(theme::TEXT_STRONG)),
        flex_grow: Some(grow(1.0)),
        // Let a long username give up width instead of wrapping past the
        // fixed-height row (the mock dm_row's one-line preview fix).
        min_width: Some(px(0.0)),
        flex_shrink: Some(grow(1.0)),
        ..Default::default()
    };

    // The chip: uploaded image (round-cropped) when the shared client
    // registry knows the participant, else the pre-existing initial chip —
    // always a circle (the shared helper decides the shape), with the
    // participant's presence dot at its bottom-right.
    let inner_chip: Element = if let Some(url) = &avatar_img {
        crate::avatar_chip::avatar_chip_url(name.as_str(), url.as_str(), 34.0)
    } else if is_group {
        ui! {
            view(style = avatar_style) {
                runtime_core::icon(icons_lucide::USERS).color(|| theme::live(theme::TEXT_STRONG)).size(18.0)
            }
        }
    } else {
        ui! {
            AvatarFrame(name = name.clone(), size = 34.0_f32) {
                view(style = avatar_style) {
                    text(style = initial_style) { initial }
                }
            }
        }
    };
    let avatar_chip = ui! {
        view(style = StyleRules {
            width: Some(px(34.0)),
            height: Some(px(34.0)),
            position: Some(Position::Relative),
            flex_shrink: Some(grow(0.0)),
            ..Default::default()
        }) {
            { inner_chip }
            if !is_group {
                { crate::avatar_chip::presence_dot(status_role, theme::BG_SECONDARY) }
            }
        }
    };
    let subtitle_el = subtitle.map(|line| {
        ui! { text(style = StyleRules { font_size: Some(px(12.0)), color: Some(col(theme::TEXT_MUTED)), ..Default::default() }) { line } }
    });

    // Selecting a DM: set `active` (rebuilds the list to highlight it) and
    // fetch its history. Clone the `Rc` before handing it to the `async move`
    // block (it outlives the `on_touch` `Fn` closure — a plain capture would
    // be a move out of the closure, E0507).
    ui! {
        view(style = row_style, test_id = "live-dm-row") {
            { avatar_chip }
            view(style = StyleRules {
                flex_direction: Some(FlexDirection::Column),
                flex_grow: Some(grow(1.0)),
                min_width: Some(px(0.0)),
                ..Default::default()
            }) {
                text(style = name_style) { title }
                if let Some(el) = subtitle_el {
                    el
                }
            }
        }
        .on_hover(move |on| hovered.set(on))
        .on_touch(move |ev| {
            if is_user_menu_press(ev) && !is_group && other_id != 0 {
                crate::mentions::open_user_menu(other_id, ev.window_position.x, ev.window_position.y);
                return TouchResponse::CONSUMED;
            }
            if ev.phase == TouchPhase::Ended {
                active.set(Some(dm_id));
                crate::app::mobile::show(crate::app::mobile::Pane::Chat);
                // Persist as this account's last open DM so a refresh re-opens
                // THIS conversation (keyed by user id in localStorage).
                crate::auth::save_last_view_dm(dm_id);
                crate::group_dm::load_history(dm_id, msgs.clone(), rev);
            }
            TouchResponse::CONSUMED
        })
    }
}

/// Whether `ev` is the press that opens a context menu: a secondary press
/// only ever delivers `Began`.
fn is_user_menu_press(ev: &TouchEvent) -> bool {
    ev.phase == TouchPhase::Began && runtime_shared::touch::pointer_button().opens_context_menu()
}

/// The live DM list column: a "DIRECT MESSAGES" section label, a
/// "start a new DM" row, and a scrollable list of `live_dms` rows. The
/// `switch` key is `live_dms` (the fetched list), so when the fetch lands the
/// rows appear; `active`/`revision` are also read so the highlight + message
/// pane stay in sync. `new_id` is the "start a new DM" draft, owned in
/// `app_shell` scope so it survives a list rebuild.
fn live_dm_list(
    live_dms: Signal<Vec<Dm>>,
    active: Signal<Option<i64>>,
    _msgs: Rc<RefCell<Vec<LiveDmMsg>>>,
    rev: Signal<u32>,
    query: Signal<String>,
    friends: Signal<Vec<crate::friends_view::FriendRow>>,
    members: Signal<Vec<crate::moderation::MemberInfo>>,
    friends_entry: Rc<dyn Fn() -> Element>,
    picker: Signal<Option<crate::group_dm::Picker>>,
    presence: Rc<RefCell<HashMap<i64, String>>>,
    presence_rev: Signal<u32>,
    friends_open: Signal<bool>,
    profile_entry: Rc<dyn Fn() -> Element>,
) -> Element {
    // Fills the window on a phone, where it is the whole list pane.
    let column_style = move || StyleRules {
        width: (!crate::app::mobile::is_phone()).then(|| px(240.0)),
        flex_grow: crate::app::mobile::is_phone().then(|| grow(1.0)),
        background: Some(col(theme::BG_SECONDARY)),
        border_right_width: Some(border_width(1.0)),
        border_right_color: Some(col(theme::BG_TERTIARY)),
        flex_direction: Some(FlexDirection::Column),
        overflow: Some(Overflow::Hidden),
        ..Default::default()
    };
    let section_style = StyleRules {
        padding_top: Some(px(14.0)),
        padding_bottom: Some(px(6.0)),
        padding_left: Some(px(16.0)),
        padding_right: Some(px(16.0)),
        ..section_label()
    };

    let render =
        move |key: &(Vec<Dm>, u32)| -> Element {
            let (dms, _rev) = key;
            // The render closure is `Fn` (called on every key change) — clone
            // the captured styles so the closure borrows them rather than
            // moving them out (the whiteboard idiom, cf. `app.rs`'s sidebar).
            let column_style = column_style.clone();
            let section_style = section_style.clone();
            let find_row = live_dm_find_row(
                live_dms.clone(),
                active.clone(),
                _msgs.clone(),
                rev.clone(),
                query,
                friends,
                members,
                friends_open.clone(),
            );
            let rows: Vec<Element> = dms
                .iter()
                .cloned()
                .map(|dm| live_dm_row(dm, active.clone(), _msgs.clone(), rev.clone(), presence.clone()))
                .collect();
            let entry = (friends_entry)();
            let no_dms = dms.is_empty();
            ui! {
                view(style = column_style) {
                    { find_row }
                    { entry }
                    view(style = StyleRules {
                        flex_direction: Some(FlexDirection::Row),
                        align_items: Some(AlignItems::Center),
                        padding_right: Some(px(16.0)),
                        ..Default::default()
                    }) {
                        text(style = StyleRules { flex_grow: Some(grow(1.0)), ..section_style }) { "Direct Messages".to_string() }
                        view(test_id = "new-group-dm") {
                            runtime_core::icon(icons_lucide::PLUS).color(|| theme::live(theme::TEXT_MUTED)).size(16.0)
                        }
                        .on_touch(move |ev| {
                            if ev.phase == TouchPhase::Ended {
                                picker.set(Some(crate::group_dm::Picker::NewGroup));
                            }
                            TouchResponse::CONSUMED
                        })
                    }
                    view(style = StyleRules {
                        flex_grow: Some(grow(1.0)),
                        overflow: Some(Overflow::Hidden),
                        ..Default::default()
                    }) {
                        // Empty DM list: a message glyph + one line, so the
                        // column points at the search field above rather than
                        // going blank.
                        if no_dms {
                            view(style = StyleRules {
                                width: Some(px(56.0)),
                                height: Some(px(56.0)),
                                align_items: Some(AlignItems::Center),
                                justify_content: Some(JustifyContent::Center),
                                margin_top: Some(px(16.0)),
                                ..Default::default()
                            }) {
                                runtime_core::icon(icons_lucide::MESSAGE_CIRCLE)
                                    .color(move || theme::live(theme::TEXT_MUTED))
                                    .size(28.0)
                            }
                            text(style = StyleRules {
                                margin_top: Some(px(12.0)),
                                font_size: Some(px(14.0)),
                                color: Some(col(theme::TEXT_MUTED)),
                                ..Default::default()
                            }) { "No direct messages yet — search or start one above.".to_string() }
                        }
                        scroll_view(style = StyleRules {
                            flex_grow: Some(grow(1.0)),
                            ..Default::default()
                        }) { rows }
                    }
                    // The profile bar at the bottom of the list column, as the
                    // server sidebar has it (Discord convention).
                    { (profile_entry)() }
                }
            }
        };

    let list = ui! {
        match (live_dms.get(), presence_rev.get()) {
            key => {{ (render)(&key) }},
        }
    };
    list
}

// --- conversation ------------------------------------------------------------

/// The active live DM conversation: a header (the other participant's name)
/// + the fetched message history + a working composer. The composer mirrors
/// the live channel composer in `app.rs` (a `Signal<String>`, a styled
/// `text_input`, Enter-to-send); sending calls `send_dm_message` and the
/// resulting message arrives back through the gateway's `DmMessage` frame,
/// which `dm_incoming_effect` appends to `msgs` (see below).
fn live_dm_conversation(
    live_dms: Signal<Vec<Dm>>,
    active: Signal<Option<i64>>,
    msgs: Rc<RefCell<Vec<LiveDmMsg>>>,
    rev: Signal<u32>,
    picker: Signal<Option<crate::group_dm::Picker>>,
    members_open: Signal<bool>,
    blocked: Signal<Vec<crate::blocks::BlockedUser>>,
    send_failed: Signal<bool>,
) -> Element {
    let renaming = signal(false);
    // The pane's own scope, for the rename RPC's reply: `renaming.set(false)`
    // on save rebuilds the pane, so the callback is anchored to this
    // component, not the handler node the write would tear down.
    let alive = runtime_core::ScopeAlive::current();
    // Blocked messages the user chose to show, by `created_at`: `LiveDmMsg`
    // carries no message id.
    let revealed: Signal<Vec<i64>> = signal(Vec::new());
    let rename_text = signal(String::new());
    let pane_style = StyleRules {
        flex_grow: Some(grow(1.0)),
        background: Some(col(theme::BG_PRIMARY)),
        flex_direction: Some(FlexDirection::Column),
        overflow: Some(Overflow::Hidden),
        ..Default::default()
    };

    // --- composer (built inside the `switch` render below) ----------------
    // Mirrors the channel composer in `app.rs` (a `Signal<String>`, a styled
    // `text_input`, and an Enter-to-send `on_key_down` handler), scoped to the
    // currently-selected live DM. Like the channel composer there is NO
    // visible Send button — Enter is the only submit affordance (Discord has
    // none). The send reads `active` at call time, so the same action works
    // as the selection changes.
    //
    // The `text` draft signal is created HERE (function scope) so the typed
    // value survives a `switch` rebuild — the composer *element* is rebuilt
    // inside the render closure (which is `Fn`, called on every key change, so
    // it cannot move an out-of-scope `Element` out), but it re-binds to the
    // same `text` signal, so the draft persists. Every other building block
    // (the `on_change`/send closures and the styles) is `Copy`/`Clone` or
    // reconstructible from `Copy` captures, so the element is cheaply rebuilt
    // in place.
    let text: Signal<String> = signal(String::new());
    // One rounded bar (Discord's composer, and the channel composer's shape):
    // `BG_INPUT` fill, 44px tall, 8px corners; the borderless input fills
    // most of it and the GIF icon sits inside on the right.
    let composer_style = StyleRules {
        min_height: Some(px(44.0)),
        padding_left: Some(px(4.0)),
        padding_right: Some(px(4.0)),
        background: Some(col(theme::BG_INPUT)),
        gap: Some(px(8.0)),
        position: Some(runtime_core::Position::Relative),
        flex_direction: Some(FlexDirection::Row),
        align_items: Some(AlignItems::Center),
        ..rounded(8.0)
    };
    let input_style = StyleRules {
        flex_grow: Some(grow(1.0)),
        ..crate::style_helpers::text_field_style()
    };

    // --- GIF picker state (outlives the pane `switch`) ---------------------
    // Owned at function scope so a DM-selection/revision rebuild of the pane
    // cannot lose the open state; it is also closed whenever the selected DM
    // changes (the render below compares `last_cid` and resets it).
    let gif_open: Signal<bool> = signal(false);
    let sticker_open: Signal<bool> = signal(false);
    let last_cid: Signal<i64> = signal(-1);

    // --- message list ------------------------------------------------------
    // Rebuilds when `rev` bumps (a fetched history load or an inbound
    // `DmMessage` frame) — the same value-dedup `switch` key trick the live
    // channel list in `app.rs` uses. The whole pane (header + rows + composer)
    // is built inside this render, since the header name depends on `active`.
    let render =
        move |(_cid, _r, _dms, _members, _renaming, blocked_names):
            &(Option<i64>, u32, Vec<Dm>, bool, bool, Vec<String>)| -> Element {
            // The render closure is `Fn` (re-called on every key change) — clone
            // the captured styles so we borrow them rather than move them out.
            let pane_style = pane_style.clone();
            let composer_style = composer_style.clone();
            let input_style = input_style.clone();
            let cid = _cid.unwrap_or(0);
            // Close an open picker when the selected DM changes: compare
            // against the previous cid in a RefCell (the render is `Fn`, so
            // the state lives in the cell, not a captured local).
            let prev_cid = last_cid.get();
            if cid != prev_cid {
                gif_open.set(false);
                sticker_open.set(false);
            }
            last_cid.set(cid);

            // --- composer (rebuilt in place, bound to the shared `text`) ----
            let on_change = move |s: String| {
                text.set(s);
            };
            let text_read = text.clone();
            let act_read = active.clone();
            let do_send = move || {
                let cid = match act_read.get() {
                    Some(c) => c,
                    None => return,
                };
                let body = text_read.get();
                if body.trim().is_empty() {
                    return;
                }
                text_read.set(String::new());
                // The RPC must outlive this Enter handler (which clears `text`,
                // rebuilding the composer strip), so the call is anchored to
                // the pane's own scope. A failed send shows the same "Failed
                // to send - Retry" banner as the channel composer, and puts
                // the draft back if the box is still empty and the same
                // conversation is still open, so a refusal never silently
                // loses the message.
                // The callback's anchor is taken at send time: the Enter handler
                // node is torn down by its own `text` write, so the pane scope
                // must not be borrowed from here.
                runtime_core::spawn_then_in(
                    &runtime_core::ScopeAlive::current(),
                    crate::backend::send_dm_message(cid, body.clone(), None),
                    move |result| {
                        if result.is_err() {
                            send_failed.set(true);
                            if restores_failed_draft(true, text_read.get().is_empty(), act_read.get() == Some(cid)) {
                                text_read.set(body);
                            }
                        }
                    },
                );
            };
            let on_send = Rc::new(do_send);
            let on_enter = {
                let send_key = on_send.clone();
                move |ev: &KeyEvent| {
                    if ev.key == "Enter" && !ev.shift && !ev.ctrl && !ev.alt && !ev.meta {
                        (send_key)();
                        KeyOutcome::PreventDefault
                    } else {
                        KeyOutcome::Default
                    }
                }
            };
            // GIF picker float, keyed on `gif_open` (owned at function scope
            // so a pane rebuild cannot lose it). Picking sends the GIF as its
            // own DM through the same `send_dm_message` path Enter uses,
            // closes the picker, and leaves the typed draft untouched. The
            // float anchors to the composer strip (position: Relative on
            // `composer_style`) and floats above it, as in the channel
            // composer.
            let al_gif_outer = alive.clone();
            let gif_switch = ui! {
                if gif_open.get() {{
                    let al_gif = al_gif_outer.clone();
                    let pick_cb: Rc<dyn Fn(discord_server::gifs::Gif)> =
                        Rc::new(move |gif: discord_server::gifs::Gif| {
                            gif_open.set(false);
                            let cid = match active.get() {
                                Some(c) => c,
                                None => return,
                            };
                            let body = discord_server::gifs::gif_message(&gif);
                            // Anchored to the pane's scope like the text send: a
                            // failed send shows the same banner; a picker has no
                            // draft, so nothing to restore.
                            runtime_core::spawn_then_in(&al_gif, crate::backend::send_dm_message(cid, body, None), move |result| {
                                if result.is_err() {
                                    send_failed.set(true);
                                }
                            });
                        });
                    ui! {
                        view(style = StyleRules {
                            position: Some(runtime_core::Position::Absolute),
                            right: Some(px(16.0)),
                            bottom: Some(px(GIF_PICKER_BOTTOM_PX)),
                            ..Default::default()
                        }) {
                            GifPicker(on_pick = Some(pick_cb))
                        }
                    }
                }}
            };
            // Sticker picker float, the GIF float's twin. Picking sends the
            // sticker as its own DM and closes the picker.
            let al_sticker_outer = alive.clone();
            let sticker_switch = ui! {
                if sticker_open.get() {{
                    let al_sticker = al_sticker_outer.clone();
                    let pick_cb: Rc<dyn Fn(crate::backend::Sticker)> = Rc::new(move |s: crate::backend::Sticker| {
                        sticker_open.set(false);
                        let Some(cid) = active.get() else { return };
                        let sid = s.id;
                        // Anchored like the text send: the echoed DmMessage frame
                        // draws it, and a failed send shows the same banner.
                        // Nothing to restore — pickers have no draft.
                        runtime_core::spawn_then_in(&al_sticker, crate::backend::send_dm_message(cid, String::new(), Some(sid)), move |result| {
                            if result.is_err() {
                                send_failed.set(true);
                            }
                        });
                    });
                    ui! {
                        view(style = StyleRules {
                            position: Some(runtime_core::Position::Absolute),
                            right: Some(px(16.0)),
                            bottom: Some(px(GIF_PICKER_BOTTOM_PX)),
                            ..Default::default()
                        }) {
                            StickerPicker(on_pick = Some(pick_cb))
                        }
                    }
                }}
            };
            let composer_el = ui! {
                view(style = composer_style) {
                    // The same "Failed to send - Retry" banner as the channel
                    // composer: reads the shared shell `send_failed` signal,
                    // set by any failed DM send, and clears on tap.
                    SendFailedIndicator(failed = send_failed.clone())
                    text_input(value = text, on_change = on_change, placeholder = "Message", style = input_style, test_id = "live-dm-composer").on_key_down(on_enter)
                    // GIF button: shared chip (style + toggle handler) with
                    // the channel composer.
                    gif_button(gif_open, vec![sticker_open])
                    { gif_switch }
                    { sticker_switch }
                    StickerButton(on = sticker_open, close_others = vec![gif_open])
                }
            };

            if cid == 0 {
                // No DM selected yet: a centered, muted hint with the
                // message glyph, so the pane points at the search field
                // above rather than floating a bare sentence.
                return ui! {
                    view(style = pane_style) {
                        view(style = StyleRules {
                            flex_grow: Some(grow(1.0)),
                            align_items: Some(AlignItems::Center),
                            justify_content: Some(JustifyContent::Center),
                            ..Default::default()
                        }) {
                            view(style = StyleRules {
                                width: Some(px(56.0)),
                                height: Some(px(56.0)),
                                align_items: Some(AlignItems::Center),
                                justify_content: Some(JustifyContent::Center),
                                ..Default::default()
                            }) {
                                runtime_core::icon(icons_lucide::MESSAGE_CIRCLE)
                                    .color(move || theme::live(theme::TEXT_MUTED))
                                    .size(28.0)
                            }
                            text(style = StyleRules {
                                margin_top: Some(px(12.0)),
                                font_size: Some(px(14.0)),
                                color: Some(col(theme::TEXT_MUTED)),
                                ..Default::default()
                            }) { "Select a conversation".to_string() }
                        }
                    }
                };
            }
            // Header: the conversation's title; a group also gets rename,
            // "add people" and "members" controls.
            let this_dm = live_dms.get().into_iter().find(|dm| dm.channel_id == cid);
            let other_name = this_dm
                .as_ref()
                .map(crate::group_dm::dm_title)
                .unwrap_or_else(|| format!("user #{}", cid));
            let is_group = this_dm.as_ref().is_some_and(|d| d.is_group);
            let header_style = StyleRules {
                padding_top: Some(px(10.0)),
                padding_bottom: Some(px(10.0)),
                padding_left: Some(px(16.0)),
                padding_right: Some(px(16.0)),
                border_bottom_width: Some(border_width(1.0)),
                border_bottom_color: Some(col(theme::BG_TERTIARY)),
                flex_direction: Some(FlexDirection::Row),
                align_items: Some(AlignItems::Center),
                gap: Some(px(12.0)),
                ..Default::default()
            };
            let title_style = StyleRules {
                font_size: Some(px(15.0)),
                font_weight: Some(FontWeight::SemiBold),
                color: Some(col(theme::TEXT_STRONG)),
                min_width: Some(px(0.0)),
                ..Default::default()
            };
            let title_el = if is_group && renaming.get() {
                let al_save = alive.clone();
                let save = move |ev: &KeyEvent| match ev.key.as_str() {
                    "Enter" => {
                        let name = rename_text.get();
                        runtime_core::spawn_then_in(
                            &al_save.clone(),
                            crate::backend::rename_group_dm(cid, name),
                            move |result| {
                                if result.is_ok() {
                                    renaming.set(false);
                                }
                            },
                        );
                        KeyOutcome::PreventDefault
                    }
                    "Escape" => {
                        renaming.set(false);
                        KeyOutcome::PreventDefault
                    }
                    _ => KeyOutcome::Default,
                };
                ui! {
                    text_input(
                        value = rename_text,
                        on_change = move |v: String| rename_text.set(v),
                        placeholder = "Group name (Enter to save, Esc to cancel)",
                        style = StyleRules {
                            width: Some(px(320.0)),
                            padding_left: Some(px(8.0)),
                            font_size: Some(px(15.0)),
                            color: Some(col(theme::TEXT_STRONG)),
                            ..crate::style_helpers::text_field_style()
                        },
                    )
                    .on_key_down(save)
                }
            } else {
                let current = this_dm.as_ref().and_then(|d| d.name.clone()).unwrap_or_default();
                ui! {
                    view(style = StyleRules { min_width: Some(px(0.0)), ..Default::default() }) {
                        text(style = title_style) { other_name.clone() }
                    }
                    .on_touch(move |ev| {
                        if ev.phase == TouchPhase::Ended && is_group {
                            rename_text.set(current.clone());
                            renaming.set(true);
                        }
                        TouchResponse::CONSUMED
                    })
                }
            };
            let group_controls = is_group.then(|| {
                let member_count = this_dm.as_ref().map_or(0, |d| d.participants.len());
                let members_color = move || theme::live(if members_open.get() { theme::TEXT_STRONG } else { theme::TEXT_MUTED });
                ui! {
                    view(style = StyleRules {
                        flex_direction: Some(FlexDirection::Row),
                        align_items: Some(AlignItems::Center),
                        gap: Some(px(14.0)),
                        ..Default::default()
                    }) {
                        text(style = StyleRules { font_size: Some(px(13.0)), color: Some(col(theme::TEXT_MUTED)), ..Default::default() }) {
                            format!("{member_count} members")
                        }
                        view(test_id = "group-add-people") {
                            runtime_core::icon(icons_lucide::USER_PLUS).color(|| theme::live(theme::TEXT_MUTED)).size(18.0)
                        }
                        .on_touch(move |ev| {
                            if ev.phase == TouchPhase::Ended {
                                picker.set(Some(crate::group_dm::Picker::AddTo(cid)));
                            }
                            TouchResponse::CONSUMED
                        })
                        view(test_id = "group-members-toggle") {
                            runtime_core::icon(icons_lucide::USERS).color(members_color).size(18.0)
                        }
                        .on_touch(move |ev| {
                            if ev.phase == TouchPhase::Ended {
                                members_open.set(!members_open.get());
                            }
                            TouchResponse::CONSUMED
                        })
                    }
                }
            });
            // A 1:1 header's name opens that person's menu on a right-click.
            let me = crate::auth::CURRENT_USER_ID.load(std::sync::atomic::Ordering::SeqCst);
            let menu_user = this_dm
                .as_ref()
                .filter(|_| !is_group)
                .and_then(|d| d.participants.iter().find(|p| p.user_id != me))
                .map(|p| (p.user_id, p.username.clone()));
            let (menu_user, menu_name) = (menu_user.as_ref().map(|m| m.0), menu_user.as_ref().map(|m| m.1.clone()));
            let title_el = match menu_user {
                Some(user_id) => ui! {
                    view { { title_el } }
                    .on_touch(move |ev| {
                        if is_user_menu_press(ev) {
                            crate::mentions::open_user_menu(user_id, ev.window_position.x, ev.window_position.y);
                        }
                        TouchResponse::CONSUMED
                    })
                },
                None => title_el,
            };
            let header_el = ui! {
                view(style = header_style) {
                    { crate::app::mobile::back_button("dm-mobile-back", || crate::app::mobile::show(crate::app::mobile::Pane::List)) }
                    { title_el }
                    // The e2ee lock shows only when the backend truly
                    // encrypts; IdeaChat stores plaintext, so it stays off.
                    if crate::backend::capabilities().e2ee {
                        view(test_id = "dm-e2ee-lock") {
                            runtime_core::icon(icons_lucide::LOCK).color(|| theme::live(theme::TEXT_MUTED)).size(14.0)
                        }
                    }
                    view(style = StyleRules { flex_grow: Some(grow(1.0)), ..Default::default() }) {}
                    if let Some(el) = group_controls {
                        el
                    }
                }
            };
            // A group's members panel sits to the right of the conversation.
            let side_panel = (is_group && members_open.get() && !crate::app::mobile::is_phone())
                .then(|| this_dm.as_ref().map(crate::group_dm::members_panel))
                .flatten();
            let wrap = move |pane: Element| -> Element {
                match side_panel {
                    Some(panel) => ui! {
                        view(style = StyleRules {
                            flex_grow: Some(grow(1.0)),
                            flex_direction: Some(FlexDirection::Row),
                            overflow: Some(Overflow::Hidden),
                            ..Default::default()
                        }) {
                            { pane }
                            { panel }
                        }
                    },
                    None => pane,
                }
            };

            let now = crate::data::now_secs();
            let mine: Vec<LiveDmMsg> = msgs.borrow().clone();
            if mine.is_empty() {
                // No messages yet: a centered, muted hint (plus the composer).
                return wrap(ui! {
                    view(style = pane_style) {
                        { header_el }
                        view(style = StyleRules {
                            flex_grow: Some(grow(1.0)),
                            align_items: Some(AlignItems::Center),
                            justify_content: Some(JustifyContent::Center),
                            ..Default::default()
                        }) {
                            text(style = StyleRules {
                                font_size: Some(px(14.0)),
                                color: Some(col(theme::TEXT_MUTED)),
                                ..Default::default()
                            }) { "No messages yet".to_string() }
                        }
                        composer_el
                    }
                });
            }
            // Message-grouping state carried across rows (oldest-first):
            // the previous row's author + timestamp. An edited message keeps
            // its own header (a marker on a headerless row would be orphaned).
            let mut rows: Vec<Element> = Vec::with_capacity(mine.len());
            let mut prev: Option<(String, i64)> = None;
            // Messages from blocked users collapse into one row per run, as
            // in a channel.
            let mut hidden_run: Vec<i64> = Vec::new();
            let shown = revealed.get();
            for (author, body, ts, edited_at) in mine.iter() {
                if blocked_names.contains(author) && !shown.contains(ts) {
                    hidden_run.push(*ts);
                    continue;
                }
                if !hidden_run.is_empty() {
                    rows.push(crate::blocks::hidden_run_row(std::mem::take(&mut hidden_run), revealed, rev));
                    prev = None;
                }
                let ts_s = ms_to_secs(*ts);
                let when = format_when(ts_s, now);
                let grouped = prev
                    .as_ref()
                    .map(|(pa, pts)| same_group(pa, *pts, author.as_str(), ts_s))
                    .unwrap_or(false)
                    && edited_at.is_none();
                // The other person's name and avatar open their card and menu.
                let on_author = menu_user
                    .filter(|_| menu_name.as_ref() == Some(author))
                    .map(crate::mentions::author_press);
                rows.push(message_row(
                    author.as_str(),
                    theme::ACCENT,
                    body.as_str(),
                    when,
                    crate::app::format_full_when(ts_s),
                    edited_at.is_some(),
                    grouped,
                    on_author,
                ));
                prev = Some((author.clone(), ts_s));
            }
            if !hidden_run.is_empty() {
                rows.push(crate::blocks::hidden_run_row(hidden_run, revealed, rev));
            }
            wrap(ui! {
                view(style = pane_style) {
                    { header_el }
                    view(style = StyleRules {
                        flex_grow: Some(grow(1.0)),
                        overflow: Some(Overflow::Hidden),
                        ..Default::default()
                    }) {
                        scroll_view(style = StyleRules {
                            flex_grow: Some(grow(1.0)),
                            ..Default::default()
                        }) {
                            view(style = StyleRules {
                                flex_direction: Some(FlexDirection::Column),
                                ..Default::default()
                            }) { rows }
                        }
                    }
                    composer_el
                }
            })
        };

    let body = ui! {
        match (active.get(), rev.get(), live_dms.get(), members_open.get(), renaming.get(),
               blocked.get().into_iter().map(|b| b.username).collect()) {
            key => {{ (render)(&key) }},
        }
    };

    body
}

// --- gateway inbound ---------------------------------------------------------

/// Watch the realtime gateway for inbound `WsServerMsg::DmMessage` frames and
/// append them to the live DM message buffer. This is the client half of the
/// send path: the composer calls `send_dm_message` and the server pushes the
/// frame back to every participant (the sender included), so a freshly sent
/// message — and any message the other participant sends — lands here,
/// deduped on `message_id`, and the list rebuilds via `rev`.
///
/// `frame_seq` must be `gateway.incoming()` (the per-frame value signal); this
/// is the same "watch every frame" side-effect idiom as `app.rs`'s
/// `gateway_incoming_effect`, but scoped to DM frames only and mounted inside
/// the live DM overlay so it only does work when the overlay is open.
pub fn dm_incoming_effect(
    frame_seq: Signal<Option<discord_server::server_settings::WsServerMsg>>,
    live_dms: Signal<Vec<Dm>>,
    active: Signal<Option<i64>>,
    msgs: Rc<RefCell<Vec<LiveDmMsg>>>,
    rev: Signal<u32>,
) -> Element {
    let dm_buf = msgs.clone();
    let dm_rev = rev.clone();
    let dm_active = active.clone();
    let render =
        move |frame: &Option<discord_server::server_settings::WsServerMsg>| -> Element {
            if let Some(discord_server::server_settings::WsServerMsg::DmChanged { .. }) = frame {
                crate::group_dm::refresh(live_dms, dm_active, dm_buf.clone(), dm_rev);
            }
            if let Some(discord_server::server_settings::WsServerMsg::DmMessage {
                message_id,
                dm_id,
                author_username,
                author_avatar,
                author_decoration,
                content,
                created_at,
                sticker,
                ..
            }) = frame
            {
                let dm_id = *dm_id;
                // A sticker message has no text: its row shows the sticker.
                let content = &crate::sticker_msgs::dm_body(*message_id, sticker.as_ref(), content);
                // The author's avatar rides the frame: register it so the DM
                // pane's rows (and the rail) draw it instead of the initial.
                crate::auth::remember_avatar(author_username.as_str(), author_avatar.clone());
                crate::auth::remember_avatar_decoration(author_username.as_str(), author_decoration.clone());
                // A message in a DM this client has never seen (the other
                // person just started it) means the list is stale: refetch it
                // so the new row shows up live.
                if !live_dms.get().iter().any(|d| d.channel_id == dm_id) {
                    crate::group_dm::refresh(live_dms, dm_active, dm_buf.clone(), dm_rev);
                    return ui! {
                        view(style = StyleRules {
                            height: Some(px(0.0)),
                            ..Default::default()
                        }) {}
                    };
                }
                // Only buffer frames for the currently-open conversation —
                // the buffer holds exactly one DM's history at a time, and
                // re-selecting a DM re-fetches its history anyway, so
                // off-screen DMs never accumulate stale rows.
                if dm_active.get() == Some(dm_id) {
                    let changed = {
                        let mut buf = dm_buf.borrow_mut();
                        // Dedup: a `DmMessage` frame can be delivered more than
                        // once (reconnect replay, a sender's second socket).
                        // `LiveDmMsg` carries no wire `message_id`, so dedup on
                        // the wire fields the frame does carry — a replay has
                        // identical (author, content, created_at).
                        if buf.iter().any(|m| {
                            m.0 == *author_username
                                && m.1 == *content
                                && m.2 == *created_at
                        }) {
                            return ui! {
                                view(style = StyleRules {
                                    height: Some(px(0.0)),
                                    ..Default::default()
                                }) {}
                            };
                        }
                        buf.push((
                            author_username.clone(),
                            content.clone(),
                            *created_at,
                            None,
                        ));
                        true
                    };
                    if changed {
                        dm_rev.set(dm_rev.get() + 1);
                    }
                }
            }
            ui! {
                view(style = StyleRules {
                    height: Some(px(0.0)),
                    ..Default::default()
                }) {}
            }
        };

    ui! {
        match frame_seq.get() {
            key => {{ (render)(&key) }},
        }
    }
}

// --- full-screen overlay -----------------------------------------------------

/// The whole live DM area: the list column + the active conversation + the
/// gateway `DmMessage` inbound effect. This is the surface the rail entry
/// mounts (inside its own full-screen overlay region built in `app.rs`, the
/// same paint-last idiom as the mock `dm_region`).
///
/// `live_dms` is the fetched conversation list, `active` the selected DM id,
/// `msgs`/`rev` the fetched-history buffer + rebuild counter, `new_id` the
/// "Find or start a conversation" draft, `friends`/`members` the people it
/// searches, and `frame_seq` the gateway's per-frame value
/// signal (the effect watches it for `DmMessage` frames). All are owned in
/// `app_shell` scope so state survives a close/re-open.
pub fn live_dm_screen(
    live_dms: Signal<Vec<Dm>>,
    active: Signal<Option<i64>>,
    msgs: Rc<RefCell<Vec<LiveDmMsg>>>,
    rev: Signal<u32>,
    new_id: Signal<String>,
    friends: Signal<Vec<crate::friends_view::FriendRow>>,
    members: Signal<Vec<crate::moderation::MemberInfo>>,
    frame_seq: Signal<Option<discord_server::server_settings::WsServerMsg>>,
    friends_entry: Rc<dyn Fn() -> Element>,
    friends_open: Signal<bool>,
    friends_panel: Rc<dyn Fn() -> Element>,
    presence: Rc<RefCell<HashMap<i64, String>>>,
    presence_rev: Signal<u32>,
    blocked: Signal<Vec<crate::blocks::BlockedUser>>,
    send_failed: Signal<bool>,
    profile_entry: Rc<dyn Fn() -> Element>,
) -> Element {
    let effect = dm_incoming_effect(frame_seq, live_dms, active.clone(), msgs.clone(), rev.clone());
    let picker: Signal<Option<crate::group_dm::Picker>> = signal(None);
    let members_open = signal(true);
    let picker_el = crate::group_dm::picker_dialog(picker, live_dms, active, msgs.clone(), rev);
    // Main area: the selected DM conversation, or — while the Friends panel
    // is open (toggled by the "Friends" entry at the top of the list column)
    // — the panel itself. `Element` is not `Clone`, so the panel and the
    // entry both enter as factories; all their state is signals owned in
    // app_shell scope, so rebuilding per render is cheap and state-stable.
    let conv_msgs = msgs.clone();
    let conv_dms = live_dms.clone();
    let conv_active = active.clone();
    let conv_rev = rev.clone();
    let main = ui! {
        if friends_open.get() {
            { (friends_panel)() }
        } else {
            {
                live_dm_conversation(
                    conv_dms.clone(),
                    conv_active.clone(),
                    conv_msgs.clone(),
                    conv_rev.clone(),
                    picker,
                    members_open,
                    blocked,
                    send_failed,
                )
            }
        }
    };
    ui! {
        view(style = StyleRules {
            width: Some(pct(100.0)),
            height: Some(pct(100.0)),
            flex_direction: Some(FlexDirection::Row),
            overflow: Some(Overflow::Hidden),
            position: Some(runtime_core::Position::Relative),
            ..Default::default()
        }) {
            // On a phone only one of the list and the conversation shows.
            view(style = move || StyleRules {
                flex_direction: Some(FlexDirection::Row),
                flex_shrink: Some(grow(0.0)),
                flex_grow: Some(grow(if crate::app::mobile::is_phone() && !crate::app::mobile::hidden(crate::app::mobile::Pane::List) { 1.0 } else { 0.0 })),
                width: crate::app::mobile::hidden(crate::app::mobile::Pane::List).then(|| px(0.0)),
                overflow: Some(Overflow::Hidden),
                ..Default::default()
            }) {
                live_dm_list(live_dms.clone(), active.clone(), msgs.clone(), rev.clone(), new_id, friends, members, friends_entry, picker, presence.clone(), presence_rev.clone(), friends_open.clone(), profile_entry.clone())
            }
            view(style = move || StyleRules {
                flex_direction: Some(FlexDirection::Row),
                flex_grow: Some(grow(if crate::app::mobile::hidden(crate::app::mobile::Pane::Chat) { 0.0 } else { 1.0 })),
                width: crate::app::mobile::hidden(crate::app::mobile::Pane::Chat).then(|| px(0.0)),
                overflow: Some(Overflow::Hidden),
                ..Default::default()
            }) {
                main
            }
            effect
            picker_el
        }
    }
}
