//! The state `app_shell` shares with its section builders: every signal and
//! shared buffer a section reads, gathered once in `app_shell`.

use super::*;
use crate::confirm::Question;

#[derive(Clone)]
pub(super) struct ShellState {
    pub(super) active_live_channel: Signal<Option<i64>>,
    pub(super) active_live_server: Signal<Option<i64>>,
    pub(super) attach_busy: Signal<bool>,
    pub(super) attach_error: Signal<String>,
    pub(super) attach_next_key: Signal<i64>,
    pub(super) authed: Signal<bool>,
    pub(super) composer: Signal<String>,
    pub(super) deafened: Signal<bool>,
    pub(super) camera: Signal<bool>,
    pub(super) screen_share: Signal<bool>,
    pub(super) friends_entry: Rc<dyn Fn() -> Element>,
    pub(super) friends_open: Signal<bool>,
    pub(super) friends_snap: Signal<Vec<crate::friends_view::FriendRow>>,
    pub(super) friends_tab: Signal<crate::friends_view::FriendsTab>,
    pub(super) gateway: crate::backend::Gateway,
    /// The server that the dialog "Invite People" is open for.
    pub(super) invite_to: Signal<Option<crate::servers::ServerSummary>>,
    pub(super) joined_voice: Signal<Option<(u32, u32)>>,
    /// The voice channel this tab is on its way into, and what keeps sound from
    /// going through the call of the one it is in (see `voice_call`).
    pub(super) joining: Signal<Option<super::voice_call::Joining>>,
    pub(super) call_trouble: Signal<Option<String>>,
    pub(super) live_voice_roster: Rc<RefCell<HashMap<i64, Vec<discord_server::voice::VoiceUser>>>>,
    pub(super) live_voice_rev: Signal<u32>,
    pub(super) voice_error: Signal<Option<(i64, String)>>,
    /// Whose volume is open: on their row in the list of a voice channel, and
    /// on the tile with their video.
    pub(super) voice_row_menu: Signal<Option<i64>>,
    pub(super) voice_tile_menu: Signal<Option<i64>>,
    pub(super) share_dialog_open: Signal<bool>,
    pub(super) voice_stage: Signal<Option<i64>>,
    /// The voice channel whose stage covers the chat. `voice_stage` alone does
    /// not say so: it keeps its channel when the call ends.
    pub(super) stage_shown: Memo<Option<i64>>,
    pub(super) stage_picked: Signal<crate::voice_stage::Picked>,
    pub(super) stage_watching: Signal<Vec<i64>>,
    pub(super) live_attachments: Rc<RefCell<HashMap<i64, Vec<discord_server::server_settings::MessageAttachment>>>>,
    pub(super) live_chan_menu: Signal<Option<i64>>,
    pub(super) live_channels: Signal<Vec<crate::servers::ChannelSummary>>,
    pub(super) live_dm_active: Signal<Option<i64>>,
    pub(super) live_dm_messages: super::dm_history::DmHistory,
    pub(super) live_dm_mode: Signal<bool>,
    pub(super) live_dms: Signal<Vec<crate::dms::Dm>>,
    pub(super) live_edit_text: Signal<String>,
    pub(super) live_editing: Signal<Option<i64>>,
    pub(super) live_members: Signal<Vec<crate::moderation::MemberInfo>>,
    pub(super) live_messages: Rc<RefCell<HashMap<i64, Vec<LiveMsg>>>>,
    pub(super) live_presence: Rc<RefCell<HashMap<i64, String>>>,
    pub(super) live_presence_rev: Signal<u32>,
    pub(super) live_revision: Signal<u32>,
    pub(super) live_servers: Signal<Vec<crate::servers::ServerSummary>>,
    pub(super) live_unread: Rc<RefCell<HashMap<i64, (i64, i64)>>>,
    pub(super) live_unread_rev: Signal<u32>,
    /// The first state of the session is here: an empty list means that there is
    /// nothing, not that nothing has come yet.
    pub(super) loaded: Signal<bool>,
    /// The state that is here also has the open server, which it lacks for a
    /// moment after the user joined or made it.
    pub(super) arrived: Memo<bool>,
    pub(super) member_panel_width: Signal<f32>,
    pub(super) muted: Signal<bool>,
    /// What the dialog that adds a channel or a category is open for.
    pub(super) new_channel: Signal<Option<NewChannel>>,
    pub(super) notif_level: Signal<u32>,
    pub(super) notif_mode: Signal<bool>,
    pub(super) on_dm_message: Rc<dyn Fn(i64)>,
    /// The conversation in front of the user: the open channel or the open
    /// direct conversation, `None` while another screen covers it or the app is
    /// not on the screen, as in a tab behind another.
    pub(super) on_screen: Memo<Option<i64>>,
    pub(super) pending_attachment: Signal<Vec<StagedFile>>,
    pub(super) picker: Signal<Option<MessageKey>>,
    pub(super) pin_counts: super::pinned::PinCounts,
    /// The card of the open channel's pinned messages (see `pinned`).
    pub(super) pins_open: Signal<bool>,
    pub(super) profile_mode: Signal<bool>,
    pub(super) rail_unread: Rc<RefCell<HashMap<i64, (i64, i64)>>>,
    // Which live server a channel id belongs to (channel_id -> server_id):
    // lets the rail sum the per-channel unread map into per-server tallies
    // for the tile badges.
    pub(super) unread_channel_server: Rc<RefCell<HashMap<i64, i64>>>,
    /// The channel that was open in a server when the user left it, by server.
    pub(super) channels_left: Rc<RefCell<HashMap<i64, i64>>>,
    pub(super) reaction_rev: Signal<u32>,
    pub(super) reactions: Rc<RefCell<ReactionMap>>,
    /// What the dialog that renames is open for, and its present name.
    pub(super) renaming: Signal<Option<(Renamed, String)>>,
    pub(super) reply_ctx: Signal<Option<(String, String)>>,
    pub(super) reply_target: Signal<Option<i64>>,
    pub(super) sidebar_width: Signal<f32>,
    /// The settings of the server in front are open.
    pub(super) ss_open: Signal<bool>,
    pub(super) user_status: Signal<Status>,
    pub(super) status_menu: Signal<bool>,

    pub(super) create_open: Signal<bool>,
    pub(super) join_open: Signal<bool>,
    pub(super) live_collapsed: Signal<Vec<i64>>,
    pub(super) user_popup: Signal<Option<super::user_popups::UserPopup>>,
    pub(super) user_profile: Signal<Option<discord_server::profiles::UserProfile>>,
    pub(super) blocked_users: Signal<Vec<crate::blocks::BlockedUser>>,
    pub(super) revealed_blocked: Signal<Vec<i64>>,
    pub(super) server_menu_open: Signal<bool>,
    /// The picker that is open over the message box of a channel, and over that
    /// of a direct conversation.
    pub(super) message_picker: Signal<Option<super::message_box::BoxPicker>>,
    pub(super) direct_picker: Signal<Option<super::message_box::BoxPicker>>,
    /// What friends are being picked for, while the dialog for it is open.
    pub(super) friend_picker: Signal<Option<super::friend_picker::PickFor>>,
    pub(super) search_results: Signal<Option<search::Search>>,
    /// The server in front of the user, `None` while the direct messages are.
    pub(super) server_in_front: Memo<Option<i64>>,
    pub(super) msg_menu: Signal<Option<MessageKey>>,
    /// Whether the members of the server show, and the people of a group
    /// conversation (see `members_visible`).
    pub(super) members_pref: Signal<Option<bool>>,
    pub(super) group_members_pref: Signal<Option<bool>>,
}

/// Open server `sid` at its channel `land_on`, or where the user left it, or at its first text channel. Its channels,
/// roster and unread counts come from the state the server sent. One that was joined or made a moment ago is not in there
/// yet: `start::server_changed` opens its first channel once it is. `unread_buf` picks the unread map the caller displays
/// (`live_unread` for the panes, `rail_unread` for the rail).
pub(super) fn enter_live_server(
    s: ShellState,
    sid: i64,
    unread_buf: Rc<RefCell<HashMap<i64, (i64, i64)>>>,
    land_on: Option<i64>,
) {
    // Picking a server from the rail while the DM screen or the stage of a call
    // is open leaves it.
    s.live_dm_mode.set(false);
    s.voice_stage.set(None);
    if let (Some(server), Some(channel)) = (s.active_live_server.get(), s.active_live_channel.get()) {
        s.channels_left.borrow_mut().insert(server, channel);
    }
    let land_on = land_on.or_else(|| s.channels_left.borrow().get(&sid).copied());
    s.active_live_server.set(Some(sid));
    s.active_live_channel.set(None);
    s.live_members.set(Vec::new());
    runtime_core::spawn_then_in(
        &crate::app::shell_alive(),
        async move {
            let channels = crate::backend::list_channels(sid).await.unwrap_or_default();
            let members = crate::backend::list_members(sid).await.ok();
            let counts = crate::backend::unread_counts(sid).await.ok();
            (channels, members, counts)
        },
        move |(channels, members, counts)| {
            // Unread counts land BEFORE the first channel is auto-selected:
            // selecting the channel fires the channel-open effect, which reads
            // this buffer to offer the "N new messages" bar, so the buffer
            // must already hold the counts at that point.
            if let Some(counts) = counts {
                super::unread::told(&unread_buf, s.live_unread_rev, None, counts);
            }
            super::start::told_channels(&s, sid, channels, land_on);
            if let Some(members) = members {
                crate::mentions::members_loaded(sid, &members);
                s.live_members.set(members);
            }
        },
    );
}

/// Show channel `channel_id` of server `sid`, wherever the user is now.
pub(super) fn open_channel(s: &ShellState, sid: i64, channel_id: i64) {
    leave_settings(s);
    if s.active_live_server.get() != Some(sid) {
        enter_live_server(s.clone(), sid, s.live_unread.clone(), Some(channel_id));
        return;
    }
    s.live_dm_mode.set(false);
    s.active_live_channel.set(Some(channel_id));
    crate::auth::save_last_view_channel(sid, channel_id);
    s.gateway.request_history(channel_id, None);
}

/// What colours a person's presence dot (a theme role), by user id. Read live.
pub(crate) type PresenceRole = Rc<dyn Fn(i64) -> &'static str>;

impl ShellState {
    /// Open the dialog that creates a server.
    pub(super) fn ask_new_server(&self) {
        self.create_open.set(true);
    }

    /// Open the user's settings. A phone shows their list first, whichever page
    /// was open last.
    pub(super) fn open_user_settings(&self) {
        mobile::show_settings_nav(true);
        self.notif_mode.set(true);
    }

    /// Open the settings of the open server, on a phone with their list too.
    pub(super) fn open_server_settings(&self) {
        mobile::show_settings_nav(true);
        self.ss_open.set(true);
    }

    /// Open the dialog that makes an invite to the open server.
    pub(super) fn invite_people(&self) {
        let open = self.active_live_server.get();
        self.invite_to.set(self.live_servers.get().into_iter().find(|server| Some(server.id) == open));
    }

    /// Open the dialog that takes an invite to a server.
    pub(super) fn ask_invite(&self) {
        self.join_open.set(true);
    }

    /// Open the dialog that adds a channel (`kind` "text" or "voice") or a
    /// "category" to the open server.
    pub(super) fn ask_new_channel(&self, kind: &str) {
        let Some(server) = self.active_live_server.get() else { return };
        self.new_channel.set(Some(NewChannel { server, kind: kind.to_string() }));
    }

    /// Open the dialog that gives `what`, now called `name`, another name.
    pub(super) fn ask_rename(&self, what: Renamed, name: &str) {
        self.renaming.set(Some((what, name.to_string())));
    }

    /// Ask before the channel `id`, or with `category` the category, is
    /// deleted.
    pub(super) fn ask_delete(&self, id: i64, name: &str, category: bool) {
        let Some(server) = self.active_live_server.get() else { return };
        let (title, text) = if category {
            ("Delete Category", format!("Delete {name}? The channels in it stay, and move to the top of the list."))
        } else {
            ("Delete Channel", format!("Delete {name}? Its messages are deleted with it, and this can't be undone."))
        };
        let delete = move || async move {
            if category {
                crate::backend::delete_category(server, id).await
            } else {
                crate::backend::delete_channel(server, id).await.map(|_| ())
            }
        };
        crate::confirm::ask(Question::new(title, "Deleting…", text, delete));
    }

    /// See [`PresenceRole`].
    pub(super) fn presence_role(&self) -> PresenceRole {
        let (presence, rev) = (self.live_presence.clone(), self.live_presence_rev);
        Rc::new(move |user_id| {
            rev.get();
            crate::presence_dot::presence_status_role(presence.borrow().get(&user_id).map_or("offline", String::as_str))
        })
    }
}

/// Show the direct conversation `dm_id`, wherever the user is now.
pub(super) fn open_direct(s: &ShellState, dm_id: i64) {
    leave_settings(s);
    show_direct(s, dm_id);
}

/// Make `dm_id` the open direct conversation, and the direct messages what is in
/// front of the servers.
pub(super) fn show_direct(s: &ShellState, dm_id: i64) {
    s.friends_open.set(false);
    s.live_dm_mode.set(true);
    s.live_dm_active.set(Some(dm_id));
    crate::auth::save_last_view_dm(dm_id);
    s.live_dm_messages.load(dm_id);
}

/// Bring the conversation pane to the front: close what covers it.
fn leave_settings(s: &ShellState) {
    popups::close_all(s);
    s.voice_stage.set(None);
    mobile::show(mobile::Pane::Chat);
}
