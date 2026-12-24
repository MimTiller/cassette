//! The dialogs of servers and their channels: join, create, a new channel or
//! category, rename, invite, and the server's settings; and the two layers of a
//! screen share. Split out of `rail.rs`; reads the shared dialog state through
//! `ShellState`.
//!
//! Each dialog is in the page only while it is open (see `crate::dialog`), and is returned as itself, not inside an extra
//! `view`: a dialog is a full-screen absolute layer sized 100% of its parent, and on Android a percentage resolves against
//! the direct parent (a browser uses the positioned ancestor), so inside a zero-size wrapper it came out 0x0 there and
//! never showed.

use super::share_dialog::ShareDialog;
use super::shell_state::open_channel;
use super::*;
use crate::icon_button::Press;

pub(super) struct ModalsParts {
    pub(super) join_el: Element,
    pub(super) create_el: Element,
    pub(super) cc_el: Element,
    pub(super) rc_el: Element,
    pub(super) invite_el: Element,
    pub(super) ss_el: Element,
    pub(super) viewer_el: Element,
    pub(super) dialog_el: Element,
}

pub(super) fn build(s: &ShellState) -> ModalsParts {
    let ShellState { active_live_server, create_open, invite_to, join_open, live_members, live_servers, new_channel, renaming, ss_open, share_viewer_open, share_watch, joined_voice, live_voice_rev, live_voice_roster, ..} = s.clone();
    // A server that was joined or made opens at its first channel.
    let enter = |dialog: Signal<bool>| -> Rc<dyn Fn(i64)> {
        let shell = s.clone();
        Rc::new(move |server| {
            dialog.set(false);
            enter_live_server(shell.clone(), server, shell.live_unread.clone(), None);
        })
    };
    let (enter_joined, enter_made) = (enter(join_open), enter(create_open));
    let join_el = ui! {
        if join_open.get() {
            JoinServerModal(on_close = move || join_open.set(false), on_joined = enter_joined.clone())
        }
    };

    // The create modal's secondary "Have an invite already? Join a Server"
    // link hands the Join flow to this caller.
    let create_on_join = Press::from({
        let shell = s.clone();
        move || shell.ask_invite()
    });
    let create_el = ui! {
        if create_open.get() {
            CreateServerModal(
                on_close = move || create_open.set(false),
                on_made = enter_made.clone(),
                on_join = create_on_join.clone(),
            )
        }
    };

    let take_channels: Rc<dyn Fn(i64, Vec<crate::servers::ChannelSummary>)> = Rc::new({
        let shell = s.clone();
        move |server, channels| start::told_channels(&shell, server, channels, None)
    });
    let take_renamed = take_channels.clone();
    let open_made: Rc<dyn Fn(i64, i64)> = Rc::new({
        let shell = s.clone();
        move |server, channel| open_channel(&shell, server, channel)
    });
    let cc_el = ui! {
        if let Some(what) = new_channel.get() {
            CreateChannelModal(
                what = what,
                on_close = move || new_channel.set(None),
                on_channels = take_channels.clone(),
                on_text_channel = open_made.clone(),
            )
        }
    };
    let rc_el = ui! {
        if let Some((what, name)) = renaming.get() {
            RenameChannelModal(
                what = what,
                name = name,
                on_close = move || renaming.set(None),
                on_channels = take_renamed.clone(),
            )
        }
    };
    let invite_el = ui! {
        if let Some(server) = invite_to.get() {
            InviteModal(server = server, on_close = move || invite_to.set(None))
        }
    };
    let viewer_el = ui! {
        ShareViewer(
            open = share_viewer_open,
            watch = share_watch,
            joined = joined_voice,
            rev = live_voice_rev,
            roster = live_voice_roster.clone(),
        )
    };
    // Resolution and frame rate, asked before a screen share starts.
    let share_dialog_open = s.share_dialog_open;
    let share = voice_call::press(s, voice_call::share_screen);
    let dialog_el = ui! {
        if share_dialog_open.get() {
            ShareDialog(open = share_dialog_open, on_share = share.clone())
        }
    };
    // Built when it opens and dropped when it closes (see `overlays::build`'s user settings): built once at a cold start
    // with a saved session, Android showed it blank.
    let ss_el = ui! {
        if ss_open.get() {
            ServerSettingsPanel(
                open = ss_open,
                server_id = active_live_server,
                servers = live_servers,
                members = live_members,
            )
        }
    };
    ModalsParts { join_el, create_el, cc_el, rc_el, invite_el, ss_el, viewer_el, dialog_el }
}
