//! One popup at a time, closed by Escape or a click outside.
//!
//! Every popup and dialog keeps its own open/closed signal; this module knows
//! all of them and adds the shared behaviour:
//!
//! - **One at a time.** When a popup opens while another is open, the older
//!   one closes.
//! - **Click outside.** While a dropdown-style popup (the pickers over a
//!   message box, a message's "⋯" menu, the channel menu, the server
//!   dropdown, somebody's volume in a call, the header search panel, the
//!   pinned messages) is open, a transparent full-window layer sits under it and any
//!   press on that layer closes it. Those popups carry `POPUP_Z` so they paint above the layer.
//!   Overlays with their own backdrop (the reaction picker, the profile card)
//!   close themselves on an outside press.
//! - **Escape** closes the open popup, or else the open dialog or settings
//!   screen, or else the members where they cover the chat, or else the field
//!   that changes a message. A field that has a use for it says so
//!   ([`escape_used`]), and then it closes none of these.
//!
//! A message's "⋯" menu is per row, so which row's menu is open lives in one
//! shared signal ([`msg_menu`]) and each row gets a [`MenuHandle`] onto it.

use super::*;
use crate::controls::CloseLayer;

/// z-index for dropdown-style popups, above the click-outside layer.
pub(super) const POPUP_Z: i32 = 60;

thread_local! {
    static MSG_MENU: Cell<Option<Signal<Option<MessageKey>>>> = const { Cell::new(None) };
    /// Where the press was that opened the message menu; `None` when the
    /// message bar's button did.
    static MSG_MENU_AT: Cell<Option<(f32, f32)>> = const { Cell::new(None) };
    /// A field had a use for the key that is being pressed.
    static USED: Cell<bool> = const { Cell::new(false) };
}

/// For the `on_key_down` of a field, which hears a key first: the Escape closed
/// something of its own.
pub(super) fn escape_used() {
    USED.with(|used| used.set(true));
}

/// The shared "which message's ⋯ menu is open" signal (set up by [`build`]).
pub(super) fn msg_menu() -> Signal<Option<MessageKey>> {
    MSG_MENU.with(|m| m.get()).expect("popups::build runs before any message row")
}

/// One message row's "⋯" menu, opened and closed through [`msg_menu`].
#[derive(Clone, Copy)]
pub(super) struct MenuHandle {
    pub(super) key: MessageKey,
}

impl MenuHandle {
    pub(super) fn get(&self) -> bool {
        msg_menu().get() == Some(self.key)
    }

    /// Open it at `at`, a point in the window, or beside the message bar.
    pub(super) fn open(&self, at: Option<(f32, f32)>) {
        MSG_MENU_AT.with(|m| m.set(at));
        msg_menu().set(Some(self.key));
    }

    pub(super) fn close(&self) {
        let menu = msg_menu();
        if menu.get() == Some(self.key) {
            menu.set(None);
        }
    }

    /// The point it was opened at, if it was a point.
    pub(super) fn opened_at(&self) -> Option<(f32, f32)> {
        MSG_MENU_AT.with(|m| m.get())
    }
}

/// A popup or dialog: whether it is open, and how to close it.
#[derive(Clone)]
pub(super) struct Entry {
    pub(super) open: Rc<dyn Fn() -> bool>,
    pub(super) close: Rc<dyn Fn()>,
    /// It is a settings screen, which a phone shows as a list of sections or
    /// as one of them.
    pub(super) has_sections: bool,
}

fn entry(open: impl Fn() -> bool + 'static, close: impl Fn() + 'static) -> Entry {
    Entry { open: Rc::new(open), close: Rc::new(close), has_sections: false }
}

fn flag(s: Signal<bool>) -> Entry {
    entry(move || s.get(), move || s.set(false))
}

fn opt<T: Clone + PartialEq + 'static>(s: Signal<Option<T>>) -> Entry {
    entry(move || s.get().is_some(), move || s.set(None))
}

fn settings(s: Signal<bool>) -> Entry {
    Entry { has_sections: true, ..flag(s) }
}

/// The dropdown-style popups the click-outside layer closes (one press on the
/// layer closes all open ones).
fn dropdowns(s: &ShellState) -> Rc<Vec<Entry>> {
    let ShellState { message_picker, direct_picker, msg_menu, live_chan_menu, pins_open, server_menu_open, status_menu, search_results, voice_row_menu, voice_tile_menu, .. } = s.clone();
    Rc::new(vec![
        opt(message_picker),
        opt(direct_picker),
        opt(msg_menu),
        opt(live_chan_menu),
        flag(pins_open),
        flag(server_menu_open),
        flag(status_menu),
        opt(voice_row_menu),
        opt(voice_tile_menu),
        // The header search panel: open while it holds results.
        opt(search_results),
    ])
}

/// Every popup — the dropdown-style ones plus the picker and the user popup.
/// The one-at-a-time set: when one opens, the others close.
fn popups(s: &ShellState) -> Rc<Vec<Entry>> {
    let ShellState { picker, user_popup, .. } = s.clone();
    let dropdowns = dropdowns(s);
    Rc::new(dropdowns.iter().cloned().chain([opt(picker), opt(user_popup)]).collect())
}

/// Dialogs and full-screen panes Escape closes when no popup is open.
fn dialogs(s: &ShellState) -> Rc<Vec<Entry>> {
    let ShellState { create_open, friend_picker, join_open, notif_mode, profile_mode, share_dialog_open, share_viewer_open, .. } = s.clone();
    let others = [
        flag(create_open),
        flag(join_open),
        opt(friend_picker),
        flag(share_dialog_open),
        flag(share_viewer_open),
        flag(profile_mode),
        settings(notif_mode),
    ];
    Rc::new(about_place(s).into_iter().chain(others).collect())
}

/// The dialogs about the place in front, a server or a conversation.
fn about_place(s: &ShellState) -> Vec<Entry> {
    let ShellState { invite_to, new_channel, renaming, ss_open, .. } = s.clone();
    vec![
        // These two are asked over any of the others.
        opt(crate::confirm::open_signal()),
        opt(crate::moderation::open_signal()),
        entry(|| crate::avatar_crop::open_signal().get().is_some(), crate::avatar_crop::close),
        opt(new_channel),
        opt(renaming),
        settings(ss_open),
        opt(invite_to),
        opt(crate::channel_permissions::open_signal()),
        opt(crate::notif_menu::open_signal()),
    ]
}

/// Close those of `entries` that are open.
fn close(entries: &[Entry]) {
    for entry in entries.iter().filter(|entry| (entry.open)()) {
        (entry.close)();
    }
}

/// Close the open popup, if there is one. `false` while a dialog or a
/// full-screen pane is open.
pub(super) fn make_way(s: &ShellState) -> bool {
    close(&popups(s));
    !dialogs(s).iter().any(|dialog| (dialog.open)())
}

/// Close every popup, dialog and full-screen pane.
pub(super) fn close_all(s: &ShellState) {
    close(&popups(s));
    close(&dialogs(s));
}

/// The place in front is gone: close the popup over it and the dialogs about it.
pub(super) fn leave_place(s: &ShellState) {
    close(&popups(s));
    close(&about_place(s));
}

/// The list of members, while it covers the chat it belongs to.
fn members(s: &ShellState) -> Entry {
    let ShellState { group_members_pref, live_dm_mode, live_dms, members_pref, on_screen, .. } = s.clone();
    // Of the direct conversations only a group has one.
    let is_group = move |open: i64| live_dms.with(|all| all.iter().any(|dm| dm.channel_id == open && dm.is_group));
    let pref = move || {
        if live_dm_mode.get() {
            on_screen.get().is_some_and(is_group).then_some(group_members_pref)
        } else {
            Some(members_pref)
        }
    };
    entry(
        move || mobile::members_overlay() && pref().is_some_and(members_visible),
        move || {
            if let Some(pref) = pref() {
                pref.set(None);
            }
        },
    )
}

/// The field that changes a message, while that message's channel is on the
/// screen.
fn message_editor(s: &ShellState) -> Entry {
    let ShellState { live_editing, live_messages, on_screen, .. } = s.clone();
    let is_shown = move || {
        let (Some(message), Some(channel)) = (live_editing.get(), on_screen.get()) else { return false };
        live_messages.borrow().get(&channel).is_some_and(|held| held.iter().any(|m| m.0 == message))
    };
    entry(is_shown, move || live_editing.set(None))
}

/// The ONE list Escape and Android's Back share: every popup, then every
/// dialog, more-specific popup first, then the members where they cover the
/// chat, then the field that changes a message.
/// Each closes the first entry whose `open` is true. Built from the shell state
/// so both callers close the same set in the same order.
pub(super) fn entries(s: &ShellState) -> Rc<Vec<Entry>> {
    let popups = popups(s);
    let dialogs = dialogs(s);
    Rc::new(popups.iter().chain(dialogs.iter()).cloned().chain([members(s), message_editor(s)]).collect())
}

/// A row's menu goes with the row: somebody may delete the channel, or the
/// message, while it is open.
fn follow_rows(s: &ShellState) {
    let ShellState { live_chan_menu, live_channels, live_messages, live_revision, msg_menu, picker, .. } = s.clone();
    runtime_core::effect!({
        let gone = |id: i64| live_channels.with(|all| all.iter().all(|channel| channel.id != id));
        if live_chan_menu.get().is_some_and(gone) {
            live_chan_menu.set(None);
        }
    });
    runtime_core::effect!({
        // It moves with every change of the messages.
        live_revision.get();
        let gone = |MessageKey::Live { id }: MessageKey| live_messages.borrow().values().flatten().all(|held| held.0 != id);
        for open in [msg_menu, picker] {
            if open.get().is_some_and(gone) {
                open.set(None);
            }
        }
    });
}

pub(super) struct PopupsParts {
    /// The click-outside layer; placed in the root after the main content.
    pub(super) catcher_el: Element,
    /// Closes the older popup when another opens (renders nothing).
    pub(super) exclusive_el: Element,
}

pub(super) fn build(s: &ShellState) -> PopupsParts {
    let ShellState { msg_menu, .. } = s.clone();
    MSG_MENU.with(|m| m.set(Some(msg_menu)));
    follow_rows(s);

    // Dropdown-style popups: closed by the click-outside layer.
    let dropdowns = dropdowns(s);
    // Every popup (one open at a time; Escape closes it first).
    let popups = popups(s);

    // Escape closes the first open entry of the one list it shares with
    // Android's Back (`entries`): the open popup, else the open dialog.
    {
        let entries = entries(s);
        runtime_core::on_key(move |e| {
            let used = USED.with(Cell::take);
            if used || e.phase != runtime_core::KeyPhase::Down || e.key != "Escape" {
                return KeyOutcome::Default;
            }
            if let Some(entry) = entries.iter().find(|e| (e.open)()) {
                (entry.close)();
                return KeyOutcome::PreventDefault;
            }
            KeyOutcome::Default
        });
    }

    // One at a time: a popup that just opened closes the others. The close
    // is deferred out of the render pass.
    let exclusive_el = {
        let popups = popups.clone();
        let prev: Rc<RefCell<Vec<bool>>> = Rc::new(RefCell::new(Vec::new()));
        let states = {
            let popups = popups.clone();
            move || popups.iter().map(|e| (e.open)()).collect::<Vec<bool>>()
        };
        switch(states, move |now: &Vec<bool>| {
            let before = prev.replace(now.clone());
            let opened: Vec<usize> = (0..now.len()).filter(|&i| now[i] && !before.get(i).copied().unwrap_or(false)).collect();
            if let Some(&newest) = opened.last() {
                let popups = popups.clone();
                after_ms_detached(0, move || {
                    for (i, e) in popups.iter().enumerate() {
                        if i != newest && (e.open)() {
                            (e.close)();
                        }
                    }
                });
            }
            ui! { view(style = StyleRules { width: Some(px(0.0)), height: Some(px(0.0)), ..Default::default() }) {} }
        })
    };

    let catcher_el = {
        let any_open = {
            let dropdowns = dropdowns.clone();
            move || dropdowns.iter().any(|e| (e.open)())
        };
        switch(any_open, move |open: &bool| {
            if !*open {
                return ui! { view(style = StyleRules { width: Some(px(0.0)), height: Some(px(0.0)), ..Default::default() }) {} };
            }
            let dropdowns = dropdowns.clone();
            ui! {
                view(style = StyleRules {
                    position: Some(Position::Absolute),
                    left: Some(px(0.0)),
                    top: Some(px(0.0)),
                    width: Some(pct(100.0)),
                    height: Some(pct(100.0)),
                    z_index: Some(POPUP_Z - 1),
                    ..Default::default()
                }) {
                    CloseLayer(on_press = move || close(&dropdowns))
                }
            }
        })
    };

    PopupsParts { catcher_el, exclusive_el }
}
