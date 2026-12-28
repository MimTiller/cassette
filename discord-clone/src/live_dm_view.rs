//! `live_dm_view` — the LIVE direct-messages surface: a list of the
//! signed-in user's real DM conversations (fetched from the backend's
//! `list_dms`) plus a conversation view with a working composer and a "Find
//! or start a conversation" search that starts a DM with a friend or a member
//! of the open server (`start_dm`).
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
//! - `live_dm_messages` holds the messages of the DMs that were opened.
//! - Rows reuse `crate::app::message_row` for visual consistency with the
//!   live channel message list.
//!
//! Sending: the composer hands the message to `crate::app::outbox`, which
//! shows it until the server's copy arrives as a `WsServerMsg::DmMessage`
//! frame (see `crate::app::directs`), as in a channel.

use crate::theme;
use std::rc::Rc;

use discord_server::dms::DmParticipant;
use runtime_core::accessibility::Role;
use runtime_core::primitives::portal::ElementSide;
use runtime_core::{
    AlignItems, Element, FlexDirection, JustifyContent, Memo, Overflow, Position, Ref, Signal,
    StyleRules, TextAreaHandle, Tokenized, ViewHandle, component, fragment, icon, memo, rx, signal, switch,
    ui,
};

use crate::app::completions::{CompletionList, Completions, Names};
use crate::app::dm_history::DmHistory;
use crate::app::friend_picker::PickFor;
use crate::app::member_list::{MembersButton, MembersPlace, People};
use crate::app::message_box::{BoxPicker, MessageField, PickerButton, PickerPanel};
use crate::app::{
    drafts, format_day_label, format_full_when, format_when, local_day_clock, message_row, outbox, pages, row_key,
    same_group, PresenceRole,
};
use crate::dms::Dm;
use crate::connection_bar::ConnectionBar;
use crate::controls::{on_press_key, on_press_or_menu};
use crate::conversation_start::ConversationStart;
use crate::count_badge::CountBadge;
use crate::day_line::DayLine;
use crate::group_dm::GroupMembers;
use crate::hint::{Hint, HintPlace};
use crate::icon_button::{IconButton, IconButtonSize, Press};
use crate::message_scroller::{Follow, MessageScroller};
use crate::missing_messages::MissingMessages;
use crate::pick_row::PickRow;
use crate::presence_dot::{DotSize, PresenceDot};
use crate::skeleton::{Skeleton, SkeletonKind};
use crate::typing_indicator::TypingIndicator;
use crate::unsent_message::UnsentMessage;
use crate::style_helpers::{col, pct, px, section_label, rounded};
use crate::styles::{
    DirectBar, DmName, DmNameButton, HomeRow, HomeRowFill, HomeRowName, HomeRowNameTone, HomeRowTall, HomeRowTexts, MessageArea, MessageAreaNarrow,
    MessageBox, MessageButtons, MessageLine, PickName, PICK_FACE_PX,
};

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
/// `author_username`, `content`, `created_at` (UTC epoch ms),
/// `edited_at` (UTC epoch ms, `None` until the first edit), and the wire
/// `message_id` that row actions and dedup key on.
pub(crate) type LiveDmMsg = (String, String, i64, Option<i64>, i64);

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

/// Open the DM with `user_id`, starting it if needed, and select it; `opened`
/// runs once it is. `start_dm` is idempotent (an existing conversation comes
/// back as-is); its messages are then fetched the same way a list-row tap does.
pub(crate) fn open_dm_with(
    user_id: i64,
    live_dms: Signal<Vec<Dm>>,
    active: Signal<Option<i64>>,
    msgs: DmHistory,
    opened: impl FnOnce() + 'static,
) {
    // Called from popups that close, so the reply is anchored to the shell
    // (which owns the DM state).
    runtime_core::spawn_then_in(&crate::app::shell_alive(), crate::backend::start_dm(user_id), move |result| {
        let dm = match result {
            Ok(dm) => dm,
            Err(e) => return crate::toast::failed(e),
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
        msgs.load(dm_id);
        opened();
    });
}

/// Take the conversation `dm_id` off the list. The live connection says when it
/// is gone.
pub(crate) fn close_dm(dm_id: i64) {
    runtime_core::spawn_then_in(&crate::app::shell_alive(), crate::backend::close_dm(dm_id), |result| {
        if let Err(why) = result {
            crate::toast::failed(why);
        }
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

/// The candidates whose username or display name contains `query`
/// (case-insensitive), at most `limit` of them.
fn dm_matches(candidates: &[(i64, String)], query: &str, limit: usize) -> Vec<(i64, String)> {
    let q = query.trim().to_lowercase();
    let is_in = |name: &str| name.to_lowercase().contains(&q);
    candidates
        .iter()
        .filter(|(_, name)| is_in(name) || is_in(&crate::auth::shown_name(name)))
        .take(limit)
        .cloned()
        .collect()
}

/// Somebody the search found. A press opens the conversation with them.
#[component]
fn FoundPerson(
    #[prop(static)] user_id: i64,
    #[prop(static)] name: String,
    #[prop(required)] live_dms: Signal<Vec<Dm>>,
    #[prop(required)] active: Signal<Option<i64>>,
    #[prop(required)] msgs: DmHistory,
    #[prop(required)] query: Signal<String>,
    #[prop(required)] friends_open: Signal<bool>,
) -> Element {
    let open = move || {
        // The conversation takes the place of the friends page.
        open_dm_with(user_id, live_dms, active, msgs.clone(), move || friends_open.set(false));
        query.set(String::new());
    };
    ui! {
        PickRow(test_id = "live-dm-find-result", on_press = open) {
            { crate::avatar_chip::avatar_chip(&name, theme::ACCENT, PICK_FACE_PX) }
            text(style = PickName()) { crate::auth::shown_name(&name) }
        }
    }
}

/// "Find or start a conversation" at the top of the DM list: typing filters
/// friends and members of the open server, and tapping a match opens (or
/// starts) the DM with them and clears the box.
fn live_dm_find_row(
    live_dms: Signal<Vec<Dm>>,
    active: Signal<Option<i64>>,
    msgs: DmHistory,
    friends: Signal<Vec<crate::friends_view::FriendRow>>,
    members: Signal<Vec<crate::moderation::MemberInfo>>,
    friends_open: Signal<bool>,
) -> Element {
    let query = signal(String::new());
    let on_change = move |s: String| {
        query.set(s);
    };
    let input_style = StyleRules {
        font_size: Some(px(13.0)),
        ..crate::style_helpers::text_field_style()
    };
    // `None` while nothing is typed.
    let found = memo(move || {
        let q = query.get();
        (!q.trim().is_empty()).then(|| dm_matches(&dm_candidates(&friends.get(), &members.get()), &q, 8))
    });
    let results = switch(
        move || found.get(),
        move |found: &Option<Vec<(i64, String)>>| match found {
            None => fragment(Vec::new()),
            Some(found) if found.is_empty() => ui! {
                text(style = StyleRules {
                    font_size: Some(px(12.0)),
                    color: Some(col(theme::TEXT_MUTED)),
                    padding_top: Some(px(6.0)),
                    padding_left: Some(px(4.0)),
                    ..Default::default()
                }) { "No friends or members match".to_string() }
            },
            Some(found) => {
                let (found, msgs) = (found.clone(), msgs.clone());
                ui! {
                    view(style = StyleRules {
                        flex_direction: Some(FlexDirection::Column),
                        padding_top: Some(px(4.0)),
                        ..Default::default()
                    }) {
                        for (user_id, name) in found, key = user_id {
                            FoundPerson(
                                user_id = user_id,
                                name = name,
                                live_dms = live_dms,
                                active = active,
                                msgs = msgs.clone(),
                                query = query,
                                friends_open = friends_open,
                            )
                        }
                    }
                }
            }
        },
    );
    ui! {
        view(style = StyleRules {
            flex_direction: Some(FlexDirection::Column),
            padding_top: Some(px(10.0)),
            padding_bottom: Some(px(8.0)),
            padding_left: Some(px(8.0)),
            padding_right: Some(px(8.0)),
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
    use super::{dm_candidates, dm_matches};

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
            (2u8, 7, "zed".to_string()),
            (0u8, 8, "incoming".to_string()),
            (1u8, 9, "outgoing".to_string()),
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
}

#[cfg(test)]
mod tests {
    use super::{DmParticipant, DmRow, LiveDmMsg, dm_rows, row_key};

    fn msg(id: i64) -> LiveDmMsg {
        by("amy", id)
    }

    fn by(author: &str, id: i64) -> LiveDmMsg {
        on(1, author, id)
    }

    /// A message of the `day`th day from a fixed one, always at the same time.
    fn on(day: i64, author: &str, id: i64) -> LiveDmMsg {
        (author.to_string(), "hi".to_string(), 1_798_000_000_000 + day * 86_400_000, None, id)
    }

    fn rows(buf: &[LiveDmMsg], blocked: &[&str], shown: &[i64]) -> Vec<DmRow> {
        let blocked: Vec<String> = blocked.iter().map(|b| b.to_string()).collect();
        dm_rows(buf, &[], "amy", &blocked, shown, &[], 0, 0)
    }

    /// Each row as its message ids, with a `+` where it joins the row above.
    fn sketch(rows: &[DmRow]) -> Vec<String> {
        rows.iter()
            .map(|row| match row {
                DmRow::Missing(_) => "missing".to_string(),
                DmRow::Start(_) => "start".to_string(),
                DmRow::Day(_) => "day".to_string(),
                DmRow::Hidden(ids) => format!("hidden {ids:?}"),
                DmRow::Message { id, grouped, .. } => format!("{}{id}", if *grouped { "+" } else { "" }),
                DmRow::Unsent(row) => format!("unsent {}", row.body),
            })
            .collect()
    }

    #[test]
    fn a_message_that_arrives_leaves_the_rows_above_as_they_were() {
        let mut buf = vec![by("amy", 1), by("amy", 2), by("bo", 3)];
        let before: Vec<u64> = rows(&buf, &[], &[]).iter().map(row_key).collect();
        buf.push(by("bo", 4));
        let after: Vec<u64> = rows(&buf, &[], &[]).iter().map(row_key).collect();
        assert_eq!(after.len(), before.len() + 1);
        assert_eq!(after[..before.len()], before);
    }

    #[test]
    fn a_blocked_run_is_one_row_until_it_is_shown() {
        let buf = [by("amy", 1), by("zed", 2), by("zed", 3), by("amy", 4)];
        assert_eq!(sketch(&rows(&buf, &["zed"], &[])), ["day", "1", "hidden [2, 3]", "4"]);
        assert_eq!(sketch(&rows(&buf, &["zed"], &[2, 3])), ["day", "1", "2", "+3", "4"]);
    }

    #[test]
    fn an_edited_message_keeps_its_own_header() {
        let mut buf = vec![msg(1), msg(2), msg(3)];
        buf[1].3 = Some(2_000);
        assert_eq!(sketch(&rows(&buf, &[], &[])), ["day", "1", "2", "+3"]);
    }

    #[test]
    fn the_others_in_a_group_open_their_cards() {
        let person = |user_id, name: &str| DmParticipant {
            user_id,
            username: name.to_string(),
            display_name: None,
            avatar_url: None,
            avatar_decoration: None,
        };
        let buf = [by("amy", 1), by("bo", 2), by("cy", 3), by("left", 4)];
        let rows = dm_rows(&buf, &[], "amy", &[], &[], &[person(8, "bo"), person(9, "cy")], 0, 0);
        let cards: Vec<Option<i64>> = rows
            .iter()
            .filter_map(|row| match row {
                DmRow::Message { card, .. } => Some(*card),
                _ => None,
            })
            .collect();
        assert_eq!(cards, [None, Some(8), Some(9), None]);
    }

    #[test]
    fn a_line_stands_over_the_first_message_of_a_day() {
        let buf = [on(1, "amy", 1), on(1, "amy", 2), on(2, "amy", 3), on(4, "bo", 4)];
        let rows = rows(&buf, &[], &[]);
        assert_eq!(sketch(&rows), ["day", "1", "+2", "day", "3", "day", "4"]);
        assert_ne!(rows[0], rows[3]);
    }
}

/// The size of a conversation's picture in the list, in the bar over it, and
/// where it starts.
const DIRECT_FACE_PX: f32 = 32.0;
const BAR_FACE_PX: f32 = 24.0;
const START_FACE_PX: f32 = 80.0;

/// The picture of a conversation: the other person's, or a group's icon.
#[component]
fn DirectFace(#[prop(required)] dm: Dm, #[prop(static)] size: f32) -> Element {
    if let Some((_, handle)) = other_person(&dm) {
        return crate::avatar_chip::avatar_chip(&handle, theme::ACCENT, size);
    }
    ui! {
        view(style = StyleRules {
            width: Some(px(size)),
            height: Some(px(size)),
            flex_shrink: Some(grow(0.0)),
            align_items: Some(AlignItems::Center),
            justify_content: Some(JustifyContent::Center),
            background: Some(col(theme::ACCENT)),
            ..rounded(size / 2.0)
        }) {
            icon(icons_lucide::USERS).color(|| theme::live(theme::TEXT_ON_ACCENT)).size(size * 0.56)
        }
    }
}

/// The picture of a conversation with the status of the person it is with, on
/// something of the colour `ring`.
#[component]
fn FaceAndStatus(
    #[prop(required)] dm: Dm,
    #[prop(static)] size: f32,
    #[prop(static)] dot: DotSize,
    #[prop(required)] presence_role: PresenceRole,
    #[prop(reactive)] ring: &'static str,
) -> Element {
    let person = other_person(&dm).map(|(user_id, _)| user_id);
    ui! {
        view(style = StyleRules {
            position: Some(Position::Relative),
            flex_shrink: Some(grow(0.0)),
            ..Default::default()
        }) {
            DirectFace(dm = dm, size = size)
            if let Some(person) = person {
                PresenceDot(size = dot, role = rx!(presence_role(person)), ring = ring)
            }
        }
    }
}

/// One conversation of the list: the other person's picture with their
/// presence, or a group's icon, its title, and how many messages wait there. A
/// press opens it, in place of the friends page. A right press on a person's
/// opens their menu. The button that comes up under the pointer closes it, or
/// for a group, which would not come back, asks whether to leave.
#[component]
fn DirectLine(
    #[prop(required)] dm: Dm,
    #[prop(required)] active: Signal<Option<i64>>,
    #[prop(required)] msgs: DmHistory,
    #[prop(required)] presence_role: PresenceRole,
    #[prop(required)] unread_in: Rc<dyn Fn(i64) -> i64>,
    #[prop(required)] friends_open: Signal<bool>,
) -> Element {
    let dm_id = dm.channel_id;
    let person = other_person(&dm).map(|(user_id, _)| user_id);

    let hovered = signal(false);
    let selected = memo(move || active.get() == Some(dm_id) && !friends_open.get());
    let unread = memo(move || unread_in(dm_id));
    let fill = rx!(match (selected.get(), hovered.get()) {
        (true, _) => HomeRowFill::Open,
        (false, true) => HomeRowFill::Lit,
        (false, false) => HomeRowFill::Rest,
    });
    let tone = rx!(if selected.get() || hovered.get() || unread.get() > 0 {
        HomeRowNameTone::Bright
    } else {
        HomeRowNameTone::Rest
    });
    let face = dm.clone();
    let members = dm.is_group.then(|| format!("{} Members", dm.participants.len()));
    let (way_out, go): (&'static str, Press) = if dm.is_group {
        let dm = dm.clone();
        ("Leave Group", Press::from(move || crate::group_dm::ask_leave(&dm)))
    } else {
        ("Close DM", Press::from(move || close_dm(dm_id)))
    };
    let open = Rc::new(move || {
        friends_open.set(false);
        active.set(Some(dm_id));
        crate::app::mobile::show(crate::app::mobile::Pane::Chat);
        // A reload opens it again.
        crate::auth::save_last_view_dm(dm_id);
        msgs.load(dm_id);
    });
    let key = open.clone();
    ui! {
        view(
            style = HomeRow()
                .fill(fill)
                .tall(rx!(if crate::app::mobile::is_phone() { HomeRowTall::Yes } else { HomeRowTall::No })),
            test_id = "live-dm-row",
        ) {
            FaceAndStatus(
                dm = face,
                size = DIRECT_FACE_PX,
                presence_role = presence_role,
                ring = rx!(match (selected.get(), hovered.get()) {
                    (true, _) => theme::BG_SELECTED,
                    (false, true) => theme::BG_HOVER,
                    (false, false) => theme::BG_SECONDARY,
                }),
            )
            view(style = HomeRowTexts()) {
                text(style = HomeRowName().tone(tone)) {
                    move || {
                        crate::mentions::people_revision();
                        crate::group_dm::dm_title(&dm)
                    }
                }
                if let Some(members) = members {
                    text(style = StyleRules {
                        font_size: Some(px(12.0)),
                        color: Some(col(theme::TEXT_MUTED)),
                        ..Default::default()
                    }) { members }
                }
            }
            CountBadge(count = unread, test_id = "dm-unread-badge")
            if hovered.get() {
                IconButton(
                    test_id = "dm-close",
                    label = way_out,
                    glyph = icons_lucide::X,
                    size = IconButtonSize::Small,
                    on_press = go.clone(),
                )
            }
        }
        .a11y_role(Role::Button)
        .focusable(true)
        .on_key_down(on_press_key(move || key()))
        .on_hover(move |on| hovered.set(on))
        .on_touch(on_press_or_menu(
            move |_, _| open(),
            move |x, y| {
                if let Some(person) = person {
                    crate::mentions::open_user_menu(person, x, y);
                }
            },
        ))
    }
}

/// The live DM list column: the "Find or start a conversation" field, the
/// Friends entry, a "DIRECT MESSAGES" section label, a scrollable list of
/// `live_dms` rows, and the profile bar. Each row redraws by itself, so the
/// field keeps its caret while people come and go and conversations change.
fn live_dm_list(
    live_dms: Signal<Vec<Dm>>,
    active: Signal<Option<i64>>,
    msgs: DmHistory,
    friends: Signal<Vec<crate::friends_view::FriendRow>>,
    members: Signal<Vec<crate::moderation::MemberInfo>>,
    friends_entry: Rc<dyn Fn() -> Element>,
    friend_picker: Signal<Option<PickFor>>,
    presence_role: PresenceRole,
    unread_in: Rc<dyn Fn(i64) -> i64>,
    friends_open: Signal<bool>,
    profile_entry: Rc<dyn Fn() -> Element>,
    loaded: Signal<bool>,
) -> Element {
    // Fills the list pane on a phone (see `live_dm_screen`).
    let column_style = move || StyleRules {
        width: Some(if crate::app::mobile::is_phone() { pct(100.0) } else { px(240.0) }),
        background: Some(col(theme::BG_SECONDARY)),
        border_right_width: Some(border_width(1.0)),
        border_right_color: Some(col(theme::BG_TERTIARY)),
        flex_direction: Some(FlexDirection::Column),
        overflow: Some(Overflow::Hidden),
        ..Default::default()
    };
    let find_row = live_dm_find_row(live_dms, active, msgs.clone(), friends, members, friends_open);
    let entry = (friends_entry)();
    ui! {
        view(style = column_style) {
            find_row
            view(style = StyleRules { padding_top: Some(px(8.0)), ..Default::default() }) { entry }
            view(style = StyleRules {
                flex_direction: Some(FlexDirection::Row),
                align_items: Some(AlignItems::Center),
                padding_top: Some(px(12.0)),
                padding_bottom: Some(px(4.0)),
                padding_left: Some(px(20.0)),
                padding_right: Some(px(16.0)),
                ..Default::default()
            }) {
                text(style = StyleRules { flex_grow: Some(grow(1.0)), ..section_label() }) { "Direct Messages".to_string() }
                IconButton(
                    test_id = "new-group-dm",
                    label = "Create Group DM",
                    glyph = icons_lucide::PLUS,
                    size = IconButtonSize::Small,
                    on_press = move || friend_picker.set(Some(PickFor::NewGroup)),
                )
            }
            view(style = StyleRules {
                flex_grow: Some(grow(1.0)),
                overflow: Some(Overflow::Hidden),
                ..Default::default()
            }) {
                if !loaded.get() {
                    Skeleton(kind = SkeletonKind::Directs)
                } else if live_dms.get().is_empty() {
                    Hint(
                        text = "No direct messages yet. Find somebody above to start one.",
                        glyph = Some(icons_lucide::MESSAGE_CIRCLE),
                        place = HintPlace::Top,
                    )
                }
                scroll_view(style = StyleRules {
                    flex_grow: Some(grow(1.0)),
                    ..Default::default()
                }) {
                    for dm in live_dms, key = row_key(&dm) {
                        DirectLine(
                            dm = dm,
                            active = active,
                            msgs = msgs.clone(),
                            presence_role = presence_role.clone(),
                            unread_in = unread_in.clone(),
                            friends_open = friends_open,
                        )
                    }
                }
            }
            // The profile bar at the bottom of the list column, as the
            // server sidebar has it (Discord convention).
            { (profile_entry)() }
        }
    }
}

// --- conversation ------------------------------------------------------------

/// One row of the open conversation.
#[derive(Debug, Clone, PartialEq)]
enum DmRow {
    /// This conversation has older messages, or none could be loaded.
    Missing(i64),
    /// The start of the conversation.
    Start(Dm),
    /// The line over the first message of a day.
    Day(String),
    /// A run of blocked people's messages, by id.
    Hidden(Vec<i64>),
    Message {
        id: i64,
        author: String,
        /// Whose card and menu the author's name and picture open.
        card: Option<i64>,
        body: String,
        when: String,
        full: String,
        edited: bool,
        grouped: bool,
        /// Moves when names change, so that rows draw the new ones.
        names_rev: u64,
    },
    /// A message of yours that the server does not have yet.
    Unsent(outbox::UnsentRow),
}

impl DmRow {
    fn render(&self, revealed: Signal<Vec<i64>>, msgs: &DmHistory) -> Element {
        match self {
            DmRow::Missing(conversation) => {
                let (conversation, msgs) = (*conversation, msgs.clone());
                ui! { MissingMessages(conversation = conversation, on_press = move || msgs.load_missing(conversation)) }
            }
            DmRow::Start(dm) => {
                let dm = dm.clone();
                ui! { DirectStart(dm = dm) }
            }
            DmRow::Day(day) => {
                let day = day.clone();
                ui! { DayLine(day = day) }
            }
            DmRow::Hidden(ids) => crate::blocks::hidden_run_row(ids.clone(), revealed),
            DmRow::Message { author, card, body, when, full, edited, grouped, .. } => message_row(
                author,
                theme::ACCENT,
                body,
                when.clone(),
                full.clone(),
                *edited,
                *grouped,
                card.map(crate::mentions::author_press),
            ),
            DmRow::Unsent(row) => {
                let row = row.clone();
                ui! { UnsentMessage(row = row) }
            }
        }
    }
}

/// The rows for the messages in `buf` (oldest first), and after them those of
/// `me` that are `unsent`. A line stands over the first message of each day.
/// Consecutive messages by one author share a header, and a run of messages from
/// `blocked` people folds into one row until its ids are among `shown`. The
/// names of the `others` in the conversation open their cards.
fn dm_rows(
    buf: &[LiveDmMsg],
    unsent: &[outbox::Waiting],
    me: &str,
    blocked: &[String],
    shown: &[i64],
    others: &[DmParticipant],
    now: i64,
    names_rev: u64,
) -> Vec<DmRow> {
    let mut rows = Vec::with_capacity(buf.len());
    let mut hidden: Vec<i64> = Vec::new();
    // Who wrote the message above and when, while a message can join it.
    let mut above: Option<(&str, i64)> = None;
    let mut last_day: Option<i64> = None;
    for (author, body, sent, edited_at, id) in buf {
        if blocked.contains(author) && !shown.contains(id) {
            hidden.push(*id);
            continue;
        }
        if !hidden.is_empty() {
            rows.push(DmRow::Hidden(std::mem::take(&mut hidden)));
            above = None;
        }
        let sent = ms_to_secs(*sent);
        let day = local_day_clock(sent).0;
        if last_day.is_none_or(|last| day > last) {
            rows.push(DmRow::Day(format_day_label(sent)));
            above = None;
            last_day = Some(day);
        }
        let edited = edited_at.is_some();
        rows.push(DmRow::Message {
            id: *id,
            author: author.clone(),
            card: others.iter().find(|p| p.username == *author).map(|p| p.user_id),
            body: body.clone(),
            when: format_when(sent, now),
            full: format_full_when(sent),
            edited,
            // An edited message keeps its own header, where the marker stands.
            grouped: !edited && above.is_some_and(|(who, at)| same_group(who, at, author, sent)),
            names_rev,
        });
        above = Some((author, sent));
    }
    if !hidden.is_empty() {
        rows.push(DmRow::Hidden(hidden));
        above = None;
    }
    for message in unsent {
        let day = local_day_clock(message.sent()).0;
        if last_day.is_none_or(|last| day > last) {
            rows.push(DmRow::Day(format_day_label(message.sent())));
            above = None;
            last_day = Some(day);
        }
        rows.push(DmRow::Unsent(message.row(me, above, now, names_rev)));
        above = Some((me, message.sent()));
    }
    rows
}

/// The open conversation: its title, its messages and the message box, with a
/// group's member list beside them. Each part redraws by itself, so a message
/// that arrives adds one row and leaves the others and the message box alone.
fn live_dm_conversation(
    live_dms: Signal<Vec<Dm>>,
    active: Signal<Option<i64>>,
    msgs: DmHistory,
    message_picker: Signal<Option<BoxPicker>>,
    friend_picker: Signal<Option<PickFor>>,
    members_pref: Signal<Option<bool>>,
    people: People,
    blocked: Signal<Vec<crate::blocks::BlockedUser>>,
    rename: AskName,
) -> Element {
    let open_dm = memo(move || {
        let open = active.get()?;
        live_dms.get().into_iter().find(|dm| dm.channel_id == open)
    });
    let follow = Follow::new();
    follow.hold_for_older(active);
    {
        let follow = follow.clone();
        runtime_core::effect!({
            let _ = active.get();
            follow.open_at_newest();
        });
    }
    // Blocked messages the reader chose to show, by id.
    let revealed: Signal<Vec<i64>> = signal(Vec::new());
    let pages = memo(move || active.get().map(pages::of).unwrap_or_default());
    let history = msgs.clone();
    let rows = memo(move || {
        crate::mentions::revision();
        let Some(open) = active.get() else { return Vec::new() };
        let page = pages.get();
        let me = crate::auth::current_username();
        let mut here = history.of(open);
        // What came in live waits for the conversation's newest page, unless it
        // is your own.
        if !page.here {
            here.retain(|m| m.0 == me && pages::is_fresh(m.4));
        }
        let blocked: Vec<String> = blocked.get().into_iter().map(|b| b.username).collect();
        let mut others = open_dm.get().map(|dm| dm.participants).unwrap_or_default();
        others.retain(|p| p.username != me);
        let mut rows = dm_rows(
            &here,
            &outbox::waiting_in(open),
            &me,
            &blocked,
            &revealed.get(),
            &others,
            crate::data::now_secs(),
            crate::mentions::names_version(),
        );
        if page.more || (page.lost && !page.here) {
            rows.insert(0, DmRow::Missing(open));
        } else if let Some(dm) = open_dm.get().filter(|_| page.here) {
            rows.insert(0, DmRow::Start(dm));
        }
        rows
    });
    let beside = people.clone();
    let is_group = memo(move || open_dm.with(|dm| dm.as_ref().is_some_and(|dm| dm.is_group)));
    ui! {
        view(style = StyleRules {
            position: Some(Position::Relative),
            flex_grow: Some(grow(1.0)),
            flex_direction: Some(FlexDirection::Row),
            overflow: Some(Overflow::Hidden),
            ..Default::default()
        }) {
            view(style = StyleRules {
                flex_grow: Some(grow(1.0)),
                min_width: Some(px(0.0)),
                background: Some(col(theme::BG_PRIMARY)),
                flex_direction: Some(FlexDirection::Column),
                overflow: Some(Overflow::Hidden),
                ..Default::default()
            }) {
                if active.get().is_some() {
                    DmHeader(dm = open_dm, friend_picker = friend_picker, members_pref = members_pref, people = people.clone(), rename = rename.clone())
                    DmMessages(rows = rows, follow = follow.clone(), revealed = revealed, msgs = msgs.clone())
                    TypingIndicator(conversation = active)
                    DmComposer(active = active, dm = open_dm, follow = follow.clone(), picker = message_picker)
                } else {
                    Hint(text = "Select a conversation", glyph = Some(icons_lucide::MESSAGE_CIRCLE))
                }
            }
            if is_group.get() && crate::app::members_visible(members_pref) {
                MembersPlace(pref = members_pref) {
                    GroupMembers(dm = open_dm, people = beside.clone())
                }
            }
        }
    }
}

/// The open conversation's messages, or grey shapes while they are on their way.
#[component]
fn DmMessages(
    #[prop(required)] rows: Memo<Vec<DmRow>>,
    #[prop(required)] follow: Follow,
    #[prop(required)] revealed: Signal<Vec<i64>>,
    #[prop(required)] msgs: DmHistory,
) -> Element {
    ui! {
        if !rows.get().is_empty() {{
            let msgs = msgs.clone();
            ui! {
                MessageScroller(test_id = "dm-scroll", follow = follow.clone()) {
                    for row in rows, key = row_key(&row) {
                        { row.render(revealed, &msgs) }
                    }
                }
            }
        }} else {
            view(style = StyleRules { position: Some(Position::Relative), flex_grow: Some(grow(1.0)), ..Default::default() }) {
                Skeleton(kind = SkeletonKind::Messages)
            }
        }
    }
}

/// What stands over the first message of `dm`.
#[component]
fn DirectStart(#[prop(required)] dm: Dm) -> Element {
    let title = {
        let dm = dm.clone();
        memo(move || {
            crate::mentions::people_revision();
            crate::group_dm::dm_title(&dm)
        })
    };
    let is_group = dm.is_group;
    let about = rx!(if is_group {
        format!("Welcome to the beginning of the {} group.", title.get())
    } else {
        format!("This is the beginning of your direct message history with {}.", title.get())
    });
    let handle = other_person(&dm).map(|(_, handle)| handle).unwrap_or_default();
    // Whoever has no other name shows the username once.
    let handle = rx!(if title.get() == handle { String::new() } else { handle.clone() });
    ui! {
        ConversationStart(title = title, handle = handle, about = about) {
            DirectFace(dm = dm, size = START_FACE_PX)
        }
    }
}

/// The other person in a direct conversation, as (user id, username).
fn other_person(dm: &Dm) -> Option<(i64, String)> {
    let me = current_user_id();
    dm.participants.iter().find(|p| !dm.is_group && p.user_id != me).map(|p| (p.user_id, p.username.clone()))
}

/// Asks for another name for the group conversation with this id, now called so.
pub(crate) type AskName = Rc<dyn Fn(i64, &str)>;

/// The bar over a conversation: its picture and title, and for a group the "add
/// people" and "members" buttons.
#[component]
fn DmHeader(
    #[prop(required)] dm: Memo<Option<Dm>>,
    #[prop(required)] friend_picker: Signal<Option<PickFor>>,
    #[prop(required)] members_pref: Signal<Option<bool>>,
    #[prop(required)] people: People,
    #[prop(required)] rename: AskName,
) -> Element {
    let is_group = memo(move || dm.get().is_some_and(|dm| dm.is_group));
    let title = switch(
        move || dm.get(),
        move |dm: &Option<Dm>| match dm {
            Some(dm) => {
                let (dm, people, rename) = (dm.clone(), people.clone(), rename.clone());
                ui! { DmTitle(dm = dm, people = people, rename = rename) }
            }
            None => fragment(Vec::new()),
        },
    );
    ui! {
        view(style = DirectBar()) {
            { crate::app::mobile::back_button("dm-mobile-back", || crate::app::mobile::show(crate::app::mobile::Pane::List)) }
            title
            // The e2ee lock shows only when the backend truly encrypts;
            // IdeaChat stores plaintext, so it stays off.
            if crate::backend::capabilities().e2ee {
                view(test_id = "dm-e2ee-lock") {
                    icon(icons_lucide::LOCK).color(|| theme::live(theme::TEXT_MUTED)).size(14.0)
                }
            }
            view(style = StyleRules { flex_grow: Some(grow(1.0)), ..Default::default() }) {}
            if is_group.get() {
                view(style = StyleRules {
                    flex_direction: Some(FlexDirection::Row),
                    // A long title gives way, not the buttons.
                    flex_shrink: Some(grow(0.0)),
                    align_items: Some(AlignItems::Center),
                    gap: Some(px(4.0)),
                    ..Default::default()
                }) {
                    IconButton(
                        test_id = "group-add-people",
                        label = "Add People",
                        glyph = icons_lucide::USER_PLUS,
                        size = IconButtonSize::Large,
                        side = ElementSide::Below,
                        on_press = move || friend_picker.set(dm.get().map(|dm| PickFor::Group(dm.channel_id))),
                    )
                    MembersButton(test_id = "group-members-toggle", pref = members_pref, size = IconButtonSize::Large)
                }
            }
        }
    }
}

/// The picture and the title of `dm`. A press on a group's asks for another name
/// (`rename`); a press on a person's opens their card, a right press their menu.
#[component]
fn DmTitle(#[prop(required)] dm: Dm, #[prop(required)] people: People, #[prop(required)] rename: AskName) -> Element {
    let (id, name) = (dm.channel_id, dm.name.clone().unwrap_or_default());
    let (is_group, person) = (dm.is_group, other_person(&dm).map(|(user_id, _)| user_id));
    let popup = people.popup;
    let hovered = signal(false);
    let face = {
        let dm = dm.clone();
        ui! {
            FaceAndStatus(
                dm = dm,
                size = BAR_FACE_PX,
                dot = DotSize::Bar,
                presence_role = people.presence_role,
                ring = rx!(if hovered.get() { theme::BG_HOVER } else { theme::BG_PRIMARY }),
            )
        }
    };
    let title = ui! {
        text(style = DmName()) {
            move || {
                crate::mentions::people_revision();
                crate::group_dm::dm_title(&dm)
            }
        }
    };
    if is_group {
        return ui! {
            pressable(
                on_click = move || (rename)(id, &name),
                style = DmNameButton(),
                test_id = "group-rename",
                on_hover = move |over| hovered.set(over),
            ) {
                face
                title
                if hovered.get() || crate::app::mobile::is_phone() {
                    icon(data = icons_lucide::PENCIL, color = || theme::live(theme::TEXT_MUTED), size = 14.0)
                }
            }
        };
    }
    let Some(user_id) = person else { return title };
    let name: Ref<ViewHandle> = Ref::new();
    ui! {
        view(style = DmNameButton(), test_id = "dm-title") {
            face
            title
        }
            .bind(name)
            .on_hover(move |over| hovered.set(over))
            .a11y_role(Role::Button)
            .focusable(true)
            .on_key_down(on_press_key(move || popup.open_under(user_id, name)))
            .on_touch(on_press_or_menu(
                move |_, _| popup.open_under(user_id, name),
                move |x, y| popup.open(user_id, x, y, true),
            ))
    }
}

/// The message box under a conversation, like that of a channel. It is built
/// once and stays while messages arrive, so the caret stays in it. A sticker
/// belongs to a server, so there are none to send here.
#[component]
fn DmComposer(
    #[prop(required)] active: Signal<Option<i64>>,
    #[prop(required)] dm: Memo<Option<Dm>>,
    #[prop(required)] follow: Follow,
    #[prop(required)] picker: Signal<Option<BoxPicker>>,
) -> Element {
    let text: Signal<String> = signal(String::new());
    let field: Ref<TextAreaHandle> = Ref::new();
    let others = memo(move || {
        let me = current_user_id();
        let people = dm.get().map(|dm| dm.participants).unwrap_or_default();
        people.into_iter().filter(|p| p.user_id != me).map(|p| p.username).collect()
    });
    let completions = Completions::of(text, Names::People(others));
    drafts::keep(
        active,
        move || drafts::Draft { text: text.get(), ..Default::default() },
        move |draft| {
            text.set(draft.text);
            completions.close();
        },
        move || {
            field.with(|field| field.focus());
        },
    );
    let placeholder = memo(move || {
        // A display name can change.
        crate::mentions::revision();
        dm.with(|dm| match dm {
            Some(dm) if dm.is_group => format!("Message {}", crate::group_dm::dm_title(dm)),
            Some(dm) => format!("Message @{}", crate::group_dm::dm_title(dm)),
            None => String::new(),
        })
    });

    let send = move |body: String| {
        let Some(conversation) = active.get() else { return };
        follow.to_newest();
        outbox::send(conversation, drafts::Draft { text: body, ..Default::default() }, None);
    };
    let on_send = {
        let send = send.clone();
        move || {
            let written = text.get();
            if !written.trim().is_empty() {
                text.set(String::new());
                send(crate::emoji_shortcode::encode_direct_draft(&crate::slash_commands::run(&written)));
            }
        }
    };
    // A picked GIF is a message of its own; the typed draft stays.
    let on_gif: Rc<dyn Fn(discord_server::gifs::Gif)> = Rc::new(move |gif| {
        picker.set(None);
        send(discord_server::gifs::gif_message(&gif));
    });
    ui! {
        view(style = MessageArea().narrow(rx!(if crate::app::mobile::is_phone() { MessageAreaNarrow::Yes } else { MessageAreaNarrow::No }))) {
            CompletionList(of = completions)
            view(style = MessageBox()) {
                PickerPanel(open = picker, text = text, field = field, on_gif = Some(on_gif))
                view(style = MessageLine()) {
                    MessageField(
                        test_id = "live-dm-composer",
                        conversation = active,
                        text = text,
                        placeholder = placeholder,
                        completions = completions,
                        field = field,
                        on_send = on_send,
                    )
                    view(style = MessageButtons()) {
                        if crate::backend::capabilities().gifs {
                            PickerButton(kind = BoxPicker::Gif, open = picker)
                        }
                        PickerButton(kind = BoxPicker::Emoji, open = picker)
                    }
                }
            }
        }
    }
}

// --- the screen --------------------------------------------------------------

/// The whole live DM area: the list column and the active conversation (see
/// `app::directs`, which places it).
///
/// `live_dms` is the fetched conversation list, `active` the selected DM id,
/// `msgs` the messages of the opened conversations, `message_picker` the
/// picker over the message box, `friend_picker` the dialog that picks people
/// for a group, `members_pref` whether a group's people show beside it and
/// `people` what their rows read, `friends`/`members` the
/// people "Find or start a conversation" searches, and
/// `gateway` the connection the `DmMessage` frames come from.
/// All are owned in `app_shell` scope so state survives a close/re-open.
pub fn live_dm_screen(
    live_dms: Signal<Vec<Dm>>,
    active: Signal<Option<i64>>,
    msgs: DmHistory,
    message_picker: Signal<Option<BoxPicker>>,
    friend_picker: Signal<Option<PickFor>>,
    members_pref: Signal<Option<bool>>,
    people: People,
    friends: Signal<Vec<crate::friends_view::FriendRow>>,
    members: Signal<Vec<crate::moderation::MemberInfo>>,
    gateway: crate::backend::Gateway,
    friends_entry: Rc<dyn Fn() -> Element>,
    friends_open: Signal<bool>,
    friends_panel: Rc<dyn Fn() -> Element>,
    presence_role: PresenceRole,
    unread_in: Rc<dyn Fn(i64) -> i64>,
    blocked: Signal<Vec<crate::blocks::BlockedUser>>,
    profile_entry: Rc<dyn Fn() -> Element>,
    loaded: Signal<bool>,
    rename: AskName,
) -> Element {
    // Main area: the selected DM conversation, or — while the Friends panel
    // is open (from the "Friends" entry at the top of the list column until a
    // conversation is picked) — the panel itself. `Element` is not `Clone`, so the panel and the
    // entry both enter as factories; all their state is signals owned in
    // app_shell scope, so rebuilding per render is cheap and state-stable.
    let conv_msgs = msgs.clone();
    let conv_dms = live_dms.clone();
    let conv_active = active.clone();
    let main = ui! {
        if friends_open.get() {
            { (friends_panel)() }
        } else {
            {
                live_dm_conversation(
                    conv_dms.clone(),
                    conv_active.clone(),
                    conv_msgs.clone(),
                    message_picker,
                    friend_picker,
                    members_pref,
                    people.clone(),
                    blocked,
                    rename.clone(),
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
            // On a phone only one of the list and the conversation shows, as
            // wide as the window: a pane without a width takes that of its
            // longest line.
            view(style = move || StyleRules {
                flex_direction: Some(FlexDirection::Row),
                flex_shrink: Some(grow(0.0)),
                width: if crate::app::mobile::hidden(crate::app::mobile::Pane::List) {
                    Some(px(0.0))
                } else {
                    crate::app::mobile::is_phone().then(|| pct(100.0))
                },
                overflow: Some(Overflow::Hidden),
                ..Default::default()
            }) {
                live_dm_list(live_dms, active, msgs, friends, members, friends_entry, friend_picker, presence_role, unread_in, friends_open, profile_entry, loaded)
            }
            view(style = move || StyleRules {
                flex_direction: Some(FlexDirection::Column),
                flex_grow: Some(grow(if crate::app::mobile::hidden(crate::app::mobile::Pane::Chat) { 0.0 } else { 1.0 })),
                width: crate::app::mobile::hidden(crate::app::mobile::Pane::Chat).then(|| px(0.0)),
                overflow: Some(Overflow::Hidden),
                ..Default::default()
            }) {
                ConnectionBar(gateway = gateway)
                main
            }
        }
    }
}
