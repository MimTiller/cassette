//! The friends page: a bar with its tabs over the people of the open tab, or
//! over the form that asks somebody to be a friend. And the "Friends" row that
//! opens it, over the list of conversations.
//!
//! The list of friends and requests is the shell's. It is read when a
//! connection has its first state and with every change (see [`load`]), so the
//! page only shows it.

use std::future::Future;
use std::rc::Rc;

use icons_lucide::{CHECK, MESSAGE_SQUARE, USERS, X};
use runtime_core::accessibility::{AccessibilityTraits, Role};
use runtime_core::{
    component, icon, memo, pressable, rx, signal, ui, Element, IntoElement, Memo, Signal, StyleRules,
};

use crate::avatar_chip::avatar_chip;
use crate::backend::FriendList;
use crate::controls::{on_enter, on_press_or_menu};
use crate::count_badge::CountBadge;
use crate::hint::Hint;
use crate::icon_button::{IconButton, IconButtonSize, Press};
use crate::more_button::MoreButton;
use crate::presence_dot::{presence_status_role, PresenceDot};
use crate::search_field::SearchField;
use crate::skeleton::{Skeleton, SkeletonKind};
use crate::style_helpers::{borderless_input, col, px};
use crate::styles::{
    AddFriendBox, AddFriendBoxMood, AddFriendForm, AddFriendLine, AddFriendLineTone, AddFriendTitle,
    FriendHandle, FriendLineBox, FriendName, FriendNameLine, FriendRule, FriendStatus, FriendTexts, FriendsBar,
    FriendsBody, FriendsDivider, FriendsHeading, FriendsListBox, FriendsPane, FriendsScroll, FriendsSearch,
    FriendsTabBox, FriendsTabBoxFill, FriendsTabText, FriendsTabTextTone, FriendsTitle, HomeRow, HomeRowFill, HomeRowName,
    HomeRowNameTone, HomeRowTall, HomeRowTexts, RowActions, RowActionsReady, RowFace,
};
use crate::text_button::{ButtonKind, ButtonSize, TextButton};
use crate::theme;

/// Somebody the user has to do with, as `(tag, user_id, username)`. The tag is
/// one of [`INCOMING`], [`OUTGOING`] and [`FRIEND`].
pub type FriendRow = (u8, i64, String);
/// They asked the user to be a friend.
pub const INCOMING: u8 = 0;
/// The user asked them.
pub const OUTGOING: u8 = 1;
pub const FRIEND: u8 = 2;

/// Flatten a wire [`FriendList`] into rows.
pub fn snapshot(list: FriendList) -> Vec<FriendRow> {
    let tagged = [(INCOMING, list.incoming), (OUTGOING, list.outgoing), (FRIEND, list.accepted)];
    tagged.into_iter().flat_map(|(tag, people)| people.into_iter().map(move |u| (tag, u.user_id, u.username))).collect()
}

/// Read the relations into `rows`.
pub fn load(rows: Signal<Vec<FriendRow>>) {
    runtime_core::spawn_then_in(&crate::app::shell_alive(), crate::backend::list_friends(), move |list| {
        if let Ok(list) = list {
            rows.set(snapshot(list));
        }
    });
}

/// How many people wait for an answer from the user.
pub fn requests_in(rows: &[FriendRow]) -> i64 {
    rows.iter().filter(|row| row.0 == INCOMING).count() as i64
}

/// What the page shows under its bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FriendsTab {
    Online,
    #[default]
    All,
    Pending,
    Add,
}

impl FriendsTab {
    /// Over the list, before the number of people in it.
    fn heading(self) -> &'static str {
        match self {
            FriendsTab::Online => "Online",
            FriendsTab::All => "All friends",
            FriendsTab::Pending => "Pending",
            FriendsTab::Add => "Add Friend",
        }
    }

    /// In place of the list while nobody is in it: why, and what to do.
    fn empty_hint(self) -> &'static str {
        match self {
            FriendsTab::Online => "No friends are online right now.",
            FriendsTab::Pending => "No pending friend requests.",
            _ => "You have no friends yet. Use Add Friend to send a request.",
        }
    }
}

/// The people `tab` lists: requests to the user before their own, then by the
/// name they are shown under. `query` is looked for in that name and in the
/// username.
fn listed(
    rows: &[FriendRow],
    tab: FriendsTab,
    query: &str,
    is_online: impl Fn(i64) -> bool,
    shown: impl Fn(&str) -> String,
) -> Vec<FriendRow> {
    let query = query.trim().to_lowercase();
    let mut people: Vec<(u8, String, FriendRow)> = rows
        .iter()
        .filter(|row| match tab {
            FriendsTab::Online => row.0 == FRIEND && is_online(row.1),
            FriendsTab::All => row.0 == FRIEND,
            FriendsTab::Pending => row.0 != FRIEND,
            FriendsTab::Add => false,
        })
        .map(|row| (row.0, shown(&row.2).to_lowercase(), row.clone()))
        .filter(|(_, name, row)| name.contains(&query) || row.2.to_lowercase().contains(&query))
        .collect();
    people.sort();
    people.into_iter().map(|(_, _, row)| row).collect()
}

/// The line under somebody's name: whether they are there, or who asked whom.
fn status_line(tag: u8, presence: &str) -> &'static str {
    match (tag, presence) {
        (INCOMING, _) => "Incoming friend request",
        (OUTGOING, _) => "Outgoing friend request",
        (_, "online") => "Online",
        (_, "idle" | "away") => "Idle",
        (_, "dnd" | "do_not_disturb") => "Do Not Disturb",
        _ => "Offline",
    }
}

/// Ask the server to change what the user is to somebody. `waiting` is on until
/// it has answered. A refusal is said in a toast.
fn ask(
    waiting: Signal<bool>,
    rows: Signal<Vec<FriendRow>>,
    asking: impl Future<Output = Result<FriendList, String>> + 'static,
) {
    if waiting.get() {
        return;
    }
    waiting.set(true);
    runtime_core::spawn_then_in(&crate::app::shell_alive(), asking, move |answer| {
        match answer {
            Ok(list) => rows.set(snapshot(list)),
            Err(why) => crate::toast::failed(why),
        }
        if waiting.is_alive() {
            waiting.set(false);
        }
    });
}

/// The "Friends" row over the conversations, with the number of `requests`
/// that wait for an answer.
#[component]
pub fn FriendsEntry(open: bool, requests: i64, #[prop(static)] on_press: Press) -> Element {
    let hovered = signal(false);
    let (fill, tone) = {
        let (filled, bright) = (open.clone(), open.clone());
        (
            rx!(match (filled.get(), hovered.get()) {
                (true, _) => HomeRowFill::Open,
                (false, true) => HomeRowFill::Lit,
                (false, false) => HomeRowFill::Rest,
            }),
            rx!(if bright.get() || hovered.get() { HomeRowNameTone::Bright } else { HomeRowNameTone::Rest }),
        )
    };
    let tint = move || theme::live(if open.get() || hovered.get() { theme::TEXT_STRONG } else { theme::TEXT_MUTED });
    let content = vec![
        icon(USERS).color(tint).size(20.0).into_element(),
        ui! {
            view(style = HomeRowTexts()) {
                text(style = HomeRowName().tone(tone)) { "Friends" }
            }
        },
        ui! { CountBadge(count = requests, test_id = "friends-entry-count") },
    ];
    pressable(content, move || on_press.run())
        .on_hover(move |over| hovered.set(over))
        .with_style(HomeRow().fill(fill).tall(rx!(if crate::app::mobile::is_phone() { HomeRowTall::Yes } else { HomeRowTall::No })))
        .test_id("friends-entry")
        .into_element()
}

/// What the page needs of the shell.
#[derive(Clone)]
pub struct Friends {
    pub rows: Signal<Vec<FriendRow>>,
    /// `rows` are known, even if there are none.
    pub loaded: Signal<bool>,
    pub tab: Signal<FriendsTab>,
    /// Somebody's presence as the gateway words it, live.
    pub presence: Rc<dyn Fn(i64) -> String>,
    /// Open the conversation with somebody.
    pub on_message: Rc<dyn Fn(i64)>,
    /// Open somebody's card at a place in the window, or with `true` their menu.
    pub on_person: Rc<dyn Fn(i64, f32, f32, bool)>,
}

#[component]
pub fn FriendsPage(#[prop(required)] page: Friends) -> Element {
    let (tab, rows) = (page.tab, page.rows);
    ui! {
        view(style = FriendsPane()) {
            view(style = FriendsBar()) {
                { crate::app::mobile::back_button("friends-mobile-back", || crate::app::mobile::show(crate::app::mobile::Pane::List)) }
                icon(USERS).color(|| theme::live(theme::TEXT_MUTED)).size(20.0)
                text(style = FriendsTitle()) { "Friends" }
                view(style = FriendsDivider()) {}
                TabButton(test_id = "friends-tab-online", label = "Online", shows = FriendsTab::Online, open = tab)
                TabButton(test_id = "friends-tab-all", label = "All", shows = FriendsTab::All, open = tab)
                TabButton(
                    test_id = "friends-tab-pending",
                    label = "Pending",
                    shows = FriendsTab::Pending,
                    open = tab,
                    count = rx!(requests_in(&rows.get())),
                )
                TabButton(test_id = "friends-tab-add", label = "Add Friend", shows = FriendsTab::Add, open = tab)
            }
            if tab.get() == FriendsTab::Add {
                AddFriend(rows = rows)
            } else {
                FriendsList(page = page.clone())
            }
        }
    }
}

/// One tab in the bar: filled while it is open. The one that adds a friend is
/// green, and once open it only keeps its green letters.
#[component]
fn TabButton(
    #[prop(static)] test_id: &'static str,
    #[prop(static)] label: &'static str,
    #[prop(static)] shows: FriendsTab,
    #[prop(required)] open: Signal<FriendsTab>,
    count: i64,
) -> Element {
    let hovered = signal(false);
    let adds = shows == FriendsTab::Add;
    let fill = rx!(match (adds, open.get() == shows, hovered.get()) {
        (true, true, _) => FriendsTabBoxFill::Rest,
        (true, false, false) => FriendsTabBoxFill::Add,
        (true, false, true) => FriendsTabBoxFill::AddLit,
        (false, true, _) => FriendsTabBoxFill::Open,
        (false, false, true) => FriendsTabBoxFill::Lit,
        (false, false, false) => FriendsTabBoxFill::Rest,
    });
    let tone = rx!(match (adds, open.get() == shows, hovered.get()) {
        (true, true, _) => FriendsTabTextTone::Green,
        (true, false, _) => FriendsTabTextTone::OnFill,
        (false, false, false) => FriendsTabTextTone::Rest,
        _ => FriendsTabTextTone::Bright,
    });
    let content = vec![
        ui! { text(style = FriendsTabText().tone(tone)) { label } },
        ui! { CountBadge(count = count, test_id = "friends-tab-count") },
    ];
    pressable(content, move || open.set(shows))
        .on_hover(move |over| hovered.set(over))
        .with_style(FriendsTabBox().fill(fill))
        .test_id(test_id)
        .a11y_role(Role::Tab)
        .a11y_state(move || if open.get() == shows { AccessibilityTraits::SELECTED } else { AccessibilityTraits::empty() })
        .into_element()
}

/// The people of the open tab, with a field that finds one of them.
#[component]
fn FriendsList(#[prop(required)] page: Friends) -> Element {
    let query = signal(String::new());
    let (tab, loaded) = (page.tab, page.loaded);
    let people = {
        let page = page.clone();
        memo(move || {
            crate::mentions::people_revision();
            listed(
                &page.rows.get(),
                tab.get(),
                &query.get(),
                |id| (page.presence)(id) != "offline",
                crate::auth::shown_name,
            )
        })
    };
    let hint = memo(move || {
        let typed = query.get().trim().to_string();
        if typed.is_empty() { tab.get().empty_hint().to_string() } else { format!("Nobody here is called \u{201c}{typed}\u{201d}.") }
    });
    ui! {
        view(style = FriendsBody()) {
            view(style = FriendsSearch()) {
                SearchField(
                    test_id = "friends-search",
                    query = query,
                    placeholder = "Search",
                    label = "Search your friends",
                )
            }
            if !loaded.get() {
                Skeleton(kind = SkeletonKind::Friends)
            } else {{
                let page = page.clone();
                ui! {
                    if people.get().is_empty() {
                        Hint(text = hint, glyph = Some(USERS))
                    } else {{
                        let page = page.clone();
                        ui! { FriendLines(people = people, page = page) }
                    }}
                }
            }}
        }
    }
}

/// `people` under the name of their tab and how many they are.
#[component]
fn FriendLines(#[prop(required)] people: Memo<Vec<FriendRow>>, #[prop(required)] page: Friends) -> Element {
    let tab = page.tab;
    ui! {
        view(style = FriendsListBox()) {
            text(style = FriendsHeading()) { move || format!("{} — {}", tab.get().heading(), people.get().len()) }
            scroll_view(style = FriendsScroll()) {
                for row in people, key = format!("{}-{}", row.0, row.1) {
                    FriendLine(row = row, page = page.clone())
                }
            }
        }
    }
}

/// Somebody in the list. A press opens the conversation with a friend, and the
/// card of somebody who is none yet. A right press opens their menu.
#[component]
fn FriendLine(#[prop(required)] row: FriendRow, #[prop(required)] page: Friends) -> Element {
    let (tag, id, handle) = row;
    let hovered = signal(false);
    let waiting = signal(false);
    let rows = page.rows;
    let face = avatar_chip(&handle, theme::ACCENT, 32.0);
    let shown = {
        let handle = handle.clone();
        memo(move || {
            crate::mentions::people_revision();
            crate::auth::shown_name(&handle)
        })
    };
    // The username of somebody shown under another name, for the pointer.
    let username = memo(move || if hovered.get() && shown.get() != handle { handle.clone() } else { String::new() });
    let status = {
        let presence = page.presence.clone();
        move || status_line(tag, &presence(id)).to_string()
    };
    let dot = (tag == FRIEND).then(|| {
        let presence = page.presence.clone();
        ui! {
            PresenceDot(
                role = rx!(presence_status_role(&presence(id))),
                ring = rx!(if hovered.get() { theme::BG_HOVER } else { theme::BG_PRIMARY }),
            )
        }
    });
    let actions = match tag {
        INCOMING => vec![
            ui! {
                IconButton(
                    test_id = "friends-act",
                    label = "Accept",
                    glyph = CHECK,
                    size = IconButtonSize::Touch,
                    round = true,
                    lit = theme::SUCCESS,
                    on_press = move || ask(waiting, rows, crate::backend::accept_friend_request(id)),
                )
            },
            ui! {
                IconButton(
                    test_id = "friends-act",
                    label = "Decline",
                    glyph = X,
                    size = IconButtonSize::Touch,
                    round = true,
                    lit = theme::DANGER,
                    on_press = move || ask(waiting, rows, crate::backend::decline_or_cancel(id)),
                )
            },
        ],
        OUTGOING => vec![ui! {
            IconButton(
                test_id = "friends-act",
                label = "Cancel",
                glyph = X,
                size = IconButtonSize::Touch,
                round = true,
                lit = theme::DANGER,
                on_press = move || ask(waiting, rows, crate::backend::decline_or_cancel(id)),
            )
        }],
        _ => {
            let (message, person) = (page.on_message.clone(), page.on_person.clone());
            let menu: Rc<dyn Fn(f32, f32)> = Rc::new(move |x, y| person(id, x, y, true));
            vec![
                ui! {
                    IconButton(
                        test_id = "friends-act",
                        label = "Message",
                        glyph = MESSAGE_SQUARE,
                        size = IconButtonSize::Touch,
                        round = true,
                        on_press = move || message(id),
                    )
                },
                ui! { MoreButton(test_id = "friends-more", open = menu) },
            ]
        }
    };
    let (message, person, menu) = (page.on_message, page.on_person.clone(), page.on_person);
    let press = move |x, y| {
        if tag == FRIEND {
            message(id);
        } else {
            person(id, x, y, false);
        }
    };
    let ready = rx!(if waiting.get() { RowActionsReady::Off } else { RowActionsReady::On });
    ui! {
        view {
            view(style = FriendRule()) {}
            view(style = FriendLineBox(), test_id = "friends-row") {
                view(style = RowFace()) {
                    { face }
                    { dot.into_iter().collect::<Vec<Element>>() }
                }
                view(style = FriendTexts()) {
                    view(style = FriendNameLine()) {
                        text(style = FriendName()) { move || shown.get() }
                        if !username.get().is_empty() {
                            text(style = FriendHandle()) { move || username.get() }
                        }
                    }
                    text(style = FriendStatus()) { status }
                }
                view(style = RowActions().ready(ready)) { actions }
            }
                .on_hover(move |over| hovered.set(over))
                .on_touch(on_press_or_menu(press, move |x, y| menu(id, x, y, true)))
        }
    }
}

/// What came of the last request.
#[derive(Clone, Debug, Default, PartialEq)]
enum Sent {
    #[default]
    NotYet,
    To(String),
    Refused(String),
}

impl Sent {
    fn line(&self) -> String {
        match self {
            Sent::NotYet => String::new(),
            Sent::To(username) => format!("Friend request sent to {username}."),
            Sent::Refused(why) => why.clone(),
        }
    }
}

/// The username somebody typed or pasted, with or without the @ in front.
fn typed_username(typed: &str) -> &str {
    let typed = typed.trim();
    typed.strip_prefix('@').unwrap_or(typed)
}

/// Ask somebody to be a friend, by their username.
#[component]
fn AddFriend(#[prop(required)] rows: Signal<Vec<FriendRow>>) -> Element {
    let name = signal(String::new());
    let waiting = signal(false);
    let sent = signal(Sent::NotYet);
    let send = move || {
        let to = typed_username(&name.get()).to_string();
        if to.is_empty() || waiting.get() {
            return;
        }
        waiting.set(true);
        let asking = crate::backend::send_friend_request(to.clone());
        runtime_core::spawn_then_in(&crate::app::shell_alive(), asking, move |answer| {
            let outcome = match answer {
                Ok(list) => {
                    rows.set(snapshot(list));
                    Sent::To(to)
                }
                Err(why) => Sent::Refused(why),
            };
            if !sent.is_alive() {
                return;
            }
            if matches!(outcome, Sent::To(_)) {
                name.set(String::new());
            }
            sent.set(outcome);
            waiting.set(false);
        });
    };
    let mood = rx!(match sent.get() {
        Sent::NotYet => AddFriendBoxMood::Plain,
        Sent::To(_) => AddFriendBoxMood::Good,
        Sent::Refused(_) => AddFriendBoxMood::Bad,
    });
    let tone = memo(move || if matches!(sent.get(), Sent::To(_)) { AddFriendLineTone::Good } else { AddFriendLineTone::Bad });
    ui! {
        view(style = AddFriendForm()) {
            text(style = AddFriendTitle()) { "Add Friend" }
            text(style = AddFriendLine()) { "You can add friends with their username." }
            view(style = AddFriendBox().mood(mood)) {
                text_input(
                    value = name,
                    on_change = move |typed: String| {
                        name.set(typed);
                        sent.set(Sent::NotYet);
                    },
                    placeholder = "Enter a username",
                    autofocus = true,
                    test_id = "friends-add-username",
                    style = StyleRules {
                        width: Some(px(0.0)),
                        flex_grow: Some(crate::avatar_chip::grow(1.0)),
                        background: Some(col("transparent")),
                        font_size: Some(px(15.0)),
                        color: Some(col(theme::TEXT_STRONG)),
                        ..borderless_input()
                    },
                )
                    .a11y_label("Username")
                    .on_key_down(on_enter(send))
                TextButton(
                    test_id = "friends-add-send",
                    label = rx!(if waiting.get() { "Sending…" } else { "Send Friend Request" }.to_string()),
                    kind = ButtonKind::Primary,
                    size = ButtonSize::Small,
                    disabled = rx!(waiting.get() || typed_username(&name.get()).is_empty()),
                    on_press = send,
                )
            }
            if sent.get() != Sent::NotYet {
                text(style = AddFriendLine().tone(tone)) { move || sent.get().line() }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Vec<FriendRow> {
        vec![
            (OUTGOING, 1, "abe".to_string()),
            (FRIEND, 2, "zed".to_string()),
            (FRIEND, 3, "bo".to_string()),
            (INCOMING, 4, "yan".to_string()),
        ]
    }

    fn ids(tab: FriendsTab, query: &str) -> Vec<i64> {
        // "zed" is shown as "Amy", and is the only one online.
        let shown = |handle: &str| if handle == "zed" { "Amy".to_string() } else { handle.to_string() };
        listed(&rows(), tab, query, |id| id == 2, shown).into_iter().map(|row| row.1).collect()
    }

    #[test]
    fn each_tab_lists_its_own_people() {
        assert_eq!(ids(FriendsTab::Online, ""), [2]);
        assert_eq!(ids(FriendsTab::All, ""), [2, 3], "by the name they are shown under");
        assert_eq!(ids(FriendsTab::Pending, ""), [4, 1], "a request to the user comes first");
        assert!(ids(FriendsTab::Add, "").is_empty());
    }

    #[test]
    fn a_search_finds_the_shown_name_and_the_username() {
        assert_eq!(ids(FriendsTab::All, " AM"), [2]);
        assert_eq!(ids(FriendsTab::All, "ze"), [2]);
        assert!(ids(FriendsTab::All, "yan").is_empty(), "not a friend yet");
    }

    #[test]
    fn only_requests_to_the_user_are_counted() {
        assert_eq!(requests_in(&rows()), 1);
        assert_eq!(requests_in(&[]), 0);
    }

    #[test]
    fn a_pasted_handle_loses_its_at_sign() {
        assert_eq!(typed_username(" @zed "), "zed");
        assert_eq!(typed_username("zed"), "zed");
        assert_eq!(typed_username(" @ "), "");
    }

    #[test]
    fn a_name_shows_its_presence_or_the_open_request() {
        assert_eq!(status_line(FRIEND, "dnd"), "Do Not Disturb");
        assert_eq!(status_line(FRIEND, "offline"), "Offline");
        assert_eq!(status_line(INCOMING, "online"), "Incoming friend request");
    }
}
