//! The direct messages: the list of conversations, and beside it the open one
//! or the friends page.

use runtime_core::component;

use super::*;
use crate::dms::Dm;
use crate::friends_view::{Friends, FriendsPage};
use crate::live_dm_view::LiveDmMsg;
use crate::text_button::{ButtonKind, ButtonSize, TextButton};

/// The direct messages, in the page only while they are open: hidden behind a
/// server, their buttons and fields would still be in the Tab order. What has
/// to outlast a visit (the conversations, their messages, what is typed) is the
/// shell's.
pub(super) fn build(s: &ShellState) -> Element {
    let shell = s.clone();
    let open = s.live_dm_mode;
    ui! {
        if open.get() {
            Directs(shell = shell.clone())
        }
    }
}

/// Read the list of conversations again.
pub(super) fn read_again(s: &ShellState) {
    let s = s.clone();
    runtime_core::spawn_then_in(&shell_alive(), crate::backend::list_dms(), move |list| {
        if let Ok(list) = list {
            told(&s, list);
        }
    });
}

/// Take over `list`, the conversations the user has now. One that is gone was
/// closed, here or on another of their devices, or it is a group they are out
/// of. The friends page takes the place of the open one.
pub(super) fn told(s: &ShellState, list: Vec<Dm>) {
    if s.live_dm_active.get().is_some_and(|open| !list.iter().any(|dm| dm.channel_id == open)) {
        s.live_dm_active.set(None);
        // A phone goes back to the list that the conversation was opened from.
        if s.live_dm_mode.get() && !s.friends_open.get() {
            mobile::show(mobile::Pane::List);
        }
        s.friends_open.set(true);
    }
    s.live_dm_messages.keep(&list);
    s.live_dms.set(list);
}

/// `message` came in for the conversation `dm_id`, which moves to the top of the
/// list. One that is not in the list was just started by somebody else, or had
/// been closed, so the list is read again.
pub(super) fn take_in(s: &ShellState, dm_id: i64, message: LiveDmMsg) {
    match s.live_dms.with(|dms| dms.iter().position(|dm| dm.channel_id == dm_id)) {
        None => return read_again(s),
        Some(0) => {}
        Some(at) => s.live_dms.update(|dms| {
            let mut dms = dms.clone();
            dms[..=at].rotate_right(1);
            dms
        }),
    }
    s.live_dm_messages.add(dm_id, message);
}

/// On a desktop it starts after the server rail, which stays on screen: a server
/// tile switches back, as in Discord. A phone gives it the window, with the list
/// under a bar that has a way back to the servers.
#[component]
fn Directs(#[prop(required)] shell: ShellState) -> Element {
    let ShellState {
        blocked_users, friends_entry, friends_open, friends_snap, friends_tab, gateway, group_members_pref, live_dm_active, live_dm_messages,
        live_dm_mode, live_dms, live_members, live_presence, live_presence_rev, loaded, on_dm_message, ..
    } = shell.clone();
    let popup = user_popups::UserPopupCtx::of(&shell);
    let friends = Friends {
        rows: friends_snap,
        loaded,
        tab: friends_tab,
        presence: Rc::new(move |user_id| {
            live_presence_rev.get();
            live_presence.borrow().get(&user_id).cloned().unwrap_or_else(|| "offline".to_string())
        }),
        on_message: on_dm_message,
        on_person: Rc::new(move |user_id, x, y, menu| popup.open(user_id, x, y, menu)),
    };
    // Factories, because an `Element` can be placed once and these come and go.
    let friends_panel = Rc::new(move || {
        let page = friends.clone();
        ui! { FriendsPage(page = page) }
    });
    let panel_shell = shell.clone();
    let profile = Rc::new(move || user_panel(&panel_shell));
    let names = shell.clone();
    let screen = crate::live_dm_view::live_dm_screen(
        live_dms,
        live_dm_active,
        live_dm_messages,
        shell.direct_picker,
        shell.friend_picker,
        group_members_pref,
        member_list::People::of_directs(&shell),
        friends_snap,
        live_members,
        gateway,
        friends_entry,
        friends_open,
        friends_panel,
        shell.presence_role(),
        unread::in_direct(&shell),
        blocked_users,
        profile,
        loaded,
        Rc::new(move |id, name| names.ask_rename(Renamed::Group { id }, name)),
    );
    ui! {
        view(style = move || StyleRules {
            position: Some(Position::Absolute),
            left: Some(px(if mobile::is_phone() { 0.0 } else { layout::RAIL })),
            top: Some(px(0.0)),
            right: Some(px(0.0)),
            bottom: Some(px(0.0)),
            background: Some(col(BG_MAIN)),
            flex_direction: Some(FlexDirection::Column),
            overflow: Some(Overflow::Hidden),
            ..Default::default()
        }) {
            if mobile::is_phone() && !mobile::hidden(mobile::Pane::List) {
                view(style = StyleRules {
                    flex_direction: Some(FlexDirection::Row),
                    align_items: Some(AlignItems::Center),
                    justify_content: Some(JustifyContent::SpaceBetween),
                    padding_top: Some(px(TITLE_PAD)),
                    padding_bottom: Some(px(TITLE_PAD)),
                    padding_left: Some(px(TITLE_PAD)),
                    padding_right: Some(px(TITLE_PAD)),
                    border_bottom_width: Some(border_width(1.0)),
                    border_bottom_color: Some(col(BORDER)),
                    ..Default::default()
                }) {
                    text(style = StyleRules {
                        font_size: Some(px(TITLE_PX)),
                        font_weight: Some(FontWeight::Bold),
                        color: Some(col(TEXT)),
                        ..Default::default()
                    }) { "Direct Messages" }
                    TextButton(
                        test_id = "dm-done-pill",
                        label = "Done",
                        kind = ButtonKind::Secondary,
                        size = ButtonSize::Small,
                        on_press = move || live_dm_mode.set(false),
                    )
                }
            }
            view(style = StyleRules { flex_grow: Some(grow(1.0)), overflow: Some(Overflow::Hidden), ..Default::default() }) {
                screen
            }
        }
    }
}

const TITLE_PAD: f32 = 16.0;
const TITLE_PX: f32 = 18.0;
