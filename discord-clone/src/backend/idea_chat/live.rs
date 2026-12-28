//! The second backend's live connection: the `GatewayHandle` the UI holds and
//! the reducer that folds `idea_state` Down/Up frames. The Cassette socket
//! (`server::use_socket`) delivers `WsServerMsg` frames directly; idea-chat's
//! wire carries a reducer state plus a per-connection event sequence, so this
//! mirrors `use_socket`'s own loop and translates each applied event into the
//! `WsServerMsg` frames the UI's frame watcher already listens to.
//!
//! The reducer state and cursor are wire bookkeeping (process-wide holders,
//! like the socket's own internals), not reactive app state; the UI's reactive
//! surface stays the signals the handle carries.

use server::{ServerError, Socket, SocketStatus, SocketSender};
use runtime_core::{Signal, signal, driver, ScopeAlive};
use serde_json::to_string;

use discord_server::server_settings::{WsServerMsg, MessageAttachment, next_frame_seq};
use discord_server::voice::VoiceUser;

use chat_model::{Id, User, Channel, Me, Message, Presence, Relation, Millis, Status};
use chat_model::live::{State, Event, Action};
use chat_model::timeline::{Page};
use idea_state::{Cursor, Step};
use crate::backend::idea_chat::model;
use crate::backend::idea_chat::model::{Down, Up, Window};
use crate::backend::idea_chat::idmap;
use crate::backend::idea_chat::client;
use crate::backend::idea_chat::emoji;
use crate::backend::idea_chat::impl_dms::dm_message_of;
use crate::app::pages;

// --- the reducer's world ---------------------------------------------------

static STATE: std::sync::OnceLock<std::sync::Mutex<State>> = std::sync::OnceLock::new();
static CURSOR: std::sync::OnceLock<std::sync::Mutex<Cursor>> = std::sync::OnceLock::new();

fn state() -> &'static std::sync::Mutex<State> {
    STATE.get_or_init(Default::default)
}

fn cursor() -> &'static std::sync::Mutex<Cursor> {
    CURSOR.get_or_init(Default::default)
}

/// An upload id → its `Attachment.url` (`/f/<key>`), remembered for the
/// emoji and sticker records, whose `upload` ids carry no url of their own:
/// the bytes only ever ride the wire as the upload id, so the url a client
/// uploaded under is kept in this session's holder — one entry per upload,
/// written as its triplet finishes. An id another client uploaded has no url
/// here (the key is random, so it is not derivable); those records then draw
/// the `:name:` / name fallback until a url-capable snapshot rev lands.
static UPLOAD_URLS: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<Id, String>>> = std::sync::OnceLock::new();

fn upload_urls() -> &'static std::sync::Mutex<std::collections::HashMap<Id, String>> {
    UPLOAD_URLS.get_or_init(Default::default)
}

/// An absolute image URL for an upload id: the remembered `/f/<key>` when this
/// browser uploaded it, else the empty string — the picker's fallback to the
/// `:name:` word. The key is random, so an id another client uploaded has no
/// url here.
pub(crate) fn file_url(upload: Id) -> String {
    match upload_urls().lock().map(move |urls| urls.get(&upload).cloned()).unwrap_or_else(move |p| p.into_inner().get(&upload).cloned()) {
        None => "".to_string(),
        Some(url) => client::origin() + url.as_str(),
    }
}

/// Who has reacted with what, per message. The app applies a reaction frame's `count` as the emoji's TOTAL (and a total of 0
/// drops the pill), but idea-chat's `ReactionChanged` event names one user and carries no total. So the sets are seeded from
/// every message row that crosses (history and live rows carry the full lists) and moved by each event, and the frame says
/// how many people now hold the reaction.
static REACTORS: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<Id, Reactors>>> = std::sync::OnceLock::new();

/// The people behind each emoji under one message.
type Reactors = std::collections::HashMap<String, std::collections::BTreeSet<Id>>;

fn reactors() -> &'static std::sync::Mutex<std::collections::HashMap<Id, Reactors>> {
    REACTORS.get_or_init(Default::default)
}

/// The reducer's current visible world (empty until the first snapshot).
pub(crate) fn snapshot() -> State {
    let held = state().lock().unwrap_or_else(move |p| p.into_inner());
    held.clone()
}

/// Fold one event per the per-connection sequence. Apply advances and returns
/// true; a Duplicate returns false; a Gap drops the state (untrustworthy),
/// flags a reconnect (see `take_gap`) and returns false.
pub(crate) fn fold(event: Event, seq: u64) -> bool {
    // The cursor lock is held only during `step`: `drop_state` and the
    // state lock below re-take the same mutexes, and a non-recursive
    // std mutex deadlocks if folded with the guard still in hand.
    let step = {
        let mut cur = cursor().lock().unwrap_or_else(move |p| p.into_inner());
        cur.step(seq)
    };
    match step {
        Step::Apply => {
            state().lock().unwrap_or_else(move |p| p.into_inner()).apply(&event);
            told(people_in(&event));
            true
        },
        Step::Duplicate => false,
        Step::Gap => {
            GAP_SEEN.store(true, std::sync::atomic::Ordering::SeqCst);
            drop_state();
            false
        },
    }
}

/// A gap means the world is gone until the next snapshot, and the server only
/// sends one on a NEW connection: the receive loop reads this flag and leaves
/// so the retry loop reconnects and gets a fresh snapshot.
static GAP_SEEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Take the gap flag: true exactly once per gap, then cleared.
pub(crate) fn take_gap() -> bool {
    GAP_SEEN.swap(false, std::sync::atomic::Ordering::SeqCst)
}

/// Replace the state wholesale and set the cursor to the snapshot's sequence.
pub(crate) fn take_snapshot(world: State, seq: u64) {
    told(world.users.values());
    *state().lock().unwrap_or_else(move |p| p.into_inner()) = world;
    *cursor().lock().unwrap_or_else(move |p| p.into_inner()) = Cursor::at(seq);
}

/// Everyone `event` describes. The ones it only names by id are in the state already.
fn people_in(event: &Event) -> &[User] {
    match event {
        Event::UserUpdated { user } | Event::MemberJoined { user, .. } | Event::RelationChanged { user, .. } => std::slice::from_ref(user),
        Event::MeUpdated { me } => std::slice::from_ref(&me.user),
        Event::SpaceUpserted { users, .. } => users,
        _ => &[],
    }
}

/// Take in what the server says about `users`, in an event or in the answer to a call.
pub(crate) fn told<'a>(users: impl IntoIterator<Item = &'a User> + Clone) {
    follow_account(users.clone());
    remember(users);
}

/// The viewer, if among `users`, may have a new username or picture, chosen here or on another device. What this browser keeps
/// for the account is kept under its username, so that goes along: an empty id table would make every id on the screen mean
/// nothing. The picture is kept for the next start, which draws it before the server has said anything.
fn follow_account<'a>(users: impl IntoIterator<Item = &'a User>) {
    let known_as = account();
    let me = wire_of(crate::auth::CURRENT_USER_ID.load(std::sync::atomic::Ordering::SeqCst));
    let Some(user) = users.into_iter().find(|user| user.id == me) else { return };
    if user.handle != known_as {
        idmap::username_changed(&known_as, &user.handle);
        crate::backend::idea_chat::device::username_changed(&known_as, &user.handle);
        crate::backend::idea_chat::themes::username_changed(&known_as, &user.handle);
        crate::cassette_pair::username_changed(&known_as, &user.handle);
        crate::auth::set_username(&user.handle);
    }
    crate::auth::refresh_saved_avatar(user.avatar.clone());
}

/// Put `users` in the client's people registry, which every avatar and name on screen is drawn from. Done here, as the state
/// takes them in, so a person looks right wherever they show and whichever screen asked first.
fn remember<'a>(users: impl IntoIterator<Item = &'a User>) {
    crate::auth::remember_people(users.into_iter().map(|user| {
        (user.handle.clone(), crate::auth::Person {
            avatar: user.avatar.clone(),
            display_name: display_of(user.clone()),
            decoration: user.avatar_decoration.clone(),
        })
    }));
}

/// What somebody is called whom the state does not know.
const FORMER_MEMBER: &str = "Former member";

/// The handle of `user`. The state knows everybody the viewer shares a server or a conversation with. Whoever left since they
/// wrote something is only an id in it, and the server has no way to ask who that is: the id stands in for the handle, which it
/// can never be, and shows as [`FORMER_MEMBER`].
pub(crate) fn handle_of(world: &State, user: Id) -> String {
    if let Some(known) = world.users.get(&user) {
        return known.handle.clone();
    }
    let stand_in = uuid_to_string(user);
    let person = crate::auth::Person { display_name: Some(FORMER_MEMBER.to_string()), ..Default::default() };
    crate::auth::remember_people([(stand_in.clone(), person)]);
    stand_in
}

pub(crate) fn drop_state() {
    *state().lock().unwrap_or_else(move |p| p.into_inner()) = State::default();
    *cursor().lock().unwrap_or_else(move |p| p.into_inner()) = Cursor::at(0);
}

// --- id table + vocabulary words -----------------------------------------

/// The signed-in account's handle: the one key its id table uses.
fn account() -> String {
    crate::auth::current_username()
}

/// The i64 the table gives for a wire UUID (assigning it if unseen).
pub(crate) fn see(uuid: Id) -> i64 {
    idmap::see(account(), uuid_to_string(uuid))
}

/// The i64 the UI holds for `handle` (0 when the handle is not in the
/// snapshot the app is reading): the suite needs it to name a chat user to
/// the `cassette.open_user_menu` hook, since the chat database's UUIDs are
/// not the ids the UI speaks.
pub(crate) fn handle_id_of(handle: &str) -> i64 {
    match snapshot().users.iter().find(|(_, user)| user.handle == handle) {
        Some((uuid, _)) => see(*uuid),
        None => 0,
    }
}

/// A channel's name, from the live snapshot the app is reading.
pub(crate) fn channel_name(channel_id: i64) -> Option<String> {
    snapshot().channels.get(&wire_of(channel_id)).map(|c| c.name.clone()).filter(|n| !n.is_empty())
}

/// Whether `channel` is gone from `world`: it was deleted, or the viewer is out of its server. A world without a viewer is
/// empty, and says nothing.
pub(crate) fn is_gone(world: &State, channel: Id) -> bool {
    world.me.is_some() && !world.channels.contains_key(&channel)
}

/// What is unread in a channel or a direct conversation, from the live snapshot (see `impl_messages::unread_in`).
pub(crate) fn unread_in(channel_id: i64) -> (i64, i64) {
    let wire = wire_of(channel_id);
    let world = state().lock().unwrap_or_else(move |p| p.into_inner());
    world.channels.get(&wire).map_or((0, 0), |channel| crate::backend::idea_chat::impl_messages::unread_in(&world, channel))
}

/// The unread messages of a channel, from the live snapshot.
pub(crate) fn unread_span(channel_id: i64) -> Option<crate::backend::UnreadSpan> {
    let wire = wire_of(channel_id);
    let world = state().lock().unwrap_or_else(move |p| p.into_inner());
    world.channels.get(&wire).and_then(|channel| crate::backend::UnreadSpan::of(&world, channel))
}

/// What you may do with the messages of a channel, from the live snapshot (see `perms::message_rights`).
pub(crate) fn message_rights(channel_id: i64) -> crate::backend::MessageRights {
    let wire = wire_of(channel_id);
    let world = state().lock().unwrap_or_else(move |p| p.into_inner());
    crate::backend::idea_chat::perms::message_rights(&world, wire)
}

/// How many members of a server are around, from the live snapshot.
pub(crate) fn online_in(server_id: i64) -> usize {
    let wire = wire_of(server_id);
    let world = state().lock().unwrap_or_else(move |p| p.into_inner());
    let Some(space) = world.spaces.get(&wire) else { return 0 };
    space.members.keys().filter(|member| world.presence_of(**member) != Presence::Offline).count()
}

/// The wire UUID behind an i64 the UI holds.
pub(crate) fn wire_of(id: i64) -> Id {
    let raw = idmap::uuid_of(account(), id).unwrap_or_default();
    match Id::parse_str(&raw) {
        Ok(parsed) => parsed,
        Err(_) => Id::nil(),
    }
}

pub(crate) fn uuid_to_string(id: Id) -> String {
    id.to_string()
}

/// The presence word the UI draws. chat-model's `Busy` is "do not disturb"
/// with a name, so RWND's dnd rides it rather than collapsing to online
/// (the wire study's open question §9 asked what the policy should be once
/// the server's vocabulary grows; invisible has no counterpart and rides
/// offline in `client_set_status`).
pub(crate) fn presence_word(status: Presence) -> String {
    match status {
        Presence::Online => "online".to_string(),
        Presence::Idle => "idle".to_string(),
        Presence::Busy => "dnd".to_string(),
        Presence::Offline => "offline".to_string(),
    }
}

/// RWND's rank word for a member of a roles-carrying space: the owner is
/// "owner"; a member holding a role tagged admin (`IsAdmin`) is "moderator";
/// everyone else is "member". chat-model's `Role` is a named record now, so
/// the word comes from ownership and the admin tag rather than a fixed enum —
/// the closest RWND rank to a holder of an admin-tagged role is moderator.
pub(crate) fn role_word(space: chat_model::Space, user: Id, member: chat_model::Member) -> String {
    if user == space.owner {
        "owner".to_string()
    } else if member.roles.iter().any(move |r| chat_model::perms::covers(
        space.roles.get(r).map(move |role| role.permissions).unwrap_or(0),
        chat_model::perms::ADMIN,
    )) {
        "moderator".to_string()
    } else {
        "member".to_string()
    }
}

/// The rank word `user` holds in space `space` of the current snapshot: reads
/// the space's members and roles off the reducer, so callers that hold only
/// ids (the profile card, a member row) need not thread the space struct.
/// A person not in the space (or an unknown space) reads as "member".
pub(crate) fn role_word_of(space: Id, user: Id) -> String {
    let world = snapshot();
    match world.spaces.get(&space) {
        None => "member".to_string(),
        Some(found_space) => match found_space.members.get(&user) {
            None => "member".to_string(),
            Some(member) => role_word(found_space.clone(), user, member.clone()),
        },
    }
}

/// The relation word `FriendChanged.action` and the profile's `relationship`
/// speak. RWND names the four states exactly as chat-model orders them.
pub(crate) fn relation_word(relation: Relation) -> String {
    match relation {
        Relation::Friend => "friends".to_string(),
        Relation::Incoming => "incoming".to_string(),
        Relation::Outgoing => "outgoing".to_string(),
        Relation::Blocked => "blocked".to_string(),
    }
}

pub(crate) fn millis_at(at: Millis) -> i64 {
    at
}

// --- events → the UI's frame vocabulary ----------------------------------

/// Translate one applied live event into the frames the UI listens to. One
/// frame at most: they are all handed over in the same instant, and the screens
/// read only the last one of those (see [`deliver_spaced`]).
pub(crate) fn frames_for(event: Event) -> Vec<WsServerMsg> {
    let mut out: Vec<WsServerMsg> = Vec::new();
    match event {
        Event::UserUpdated { user } => out.push(profile_frame(user.clone())),
        Event::MeUpdated { me } => out.push(status_choice(me.clone())),
        Event::PresenceChanged { user, status } => out.push(presence(user, status.presence)),
        // The space restated whole (a category was deleted): the screens read its channels again from the state.
        Event::SpaceUpserted { space, .. } => out.push(settings_changed(space.id)),
        Event::SpaceRenamed { space, .. } => out.push(settings_changed(space)),
        Event::SpaceRemoved { space } => out.push(settings_changed(space)),
        Event::MemberJoined { space, user, .. } => out.push(member_changed(space, user.id, true)),
        Event::MemberRoles { space, .. } => out.push(roles_changed(space)),
        // Ownership moved, and with it what people may do: the members (the roster names the owner) are read again
        // with the roles.
        Event::OwnerChanged { space, owner: _ } => out.push(roles_changed(space)),
        // The space's role set restated: the roles screen and the channel list
        // (roles and their masks decide which channels a person sees) re-read.
        Event::RolesChanged { space, .. } => out.push(roles_changed(space)),
        // The everyone baseline restated: what every member may do moved, so
        // the same screens that a role change refreshes must re-read here too.
        Event::BaselineChanged { space, .. } => out.push(roles_changed(space)),
        Event::MemberLeft { space, user } => out.push(member_changed(space, user, false)),
        Event::CategoriesChanged { space, .. } => out.push(settings_changed(space)),
        Event::SpaceOrder { spaces } => out.push(settings_changed(space_order_first(spaces.clone()))),
        Event::ChannelUpserted { channel } => out.push(channel_changed(channel.clone())),
        Event::MessageCreated { message } => out.push(message_arrived(message.clone(), &snapshot())),
        Event::MessageEdited { message } => out.push(edited(message.clone())),
        Event::MessageDeleted { channel, message } => out.push(deleted(channel, message)),
        Event::ReactionChanged { channel, message, emoji, user, added } => out.push(
            reaction(added, channel, message, user, emoji),
        ),
        Event::Typing { channel, user } => out.push(typing(channel, user)),
        Event::RelationChanged { user, relation } => out.push(friend(user.id, relation)),
        // The space's custom emoji or stickers restated: members refetch them
        // (state.apply already folded them into the snapshot).
        Event::EmojiChanged { space, emoji: _ } => out.push(emoji_changed(space)),
        Event::StickersChanged { space, stickers: _ } => out.push(stickers_changed(space)),
        Event::Read { channel, last_read: _ } => out.push(channel_read(channel)),
        // Rings, call keys, mutes and devices have no RWND screen behind this
        // backend yet; the state still folds them, the frames stay out. A
        // server-internal restate: this client waits for a fresh snapshot.
        // Voice: the sidebar draws each channel's connected names from the
        // whole-list roster frame, so each voice event answers with one
        // roster for its channel, built from the folded snapshot.
        Event::VoiceJoined { state } => out.push(voice_roster_of(&snapshot(), state.channel)),
        Event::VoiceUpdated { state } => out.push(voice_roster_of(&snapshot(), state.channel)),
        Event::VoiceLeft { channel, user: _ } => out.push(voice_roster_of(&snapshot(), channel)),
        Event::RingUpdated { .. } => {},
        Event::RingEnded { .. } => {},
        Event::KeyRequested { .. } => {},
        Event::KeyDelivered { .. } => {},
        Event::MutedChanged { .. } => {},
        // The person's whole notification setting set restated (one of their other sessions changed a row).
        Event::NotificationSettingsChanged { .. } => out.push(notification_settings_changed()),
        Event::DevicesChanged { .. } => {},
        Event::Resync => drop_state(),
        Event::ChannelRemoved { .. } => {},
    }
    out
}

/// The refresh frames a snapshot owes the UI. A snapshot replaces the world
/// wholesale: on connect, and again whenever the server restates it (making or
/// joining a space re-derives the connection's topics, so idea-chat answers with
/// a fresh snapshot rather than a space event). The screens re-read the state only
/// when a frame tells them to, so each space and each direct conversation in the
/// new world gets the frame its event would have produced: the server list
/// re-reads on a settings frame, and the open server's members and channels on a
/// roles frame (roles and overwrites decide which channels a person sees, which is
/// exactly what a restated world may have changed).
pub(crate) fn frames_for_world(world: &State) -> Vec<WsServerMsg> {
    let mut out: Vec<WsServerMsg> = Vec::new();
    for space in world.space_order.iter() {
        out.push(settings_changed(*space));
        out.push(roles_changed(*space));
    }
    for channel in world.channels.values() {
        if channel.space.is_none() {
            out.push(channel_changed(channel.clone()));
        }
    }
    out
}

/// The whole-list roster frame for one channel's current call.
pub(crate) fn voice_roster_of(world: &State, channel: Id) -> WsServerMsg {
    WsServerMsg::VoiceRoster { channel_id: see(channel), entries: callers(world, channel), seq: 0 }
}

/// Everybody who is in a call, by its channel.
pub(crate) fn rosters_of(world: &State) -> std::collections::HashMap<i64, Vec<VoiceUser>> {
    world.voice.keys().map(|channel| (see(*channel), callers(world, *channel))).collect()
}

/// The people in one channel's current call: names and
/// avatars resolved from the state's users, flags copied, join order kept. A
/// user the state has no record for (they left the space, so the reducer has
/// no row to draw a handle from) is named by their id, the way
/// `friend_user_row` names a missing user.
fn callers(world: &State, channel: Id) -> Vec<VoiceUser> {
    let mut entries: Vec<VoiceUser> = Vec::new();
    for person in world.in_call(channel).into_iter() {
        let user = match world.users.get(&person.user) {
            None => VoiceUser {
                user_id: see(person.user),
                username: see(person.user).to_string(),
                avatar_url: None,
                muted: person.muted,
                deafened: person.deafened,
                camera: person.camera,
                screen_share: person.screen,
            },
            Some(found) => VoiceUser {
                user_id: see(person.user),
                username: found.handle.clone(),
                avatar_url: found.avatar.clone(),
                muted: person.muted,
                deafened: person.deafened,
                camera: person.camera,
                screen_share: person.screen,
            },
        };
        entries.push(user);
    }
    entries
}

fn space_order_first(spaces: Vec<Id>) -> Id {
    match spaces.first() {
        Some(id) => *id,
        None => Id::nil(),
    }
}

pub(crate) fn profile_frame(user: User) -> WsServerMsg {
    let display = display_of(user.clone());
    WsServerMsg::ProfileChanged {
        user_id: see(user.id),
        username: user.handle,
        display_name: display,
        avatar_decoration: user.avatar_decoration,
        seq: next_frame_seq(),
    }
}

pub(crate) fn status_choice(me: Me) -> WsServerMsg {
    WsServerMsg::StatusChoice { status: presence_word(me.status.presence), seq: next_frame_seq() }
}

pub(crate) fn who_is_online(world: &State) -> WsServerMsg {
    let people = world
        .users
        .keys()
        .map(|user| (*user, world.presence_of(*user)))
        .filter(|(_, presence)| *presence != Presence::Offline)
        .map(|(user, presence)| (see(user), presence_word(presence)))
        .collect();
    WsServerMsg::WhoIsOnline { people, seq: next_frame_seq() }
}

pub(crate) fn presence(user: Id, status: Presence) -> WsServerMsg {
    WsServerMsg::Presence { user_id: see(user), status: presence_word(status), seq: next_frame_seq() }
}

pub(crate) fn settings_changed(space: Id) -> WsServerMsg {
    WsServerMsg::ServerSettingsChanged { server_id: see(space), seq: next_frame_seq() }
}

pub(crate) fn roles_changed(space: Id) -> WsServerMsg {
    WsServerMsg::RolesChanged { server_id: see(space), seq: next_frame_seq() }
}

/// `channel` came, changed or went: the list it is in is to be read again.
pub(crate) fn channel_changed(channel: Channel) -> WsServerMsg {
    match channel.space {
        None => WsServerMsg::DmChanged { dm_id: see(channel.id), seq: next_frame_seq() },
        Some(space) => WsServerMsg::ServerSettingsChanged { server_id: see(space), seq: next_frame_seq() },
    }
}

pub(crate) fn member_changed(space: Id, user: Id, joined: bool) -> WsServerMsg {
    WsServerMsg::MemberChanged { server_id: see(space), user_id: see(user), joined, seq: next_frame_seq() }
}

pub(crate) fn channel_read(channel: Id) -> WsServerMsg {
    WsServerMsg::ChannelRead { channel_id: see(channel), seq: next_frame_seq() }
}

pub(crate) fn notification_settings_changed() -> WsServerMsg {
    WsServerMsg::NotificationSettingsChanged { seq: next_frame_seq() }
}

pub(crate) fn typing(channel: Id, user: Id) -> WsServerMsg {
    WsServerMsg::Typing { channel_id: see(channel), user_id: see(user), seq: next_frame_seq() }
}

pub(crate) fn friend(user: Id, relation: Option<Relation>) -> WsServerMsg {
    let action = match relation {
        Some(other) => relation_word(other),
        None => "removed".to_string(),
    };
    WsServerMsg::FriendChanged { friend_id: see(user), action, seq: next_frame_seq() }
}

pub(crate) fn emoji_changed(space: Id) -> WsServerMsg {
    WsServerMsg::EmojiChanged { server_id: see(space), seq: next_frame_seq() }
}

pub(crate) fn stickers_changed(space: Id) -> WsServerMsg {
    WsServerMsg::StickersChanged { server_id: see(space), seq: next_frame_seq() }
}

pub(crate) fn deleted(channel: Id, message: Id) -> WsServerMsg {
    WsServerMsg::MessageDeleted { message_id: see(message), channel_id: see(channel), seq: next_frame_seq() }
}

pub(crate) fn error_frame(reason: String) -> WsServerMsg {
    WsServerMsg::Error { reason, seq: next_frame_seq() }
}

pub(crate) fn display_of(user: User) -> Option<String> {
    if user.display_name == user.handle {
        None
    } else {
        Some(user.display_name)
    }
}

/// Hand the screens a run of frames one at a time. They watch ONE signal, and setting it several times in the same instant leaves
/// only the last value to be read, so frames sent in a burst (a snapshot's refresh frames) have to be spaced.
fn deliver_spaced(incoming: Signal<Option<WsServerMsg>>, frames: Vec<WsServerMsg>) {
    for (index, frame) in frames.into_iter().enumerate() {
        runtime_core::after_ms_detached((index as i32) * 25, move || {
            if incoming.is_alive() {
                incoming.set_always(Some(frame));
            }
        });
    }
}

/// A stored body written the way people read it: the server keeps a mention as
/// `<@uuid>`, a role mention as `<%uuid>` and a channel link as `<#uuid>`, but
/// the app's mention pills and channel links work on `@handle`, `@RoleName` and
/// `#name`. Tokens it cannot name stay as they are. A custom emoji's token comes
/// back with this account's own number for it (see `emoji::from_wire`).
/// What a message row says: its body (mentions named, emoji mapped), or for a "joined the server" entry (no body; the server
/// notes it with `MessageKind::Joined`) the marker the message list draws as a slim system line instead of an empty message.
pub(crate) fn content_of(message: &Message, world: &State) -> String {
    match message.kind {
        chat_model::MessageKind::Joined => crate::backend::JOINED_MARKER.to_string(),
        _ => readable_body(&message.body, world),
    }
}

pub(crate) fn readable_body(body: &str, world: &State) -> String {
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let token = tail.get(0..39).filter(|t| t.ends_with('>') && (t.starts_with("<@") || t.starts_with("<#") || t.starts_with("<%")));
        match token.and_then(|t| uuid::Uuid::parse_str(&t[2..38]).ok().map(|id| (t, id))) {
            Some((t, id)) => {
                let name = if t.starts_with("<@") {
                    world.users.get(&id).map(|u| format!("@{}", u.handle))
                } else if t.starts_with("<%") {
                    // A deleted role answers an empty name, which leaves its
                    // old mentions as the plain token, like chat-model's rule.
                    match world.role_label(id).as_str() {
                        "" => None,
                        role_name => Some(format!("@{}", role_name)),
                    }
                } else {
                    world.channels.get(&id).map(|c| format!("#{}", c.name))
                };
                match name {
                    Some(n) => out.push_str(&n),
                    None => out.push_str(t),
                }
                rest = &tail[39..];
            }
            None => {
                out.push('<');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    emoji::from_wire(&out)
}

/// The people a message mentions, as the app counts them. `@everyone` names no
/// one, but the server notifies everyone who can read the channel except the
/// author, so for the viewer it counts as a mention of them (the app's
/// unread-mention count and the row highlight both ask "is my id in the list").
/// A `<%role>` token names its holders, so a viewer holding a mentioned role
/// reads exactly as a directly named person does — the row highlights and the
/// mention badge count it, like RWND's own `resolve_mentions` for its roles.
pub(crate) fn mentioned_ids(message: &Message, world: &State) -> Vec<i64> {
    let mut ids: Vec<i64> = message.mentions.iter().map(move |u| see(*u)).collect();
    if message.mentions_everyone {
        if let Some(me) = world.me.as_ref() {
            if me.user.id != message.author {
                let mine = see(me.user.id);
                if !ids.contains(&mine) {
                    ids.push(mine);
                }
            }
        }
    }
    for role_id in message.mention_roles.iter() {
        let Some(space_id) = world.channels.get(&message.channel).and_then(move |c| c.space) else { continue };
        let Some(space) = world.spaces.get(&space_id) else { continue };
        for (user_id, member) in space.members.iter() {
            if member.roles.contains(role_id) && *user_id != message.author {
                let holder = see(*user_id);
                if !ids.contains(&holder) {
                    ids.push(holder);
                }
            }
        }
    }
    ids
}

pub(crate) fn edited(message: Message) -> WsServerMsg {
    let world = snapshot();
    let content = content_of(&message, &world);
    let mentioned = mentioned_ids(&message, &world);
    WsServerMsg::MessageEdited {
        message_id: see(message.id),
        channel_id: see(message.channel),
        content,
        edited_at: millis_at(message.edited_at.unwrap_or(message.at)),
        mentioned_user_ids: mentioned,
        seq: next_frame_seq(),
    }
}

pub(crate) fn reaction(added: bool, channel: Id, message: Id, user: Id, emoji: String) -> WsServerMsg {
    let seq = next_frame_seq();
    let total = {
        let mut held = reactors().lock().unwrap_or_else(|p| p.into_inner());
        let who = held.entry(message).or_default().entry(emoji.clone()).or_default();
        if added { who.insert(user); } else { who.remove(&user); }
        who.len() as _
    };
    if added {
        WsServerMsg::ReactionAdd { message_id: see(message), channel_id: see(channel), user_id: see(user), emoji, count: total, seq }
    } else {
        WsServerMsg::ReactionRemove { message_id: see(message), channel_id: see(channel), user_id: see(user), emoji, count: total, seq }
    }
}

/// Who wrote a message, as its frame names them: the handle, the avatar and the decoration, read from the reducer's
/// users. An author the state does not know has neither of the last two.
pub(crate) fn author_of(world: &State, author: Id) -> (String, Option<String>, Option<String>) {
    match world.users.get(&author) {
        Some(user) => (user.handle.clone(), user.avatar.clone(), user.avatar_decoration.clone()),
        None => (handle_of(world, author), None, None),
    }
}

/// A new message as the frame its screen listens for: a channel without a
/// space is a direct conversation, which the DM screen draws.
pub(crate) fn message_arrived(message: Message, world: &State) -> WsServerMsg {
    match world.channels.get(&message.channel) {
        Some(channel) if channel.space.is_none() => {
            let row = dm_message_of(message, world);
            WsServerMsg::DmMessage {
                message_id: row.message_id,
                dm_id: row.channel_id,
                author_id: row.author_id,
                author_username: row.author_username,
                author_avatar: row.author_avatar,
                author_decoration: row.author_decoration,
                content: row.content,
                created_at: row.created_at,
                sticker: row.sticker,
                seq: next_frame_seq(),
            }
        }
        _ => message_row(message, true),
    }
}

pub(crate) fn message_row(message: Message, new: bool) -> WsServerMsg {
    let world = snapshot();
    let content = content_of(&message, &world);
    let mentioned = mentioned_ids(&message, &world);
    let viewer = match &world.me {
        Some(me) => me.user.id,
        None => message.author,
    };
    let (author_username, author_avatar, author_decoration) = author_of(&world, message.author);
    let mut reactions: Vec<(String, u32, bool)> = Vec::new();
    let mut who = Reactors::new();
    for entry in message.reactions.iter() {
        reactions.push((entry.emoji.clone(), entry.users.len() as u32, entry.users.iter().any(move |u| *u == viewer)));
        who.insert(entry.emoji.clone(), entry.users.iter().copied().collect());
    }
    reactors().lock().unwrap_or_else(|p| p.into_inner()).insert(message.id, who);
    let mut attachments: Vec<MessageAttachment> = Vec::new();
    for file in message.attachments.iter() {
        attachments.push(MessageAttachment {
            id: see(file.id),
            filename: file.name.clone(),
            mime: file.content_type.clone(),
            url: file.url.clone(),
            width: file.width,
            height: file.height,
        });
    }
    WsServerMsg::Message {
        message_id: see(message.id),
        channel_id: see(message.channel),
        server_id: match world.channels.get(&message.channel).and_then(move |c| c.space) {
            Some(space) => see(space),
            None => 0,
        },
        author_id: see(message.author),
        author_username: author_username.to_string(),
        author_avatar,
        author_decoration,
        content,
        created_at: millis_at(message.at),
        edited_at: match message.edited_at {
            Some(at) => Some(millis_at(at)),
            None => None,
        },
        new,
        mentioned_user_ids: mentioned,
        reply_to_message_id: match message.reply_to {
            Some(reply) => Some(see(reply.id)),
            None => None,
        },
        reactions,
        attachments,
        embeds: Vec::new(),
        sticker: match message.sticker {
            Some(sticker) => emoji::sticker_copy(&world, sticker),
            None => None,
        },
        seq: next_frame_seq(),
    }
}

// --- the handle the UI holds ---------------------------------------------

#[derive(Clone, Copy)]
pub struct GatewayHandle {
    incoming: Signal<Option<WsServerMsg>>,
    status: Signal<SocketStatus>,
    sender: Signal<Option<SocketSender<Up>>>,
}

impl GatewayHandle {
    pub fn incoming(self: GatewayHandle) -> Signal<Option<WsServerMsg>> {
        self.incoming
    }

    pub fn connection_status(self: GatewayHandle) -> SocketStatus {
        self.status.get()
    }

    /// The only live-socket Action: "I am typing here" — ephemeral, shown
    /// transiently by the client.
    pub fn announce_typing(self: GatewayHandle, channel_id: i64) {
        match self.sender.get() {
            Some(tx) => {
                let _ = tx.send(Up::Action(Action::Typing { channel: wire_of(channel_id) }));
            }
            None => {}
        }
    }

    /// An edit is an RPC (the wire study's §3.5). Its answer is the message as
    /// it is now, and goes the way of the live event that the edit causes, so
    /// the text changes also while the live connection is lost.
    pub fn edit_message(self: GatewayHandle, message_id: i64, content: String, done: impl FnOnce(Result<(), String>) + 'static) {
        let incoming = self.incoming;
        runtime_core::spawn_then_in(&crate::app::shell_alive(), client_edit(message_id, content), move |answer| {
            done(match answer {
                Ok(message) => {
                    incoming.set_always(Some(edited(message)));
                    Ok(())
                }
                Err(e) => Err(reason(e)),
            });
        });
    }

    /// `message_id` was deleted from here. What the live event does is done now,
    /// so the message goes also while the live connection is lost.
    pub fn message_deleted(self: GatewayHandle, channel_id: i64, message_id: i64) {
        self.incoming.set_always(Some(deleted(wire_of(channel_id), wire_of(message_id))));
    }

    pub fn set_status(self: GatewayHandle, status: String) {
        let incoming = self.incoming;
        runtime_core::spawn_then_in(&crate::app::shell_alive(), client_set_status(status), move |answer| {
            if let Err(e) = answer {
                incoming.set_always(Some(error_frame(reason(e))));
            }
        });
    }

    /// History is a page RPC. Its rows are the same `Message { new: false }`
    /// frames the Cassette socket injects, so the UI's scroll path is shared,
    /// and they travel inside the page's one `History` frame, so the list draws
    /// them together. Anchored on the app shell: the control that asks (a channel row,
    /// the "Load earlier" button) is rebuilt by its own press, so a reply tied to
    /// it would be dropped.
    pub fn request_history(self: GatewayHandle, channel_id: i64, before_id: Option<i64>) {
        let (incoming, earlier) = (self.incoming, before_id.is_some());
        pages::asked(channel_id, earlier);
        runtime_core::spawn_then_in(
            &crate::app::shell_alive(),
            history(channel_id, before_id),
            move |page| {
                match page {
                    Ok(page) => incoming.set_always(Some(WsServerMsg::History {
                        channel_id,
                        has_more: page.older,
                        messages: page.messages.into_iter().map(|m| message_row(m, false)).collect(),
                        seq: next_frame_seq(),
                    })),
                    Err(e) => {
                        pages::lost(channel_id, earlier);
                        incoming.set_always(Some(error_frame(reason(e))));
                    }
                }
            },
        );
    }
}

// --- the RPC verbs the handle runs --------------------------------------

async fn client_edit(message_id: i64, content: String) -> Result<Message, ServerError> {
    let mut args = Vec::new();
    args.push(client::arg(wire_of(message_id)));
    args.push(client::arg(emoji::to_wire(&content)));
    client::call_as::<Message>("edit", args).await
}

async fn client_set_status(status: String) -> Result<Me, ServerError> {
    let presence = match status.as_str() {
        "idle" => Presence::Idle,
        "away" => Presence::Idle,
        "dnd" => Presence::Busy,
        "busy" => Presence::Busy,
        "invisible" => Presence::Offline,
        _ => Presence::Online,
    };
    let mut args = Vec::new();
    args.push(client::arg(Status { presence, text: None }));
    client::call_as::<Me>("set_status", args).await
}

pub(crate) async fn history(channel_id: i64, before_id: Option<i64>) -> Result<Page, ServerError> {
    let window = match before_id {
        Some(id) => Window::before(wire_of(id)),
        None => Window::latest(),
    };
    let mut args = Vec::new();
    args.push(client::arg(wire_of(channel_id)));
    args.push(client::arg(window));
    client::call_as::<Page>("history", args).await
}

pub(crate) fn reason(e: ServerError) -> String {
    crate::errors::friendly(&e)
}

/// The upload triplet (`docs/idea-chat-wire.md` §3): `begin_upload` → PUT the
/// bytes → `finish_upload`. `data_url` is RWND's inline `data:<mime>;base64,`
/// attachment form; on this server the bytes go through the presigned slot
/// instead. Answers the upload id the `send` / `set_avatar` /
/// `set_banner_picture` / `set_space_icon` calls take.
pub(crate) async fn upload_data_url(name: String, data_url: String, purpose: model::Purpose) -> Result<Id, ServerError> {
    if !data_url.starts_with("data:") {
        return Err(ServerError::failed("only inline image data uploads on this server"));
    }
    let Some(sep) = data_url.find(";base64,") else {
        return Err(ServerError::failed("the upload data is malformed"));
    };
    let mime = &data_url[5 .. sep];
    let raw = &data_url[sep + 8 ..];
    let bytes = match crate::profile_settings::b64_decode(raw) {
        Ok(bytes) => bytes,
        Err(why) => return Err(ServerError::Codec(why)),
    };
    upload_bytes(name.to_string(), bytes, mime.to_string(), purpose).await
}

pub(crate) async fn upload_bytes(name: String, bytes: Vec<u8>, mime: String, purpose: model::Purpose) -> Result<Id, ServerError> {
    // The expression caps are small enough to check before the round-trip:
    // refuse the same way the server words it so a too-large upload never
    // PUTs a slot. The server re-checks and its refusal rides through anyway.
    if let Some(refusal) = purpose.size_refusal(bytes.len()) {
        return Err(refusal);
    }
    let mut args = Vec::new();
    args.push(client::arg(name));
    args.push(client::arg(bytes.len() as u64));
    args.push(client::arg(mime));
    args.push(client::arg(purpose));
    let slot = match client::call_as::<model::Slot>("begin_upload", args).await {
        Err(e) => return Err(e),
        Ok(slot) => slot,
    };
    // Only the client looks into the file, so it tells a picture's size.
    let size = crate::picture_size::picture_size(&bytes);
    match client::put(slot.put_url, slot.content_type, bytes).await {
        Err(e) => return Err(e),
        Ok(_) => {},
    }
    let upload_id = slot.id;
    let mut finish = Vec::new();
    finish.push(client::arg(upload_id));
    finish.push(client::arg(size.map(|(width, _)| width)));
    finish.push(client::arg(size.map(|(_, height)| height)));
    // `finish_upload` answers the `Attachment` whose `url` (`/f/<key>`) is the
    // upload's capability — the only place a fetchable url for the bytes ever
    // appears, so it is remembered against the id: an emoji's or sticker's
    // `upload` id on the snapshot carries no url of its own.
    match client::call_as::<chat_model::Attachment>("finish_upload", finish).await {
        Err(e) => Err(e),
        Ok(attachment) => {
            upload_urls().lock().unwrap_or_else(move |p| p.into_inner())
                .insert(upload_id, attachment.url.clone());
            Ok(upload_id)
        },
    }
}

// --- the live connection itself -----------------------------------------

/// A proxy (Cloudflare on prod) closes a live socket after about 100 s of
/// silence, so the connection must say "still here" before the gap: one
/// `Up::Ping` per this interval, which the server answers with `Down::Pong`.
pub(crate) const KEEPALIVE_SECS: u64 = 25;

/// True once `idle_ms` have passed since the last time this side spoke.
fn keepalive_due(idle_ms: u64) -> bool {
    idle_ms >= KEEPALIVE_SECS * 1000
}

/// One tick per second, re-arming itself because a dropped `after_ms` handle
/// cancels. A Ping goes out when the gap reaches the interval; the chain ends
/// when the scope goes or the receive loop closes the socket (`status` is no
/// longer `Open`).
fn keepalive_tick(tx: SocketSender<Up>, status: Signal<SocketStatus>, alive: ScopeAlive, mut last_spoke: u64) {
    if !alive.get() || status.get() != SocketStatus::Open {
        return;
    }
    let now = runtime_shared::time::epoch_millis() as u64;
    if keepalive_due(now - last_spoke) {
        let _ = tx.send(Up::Ping);
        last_spoke = now;
    }
    runtime_core::after_ms_detached(1_000, move || keepalive_tick(tx, status, alive, last_spoke));
}

/// Open the second backend's stream: `live_ticket` → `/_srv/_ws/live?args=<hex
/// of [ticket]>`, then keep the reducer state and translate every applied
/// event into `WsServerMsg` deliveries — mirroring `server::use_socket`'s own
/// loop, since the payloads here are `idea_state` frames rather than the
/// `WsServerMsg` the Cassette socket carries. The session bearer/cookie
/// authenticates `live_ticket` itself; the ticket rides the URL because a
/// native WebSocket open carries no headers.
/// The connection ends with the scope that opens it (see [`end`]).
// The socket authenticates itself with `live_ticket`, so the caller's bearer
// is not carried here.
pub(crate) fn connect(_token: String) -> GatewayHandle {
    let incoming: Signal<Option<WsServerMsg>> = signal(None);
    let status: Signal<SocketStatus> = signal(SocketStatus::Connecting);
    let sender: Signal<Option<SocketSender<Up>>> = signal(None);
    let alive = ScopeAlive::current();
    runtime_core::on_scope_drop(end);
    driver::spawn_detached(async move {
        match run_once(0, incoming, status, sender, alive.clone()).await {
            Why::Stopped => {}
            Why::Retry(failures) => retry(incoming, status, sender, alive, failures),
        }
    });
    GatewayHandle { incoming, status, sender }
}

/// The account has signed out. Without its connection the server takes it out of
/// its call and shows it offline. What it could see is forgotten here.
fn end() {
    close_line();
    crate::backend::idea_chat::device::forget();
    drop_state();
    reactors().lock().unwrap_or_else(|p| p.into_inner()).clear();
}

/// Delay before the next attempt, given `failures` failed attempts so far:
/// 1, 2, 4, 8, 16 s, capped at 30 s. A connection that stayed open at least
/// `RECONNECT_RESET_SECS` counts as healthy, so the count resets to 0 and the
/// next delay is 1 s.
fn backoff_secs(failures: u32) -> u64 {
    (1u64 << failures.min(20)).min(30)
}

const RECONNECT_RESET_SECS: u64 = 10;

/// Why one attempt ended: `Stopped` when the scope is gone for good,
/// `Retry(failures)` when the socket dropped while the scope still lives.
enum Why {
    Stopped,
    Retry(u32),
}

/// Arm the next attempt `backoff_secs(failures)` later: a detached one-shot,
/// because a dropped `after_ms` handle cancels. `status` shows `Connecting`
/// while retrying, and the chain ends when the scope goes.
fn retry(incoming: Signal<Option<WsServerMsg>>, status: Signal<SocketStatus>, sender: Signal<Option<SocketSender<Up>>>, alive: ScopeAlive, failures: u32) {
    runtime_core::after_ms_detached((backoff_secs(failures) * 1000) as i32, move || {
        if !alive.get() {
            return;
        }
        status.set_always(SocketStatus::Connecting);
        driver::spawn_detached(async move {
            match run_once(failures + 1, incoming, status, sender, alive.clone()).await {
                Why::Stopped => {}
                Why::Retry(next) => retry(incoming, status, sender, alive, next),
            }
        });
    });
}

thread_local! {
    /// The connection that was opened last, for [`close_line`].
    static LINE: std::cell::RefCell<Option<SocketSender<Up>>> = const { std::cell::RefCell::new(None) };
}

fn close_line() {
    if let Some(line) = LINE.take() {
        line.close();
    }
}

/// Close the live connection, so that the next one asks for a new ticket. The
/// server lets an open connection be after its session has ended, so a call that
/// was turned away is the first to know; a refused ticket leads to the login
/// screen. A call that was only sent with the old session while a new password
/// brought a new one gets a ticket, and the app goes on.
pub(super) fn ask_again() {
    close_line();
}

/// Whether the server refused with "signed out": the answer arrives as a refusal at HTTP 200 (decoded to its message) or, from the
/// session guard in front of the verbs, as a bare 401.
pub(super) fn is_signed_out(e: &ServerError) -> bool {
    match e {
        ServerError::Server { status: 401, .. } => true,
        ServerError::Failed(message) => message == crate::backend::idea_chat::model::SIGNED_OUT_MESSAGE,
        _ => false,
    }
}

/// The WebSocket origin for an HTTP origin: `https://` becomes `wss://`, `http://` becomes `ws://`. A browser accepts an http(s)
/// URL for a WebSocket and upgrades it itself; the native client (tungstenite) does not, so the live socket never opened in the
/// Android app and the server list stayed empty.
fn ws_url(origin: &str) -> String {
    if let Some(rest) = origin.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = origin.strip_prefix("http://") {
        format!("ws://{rest}")
    } else {
        origin.to_string()
    }
}

/// The `Error` frame reason that says the session was refused (not a send that failed).
pub(crate) const SIGNED_OUT: &str = "signed_out";

/// One connection: ticket, open, then the receive loop as before, until the
/// socket closes, errors, or the scope goes; returns why it ended. A reconnect
/// re-reads the world for free: the server answers every new connection with a
/// fresh `Down::Snapshot`, which the loop already delivers.
async fn run_once(failures: u32, incoming: Signal<Option<WsServerMsg>>, status: Signal<SocketStatus>, sender: Signal<Option<SocketSender<Up>>>, alive: ScopeAlive) -> Why {
    if !alive.get() {
        return Why::Stopped;
    }
    status.set_always(SocketStatus::Connecting);
    let ticket = match ticket().await {
        _ if !alive.get() => return Why::Stopped,
        Err(e) => {
            status.set_always(SocketStatus::Error);
            // A ticket the server refuses with 401 means this browser's session is over (ended, or its password changed
            // elsewhere): retrying cannot help, so tell the shell once and stop; it returns to the login screen.
            if is_signed_out(&e) {
                incoming.set_always(Some(error_frame(SIGNED_OUT.to_string())));
                return Why::Stopped;
            }
            return Why::Retry(failures);
        }
        Ok(ticket) => ticket,
    };
    let mut ticket_args = Vec::new();
    ticket_args.push(client::arg(ticket));
    let url = ws_url(&client::origin()) + "/_srv/_ws/live?args=" + &client::args_hex(to_string(&ticket_args).unwrap_or_default());
    let mut sock = match Socket::<Down, Up>::connect(&url).await {
        Err(_) if !alive.get() => return Why::Stopped,
        Err(_) => {
            status.set_always(SocketStatus::Error);
            return Why::Retry(failures);
        }
        Ok(sock) => sock,
    };
    let tx = sock.sender();
    if !alive.get() {
        tx.close();
        return Why::Stopped;
    }
    sender.set_always(Some(tx.clone()));
    LINE.set(Some(tx.clone()));
    status.set_always(SocketStatus::Open);
    let opened = runtime_shared::time::epoch_millis() as u64;
    // Scheduled, not called inline: the status write is staged by this
    // poll and commits after it returns, so a tick run in the same poll
    // would still read `Connecting` and stop. A detached timer runs after
    // the flush, and each tick re-arms itself until the status leaves Open.
    runtime_core::after_ms_detached(0, {
        let keepalive_alive = alive.clone();
        move || keepalive_tick(tx, status, keepalive_alive, opened)
    });
    while let Some(res) = sock.recv().await {
        if !alive.get() {
            return Why::Stopped;
        }
        match res {
            Err(_) => {
                status.set_always(SocketStatus::Error);
                return Why::Retry(failures);
            }
            Ok(frame) => {
                match frame {
                    Down::Snapshot { seq, state } => {
                        take_snapshot(state.clone(), seq);
                        // At once, so that a change of status right after the snapshot lands on top of it.
                        incoming.set_always(Some(who_is_online(&state)));
                        // The screens watch ONE signal, and setting it twice in the same instant leaves only the
                        // last value for them to read: a new server's settings frame (which puts its tile in the
                        // rail and its name in the header) was overwritten by its roles frame. Spread the frames
                        // out so each one is seen.
                        deliver_spaced(incoming, frames_for_world(&state));
                    }
                    Down::Event { seq, event } => {
                        // A channel removed: the fold drops its row from the
                        // state, so what it was has to be read BEFORE the fold
                        // — the channel event itself names only the channel.
                        let removed = match &event {
                            Event::ChannelRemoved { channel } => {
                                state().lock().unwrap_or_else(move |p| p.into_inner()).channels.get(channel).cloned()
                            }
                            _ => None,
                        };
                        if fold(event.clone(), seq) {
                            for frame in frames_for(event.clone()).iter() {
                                incoming.set_always(Some(frame.clone()));
                            }
                            if let Some(channel) = removed {
                                incoming.set_always(Some(channel_changed(channel)));
                            }
                        }
                        // A gap dropped the world, and the server only sends a
                        // fresh snapshot on a new connection: leave the loop so
                        // the retry loop reconnects and gets one.
                        if take_gap() {
                            return Why::Retry(0);
                        }
                    }
                    // The server closes the connection after this. The next one
                    // asks for a ticket, which says so if the session is over.
                    Down::Refused { .. } => {}
                    Down::Pong => {}
                }
            }
        }
    }
    // The receive loop ended: the socket closed while the scope lives, so the
    // proxy (or a network drop) cut it and a fresh connection must be made.
    if opened + RECONNECT_RESET_SECS * 1000 <= runtime_shared::time::epoch_millis() as u64 {
        return Why::Retry(0);
    }
    Why::Retry(failures)
}

/// `POST /_srv/live_ticket` with this browser's device id when it has one,
/// else `[null]` (the optional device id): a signed one-connection ticket
/// good for a minute, validated server-side before any frame is exchanged.
/// The device is (re-)registered on every connect, so a reload that lands on
/// the same account names the same device; a failed registration leaves the
/// ticket device-less, exactly as before.
async fn ticket() -> Result<String, ServerError> {
    let device = crate::backend::idea_chat::device::register().await;
    let arg = match device {
        Some(id) => client::arg(id),
        None => serde_json::Value::Null,
    };
    client::call_as::<String>("live_ticket", vec![arg]).await
}

#[cfg(test)]
mod tests {
    use super::*;

    // fold() and take_gap() touch process-wide state (the cursor, the world,
    // the gap flag); the tests that fold run one at a time so they cannot
    // interleave on it.
    static FOLD_TESTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn fold_tests() -> std::sync::MutexGuard<'static, ()> {
        FOLD_TESTS.lock().unwrap_or_else(|p| p.into_inner())
    }

    #[test]
    fn the_keepalive_ping_is_due_after_the_interval_and_not_before() {
        assert_eq!(KEEPALIVE_SECS, 25);
        assert_eq!(keepalive_due(24_999), false);
        assert_eq!(keepalive_due(25_000), true);
        assert_eq!(keepalive_due(100_000), true);
    }

    #[test]
    fn the_reconnect_backoff_doubles_and_caps_at_thirty() {
        assert_eq!(backoff_secs(0), 1);
        assert_eq!(backoff_secs(1), 2);
        assert_eq!(backoff_secs(2), 4);
        assert_eq!(backoff_secs(3), 8);
        assert_eq!(backoff_secs(4), 16);
        assert_eq!(backoff_secs(5), 30);
        assert_eq!(backoff_secs(20), 30);
    }
    use chat_model::{Id, User, Message, Presence, MessageKind, Relation, Me, Status};
    use chat_model::live::{Event, State};
    use chat_model::{Channel, ChannelKind, Role, Space, Member};

    fn uid(n: u128) -> Id {
        Id::from_u128(n)
    }

    #[test]
    fn a_snapshot_tells_the_screens_which_spaces_the_new_world_holds() {
        // idea-chat answers a new or joined space with a fresh snapshot, not a
        // space event; without a frame the server list never re-reads the state.
        let empty = State::default();
        assert_eq!(frames_for_world(&empty).len(), 0);

        let mut world = State::default();
        world.space_order = vec![uid(1), uid(2)];
        let frames = frames_for_world(&world);
        assert_eq!(frames.len(), 4);
        let mut settings: Vec<i64> = Vec::new();
        let mut roles: Vec<i64> = Vec::new();
        for frame in frames.iter() {
            match frame {
                WsServerMsg::ServerSettingsChanged { server_id, .. } => settings.push(*server_id),
                WsServerMsg::RolesChanged { server_id, .. } => roles.push(*server_id),
                _ => panic!("a space in a snapshot answers a settings and a roles frame"),
            }
        }
        assert_eq!(settings, vec![see(uid(1)), see(uid(2))]);
        assert_eq!(roles, vec![see(uid(1)), see(uid(2))]);
    }

    #[test]
    fn a_new_connection_learns_who_is_around() {
        let mut world = State::default();
        for (n, handle) in [(1, "me"), (2, "busy_bo"), (3, "away_al")] {
            world.users.insert(uid(n), person(n, handle));
        }
        world.me = Some(Me { user: person(1, "me"), email: String::new(), status: Status { presence: Presence::Online, text: None } });
        world.presence.insert(uid(2), Status { presence: Presence::Busy, text: None });
        match who_is_online(&world) {
            WsServerMsg::WhoIsOnline { people, .. } => {
                assert_eq!(people, vec![(see(uid(1)), "online".to_string()), (see(uid(2)), "dnd".to_string())]);
            }
            other => panic!("wrong frame for who is around: {:?}", other),
        }
    }

    #[test]
    fn a_message_created_event_lands_as_one_message_frame() {
        // Recorded `MessageCreated` JSON from the wire study: the reducer
        // turns it into the `WsServerMsg::Message` the UI's frame watcher
        // listens to, with history-page rows marked `new: false`.
        let created = Event::MessageCreated {
            message: Message {
                id: uid(100),
                channel: uid(10),
                author: uid(7),
                kind: MessageKind::Text,
                body: "hello there".to_string(),
                attachments: Vec::new(),
                reply_to: None,
                reactions: Vec::new(),
                thread: None,
                mentions: Vec::new(),
                mentions_everyone: false,
                mention_roles: Vec::new(),
                sticker: None,
                at: 1_700_000_000_000,
                edited_at: None,
            }
        };
        let frames = frames_for(created);
        assert_eq!(frames.len(), 1);
        match frames.get(0) {
            Some(WsServerMsg::Message { message_id, content, new, .. }) => {
                assert_eq!(*content == "hello there".to_string(), true);
                assert_eq!(*new, true);
                let _ = message_id;
            },
            Some(other) => {
                let _ = other;
                panic!("a MessageCreated event answered the wrong frame");
            },
            None => panic!("no frame for a MessageCreated event"),
        }
    }

    #[test]
    fn a_role_mention_names_itself_and_counts_its_holders() {
        // The server stored a mention of the `Helpers` role as `<%uuid>` plus
        // mention_roles; for the viewer it lands like a direct mention: the
        // readable body names the role and the mention list holds its holders
        // (never the author), so the row highlights and the badge counts it.
        let helper = uid(9);
        let mut world = State::default();
        world.spaces.insert(uid(3), Space {
            id: uid(3),
            name: "Alpha".to_string(),
            icon: None,
            owner: uid(7),
            emoji: std::collections::BTreeMap::new(),
            stickers: std::collections::BTreeMap::new(),
            members: {
                let mut members: std::collections::BTreeMap<Id, Member> = std::collections::BTreeMap::new();
                members.insert(uid(7), Member { roles: Vec::new(), joined_at: 0 });
                members.insert(uid(8), Member { roles: vec!(helper), joined_at: 0 });
                members
            },
            roles: {
                let mut roles: std::collections::BTreeMap<Id, Role> = std::collections::BTreeMap::new();
                roles.insert(helper, Role {
                    id: helper,
                    name: "Helpers".to_string(),
                    permissions: 0,
                    position: 0,
                    colour: None,
                    mentionable: true, hoist: false,
                });
                roles
            },
            everyone: 0,
            categories: Vec::new(),
            created_at: 0,
        });
        world.channels.insert(uid(10), Channel {
            id: uid(10),
            kind: ChannelKind::Text,
            space: Some(uid(3)),
            name: "general".to_string(),
            topic: "".to_string(),
            category: None,
            position: 0,
            parent: None,
            starter: None,
            view: 0,
            post: 0,
            members: Vec::new(),
            archived: false,
            overwrites: std::collections::BTreeMap::new(),
            last_message: None,
            message_count: 0,
            created_by: uid(7),
            created_at: 0,
        });
        let mut message = Message {
            id: uid(100),
            channel: uid(10),
            author: uid(7),
            kind: MessageKind::Text,
            body: format!("ping <%{}>", uuid_to_string(helper)),
            attachments: Vec::new(),
            reply_to: None,
            reactions: Vec::new(),
            thread: None,
            mentions: Vec::new(),
            mentions_everyone: false,
            mention_roles: vec!(helper),
            sticker: None,
            at: 1_700_000_000_000,
            edited_at: None,
        };
        assert_eq!(readable_body(&message.body, &world), "ping @Helpers".to_string());
        let holders = mentioned_ids(&message, &world);
        assert_eq!(holders, vec!(see(uid(8))));
        // A deleted role keeps its plain token in the body, like chat-model's
        // rule, and names no holders.
        let gone = uid(99);
        message.mention_roles = vec!(gone);
        message.body = format!("ping <%{}>", uuid_to_string(gone));
        assert_eq!(readable_body(&message.body, &world), message.body);
        assert_eq!(mentioned_ids(&message, &world).len(), 0);
    }

    #[test]
    fn an_edit_carries_the_fresh_body_and_edited_at() {
        let edited = Event::MessageEdited {
            message: Message {
                id: uid(100),
                channel: uid(10),
                author: uid(7),
                kind: MessageKind::Text,
                body: "hello *there*".to_string(),
                attachments: Vec::new(),
                reply_to: None,
                reactions: Vec::new(),
                thread: None,
                mentions: Vec::new(),
                mentions_everyone: false,
                mention_roles: Vec::new(),
                sticker: None,
                at: 1_700_000_000_000,
                edited_at: Some(1_700_000_005_000),
            }
        };
        let frames = frames_for(edited);
        match frames.get(0) {
            Some(WsServerMsg::MessageEdited { content, edited_at, .. }) => {
                assert_eq!(*content == "hello *there*".to_string(), true);
                assert_eq!(*edited_at, 1_700_000_005_000);
            },
            Some(other) => {
                let _ = other;
                panic!("wrong frame for an edit");
            },
            None => panic!("no frame for an edit"),
        }
    }

    #[test]
    fn typing_and_presence_events_answer_the_ui_frames() {
        // PresenceChanged carries chat-model's Busy; the UI word is RWND's
        // "dnd" (the presence policy — chat-model has no Invisible, so
        // invisible rides offline where the status is set).
        let typed = Event::Typing { channel: uid(10), user: uid(7) };
        let frames = frames_for(typed.clone());
        assert_eq!(frames.len(), 1);
        let frame = frames.get(0);
        match frame {
            Some(WsServerMsg::Typing { channel_id, user_id, .. }) => {
                let _ = channel_id;
                let _ = user_id;
            },
            Some(other) => {
                let _ = other;
                panic!("wrong frame for typing");
            },
            None => panic!("no frame for typing"),
        }
        assert_eq!(presence_word(Presence::Busy), "dnd".to_string());
        assert_eq!(presence_word(Presence::Offline), "offline".to_string());
    }

    #[test]
    fn relation_events_word_themselves_in_the_rwnd_vocab() {
        let changed = Event::RelationChanged {
            user: User { id: uid(7), handle: "al".to_string(), display_name: "Al".to_string(), avatar: None, bio: "".to_string() , avatar_decoration: None, profile_effect: None, profile_banner: None},
            relation: Some(Relation::Friend),
        };
        let frames = frames_for(changed);
        assert_eq!(frames.len(), 1);
        match frames.get(0) {
            Some(WsServerMsg::FriendChanged { action, .. }) => assert_eq!(*action == "friends".to_string(), true),
            Some(other) => {
                let _ = other;
                panic!("wrong frame for a relation change");
            },
            None => panic!("no frame for a relation change"),
        }
    }

    #[test]
    fn profile_frame_carries_the_users_decoration() {
        // The decoration the server holds on the user lands in the frame
        // everyone else's client reads; a user without one answers None.
        let decorated = User { id: uid(7), handle: "al".to_string(), display_name: "Al".to_string(), avatar: None, bio: "".to_string(), avatar_decoration: Some("halo".to_string()), profile_effect: None, profile_banner: None };
        match profile_frame(decorated) {
            WsServerMsg::ProfileChanged { avatar_decoration, .. } => assert_eq!(avatar_decoration, Some("halo".to_string())),
            other => panic!("wrong frame from profile_frame: {:?}", other),
        }
        let plain = User { id: uid(8), handle: "bo".to_string(), display_name: "Bo".to_string(), avatar: None, bio: "".to_string(), avatar_decoration: None, profile_effect: None, profile_banner: None };
        match profile_frame(plain) {
            WsServerMsg::ProfileChanged { avatar_decoration, .. } => assert_eq!(avatar_decoration, None),
            other => panic!("wrong frame from profile_frame: {:?}", other),
        }
    }

    #[test]
    fn a_read_event_names_its_channel() {
        // `mark_read`'s fact lands in the reducer (unread counts read it); the
        // frame tells the marks to look again.
        let frames = frames_for(Event::Read { channel: uid(10), last_read: uid(100) });
        assert_eq!(frames.len(), 1);
        match &frames[0] {
            WsServerMsg::ChannelRead { channel_id, .. } => assert_eq!(*channel_id, see(uid(10))),
            other => panic!("wrong frame from a read event: {:?}", other),
        }
    }

    #[test]
    fn a_restated_space_answers_one_frame() {
        let space = Space {
            id: uid(20),
            name: "space".to_string(),
            icon: None,
            owner: uid(1),
            members: std::collections::BTreeMap::new(),
            roles: std::collections::BTreeMap::new(),
            everyone: 0,
            categories: Vec::new(),
            created_at: 0,
            emoji: std::collections::BTreeMap::new(),
            stickers: std::collections::BTreeMap::new(),
        };
        let users = vec![person(1, "nova"), person(2, "pixel")];
        let frames = frames_for(Event::SpaceUpserted { space, channels: Vec::new(), users });
        assert_eq!(frames.len(), 1);
        match &frames[0] {
            WsServerMsg::ServerSettingsChanged { server_id, .. } => assert_eq!(*server_id, see(uid(20))),
            other => panic!("wrong frame from a restated space: {:?}", other),
        }
    }

    #[test]
    fn another_owner_answers_one_roles_frame() {
        let frames = frames_for(Event::OwnerChanged { space: uid(20), owner: uid(2) });
        assert_eq!(frames.len(), 1);
        match &frames[0] {
            WsServerMsg::RolesChanged { server_id, .. } => assert_eq!(*server_id, see(uid(20))),
            other => panic!("wrong frame from another owner: {:?}", other),
        }
    }

    #[test]
    fn changed_notification_settings_answer_one_frame() {
        let frames = frames_for(Event::NotificationSettingsChanged { settings: Vec::new() });
        assert_eq!(frames.len(), 1);
        assert!(matches!(frames[0], WsServerMsg::NotificationSettingsChanged { .. }), "{:?}", frames[0]);
    }

    /// Someone the way the server describes them: a picture, a display name and a decoration.
    fn person(n: u128, handle: &str) -> User {
        User {
            id: uid(n),
            handle: handle.to_string(),
            display_name: format!("The {handle}"),
            avatar: Some(format!("/f/{handle}/one")),
            bio: String::new(),
            avatar_decoration: Some("halo".to_string()),
            profile_effect: None,
            profile_banner: None,
        }
    }

    #[test]
    fn everyone_in_a_snapshot_is_known_by_picture_name_and_decoration() {
        let _one_at_a_time = fold_tests();
        let mut world = State::default();
        for (n, handle) in [(71, "snap_ann"), (72, "snap_ben")] {
            world.users.insert(uid(n), person(n, handle));
        }
        take_snapshot(world, 0);
        for handle in ["snap_ann", "snap_ben"] {
            assert_eq!(crate::auth::avatar_for(handle), Some(format!("/f/{handle}/one")));
            assert_eq!(crate::auth::avatar_decoration_for(handle), Some("halo".to_string()));
            assert_eq!(crate::auth::shown_name(handle), format!("The {handle}"));
        }
        drop_state();
    }

    #[test]
    fn a_profile_change_is_known_as_soon_as_it_folds() {
        let _one_at_a_time = fold_tests();
        take_snapshot(State::default(), 0);
        let mut changed = person(73, "fold_cat");
        assert!(fold(Event::UserUpdated { user: changed.clone() }, 1));
        assert_eq!(crate::auth::avatar_for("fold_cat"), Some("/f/fold_cat/one".to_string()));
        // A new picture replaces the old one; taking the decoration off and going by the handle again clear theirs.
        changed.avatar = Some("/f/fold_cat/two".to_string());
        changed.avatar_decoration = None;
        changed.display_name = "fold_cat".to_string();
        assert!(fold(Event::UserUpdated { user: changed }, 2));
        assert_eq!(crate::auth::avatar_for("fold_cat"), Some("/f/fold_cat/two".to_string()));
        assert_eq!(crate::auth::avatar_decoration_for("fold_cat"), None);
        assert_eq!(crate::auth::shown_name("fold_cat"), "fold_cat");
        // Someone who arrives with a friend request, or by joining, is known too.
        assert!(fold(Event::RelationChanged { user: person(74, "fold_dee"), relation: Some(Relation::Incoming) }, 3));
        assert_eq!(crate::auth::avatar_for("fold_dee"), Some("/f/fold_dee/one".to_string()));
        assert!(fold(Event::MemberJoined { space: uid(3), user: person(75, "fold_eli"), member: Member { roles: Vec::new(), joined_at: 0 } }, 4));
        assert_eq!(crate::auth::avatar_for("fold_eli"), Some("/f/fold_eli/one".to_string()));
        drop_state();
    }

    #[test]
    fn a_message_author_carries_their_avatar_and_decoration() {
        let mut world = State::default();
        world.users.insert(uid(7), User { id: uid(7), handle: "al".to_string(), display_name: "Al".to_string(), avatar: Some("/media/al.png".to_string()), bio: "".to_string(), avatar_decoration: Some("halo".to_string()), profile_effect: None, profile_banner: None });
        world.users.insert(uid(8), User { id: uid(8), handle: "bo".to_string(), display_name: "Bo".to_string(), avatar: None, bio: "".to_string(), avatar_decoration: None, profile_effect: None, profile_banner: None });
        assert_eq!(author_of(&world, uid(7)), ("al".to_string(), Some("/media/al.png".to_string()), Some("halo".to_string())));
        // Someone with no picture and no decoration stays without.
        assert_eq!(author_of(&world, uid(8)), ("bo".to_string(), None, None));
        // An author the state does not know goes by their id, and shows as somebody who left.
        let (name, avatar, decoration) = author_of(&world, uid(9));
        assert_eq!(name, uuid_to_string(uid(9)));
        assert_eq!(crate::auth::shown_name(&name), FORMER_MEMBER);
        assert_eq!((avatar, decoration), (None, None));
    }

    #[test]
    fn a_voice_roster_frame_names_the_callers_in_join_order() {
        // Two people in one channel: the frame carries both, ordered by when
        // they joined, with each one's flags copied and name/avatar read from
        // the state's users. A channel nobody is in answers an empty list,
        // and a caller the state has no user record for is named by their id.
        let mut world = State::default();
        world.users.insert(uid(7), User { id: uid(7), handle: "al".to_string(), display_name: "Al".to_string(), avatar: None, bio: "".to_string(), avatar_decoration: None, profile_effect: None, profile_banner: None });
        world.users.insert(uid(8), User { id: uid(8), handle: "bo".to_string(), display_name: "Bo".to_string(), avatar: Some("/media/bo.png".to_string()), bio: "".to_string(), avatar_decoration: None, profile_effect: None, profile_banner: None });
        world.voice.insert(uid(10), std::collections::BTreeMap::from([
            (uid(8), chat_model::VoiceState { user: uid(8), channel: uid(10), muted: false, deafened: true, camera: false, screen: true, joined_at: 2000 }),
            (uid(7), chat_model::VoiceState { user: uid(7), channel: uid(10), muted: true, deafened: false, camera: true, screen: false, joined_at: 1000 }),
        ]));
        let frame = voice_roster_of(&world, uid(10));
        match frame {
            WsServerMsg::VoiceRoster { channel_id, entries, seq } => {
                assert_eq!(channel_id, see(uid(10)));
                assert_eq!(seq, 0);
                assert_eq!(entries.len(), 2);
                assert_eq!(entries[0].user_id, see(uid(7)));
                assert_eq!(entries[0].username, "al".to_string());
                assert_eq!(entries[0].muted, true);
                assert_eq!(entries[0].camera, true);
                assert_eq!(entries[1].user_id, see(uid(8)));
                assert_eq!(entries[1].username, "bo".to_string());
                assert_eq!(entries[1].avatar_url, Some("/media/bo.png".to_string()));
                assert_eq!(entries[1].deafened, true);
                assert_eq!(entries[1].screen_share, true);
            },
            other => panic!("wrong frame from voice_roster_of: {:?}", other),
        }
        let all = rosters_of(&world);
        assert_eq!((all.len(), all[&see(uid(10))].len()), (1, 2));

        let empty = State::default();
        match voice_roster_of(&empty, uid(10)) {
            WsServerMsg::VoiceRoster { entries, .. } => assert_eq!(entries.len(), 0),
            other => panic!("an empty call answered a wrong frame: {:?}", other),
        }

        // A caller with no user record keeps their row, named by their id:
        // the roster shows who is in the call even when the reducer holds no
        // profile for them.
        let mut orphan = State::default();
        orphan.voice.insert(uid(10), std::collections::BTreeMap::from([
            (uid(9), chat_model::VoiceState { user: uid(9), channel: uid(10), muted: false, deafened: false, camera: false, screen: false, joined_at: 1000 }),
        ]));
        match voice_roster_of(&orphan, uid(10)) {
            WsServerMsg::VoiceRoster { entries, .. } => {
                assert_eq!(entries.len(), 1);
                assert_eq!(entries[0].username, see(uid(9)).to_string());
                assert_eq!(entries[0].avatar_url, None);
            },
            other => panic!("an orphan caller answered a wrong frame: {:?}", other),
        }
    }

    #[test]
    fn the_cursor_ignores_a_duplicate_and_drops_on_a_gap() {
        let _held = fold_tests();
        // Per-connection seqs: apply 1,2; the replayed 2 is a Duplicate;
        // 5 after 2 is a Gap, which drops the state until a fresh snapshot.
        let mut world = State::default();
        take_snapshot(world.clone(), 0);
        let mut applied = 0;
        if fold(Event::Typing { channel: uid(10), user: uid(7) }, 1) {
            applied += 1;
        }
        if fold(Event::Typing { channel: uid(10), user: uid(7) }, 2) {
            applied += 1;
        }
        assert_eq!(applied, 2);
        // The overlap from a resnapshot at seq 2 replays the event and is
        // ignored; a jump to 5 throws the world.
        assert_eq!(fold(Event::Typing { channel: uid(10), user: uid(7) }, 2), false);
        assert_eq!(fold(Event::Typing { channel: uid(10), user: uid(7) }, 5), false);
        world = snapshot();
        assert_eq!(world, State::default());
    }

    #[test]
    fn a_gap_flags_one_reconnect() {
        // A gap drops the world, and the server only sends a fresh snapshot on
        // a new connection: the receive loop leaves so the retry loop
        // reconnects. The flag is set by the gap and taken exactly once.
        let _held = fold_tests();
        let _ = take_gap();
        take_snapshot(State::default(), 0);
        assert_eq!(fold(Event::Typing { channel: uid(10), user: uid(7) }, 5), false);
        assert_eq!(take_gap(), true);
        assert_eq!(take_gap(), false);
    }

    #[test]
    fn a_duplicate_or_in_order_event_flags_nothing() {
        // A replayed seq and an in-order seq are healthy traffic; neither may
        // flag a reconnect, or the client would drop a working socket.
        let _held = fold_tests();
        let _ = take_gap();
        take_snapshot(State::default(), 0);
        assert_eq!(fold(Event::Typing { channel: uid(10), user: uid(7) }, 1), true);
        assert_eq!(fold(Event::Typing { channel: uid(10), user: uid(7) }, 1), false);
        assert_eq!(fold(Event::Typing { channel: uid(10), user: uid(7) }, 2), true);
        assert_eq!(take_gap(), false);
    }

    #[test]
    fn a_channel_that_a_known_world_lacks_is_gone() {
        let mut world = State::default();
        assert_eq!(is_gone(&world, uid(10)), false, "nothing is known yet");
        world.me = Some(Me { user: person(1, "me"), email: String::new(), status: Status { presence: Presence::Online, text: None } });
        assert_eq!(is_gone(&world, uid(10)), true);
        world.channels.insert(uid(10), channel(10, ChannelKind::Voice, Some(uid(1))));
        assert_eq!(is_gone(&world, uid(10)), false);
    }

    #[test]
    fn history_paging_tags_the_window_with_the_wire_id() {
        // `history(channel, Window::Before{id})`: the selector serde'd the
        // chat-api way (tag `at`), the id as a UUID string.
        let before = Window::before(uid(42));
        let held = serde_json::to_string(&client::arg(before)).unwrap_or_default();
        assert_eq!(held.contains("\"before\""), true);
        assert_eq!(held.contains("00000000-0000-0000-0000-00000000002a"), true);
    }

    #[test]
    fn a_status_choice_lands_as_the_viewers_frame() {
        let updated = Event::MeUpdated {
            me: Me {
                user: User { id: uid(7), handle: "al".to_string(), display_name: "Al".to_string(), avatar: None, bio: "".to_string() , avatar_decoration: None, profile_effect: None, profile_banner: None},
                email: "al@example.com".to_string(),
                status: Status { presence: Presence::Idle, text: None },
            }
        };
        match frames_for(updated).get(0) {
            Some(WsServerMsg::StatusChoice { status, .. }) => assert_eq!(*status == "idle".to_string(), true),
            Some(other) => {
                let _ = other;
                panic!("wrong frame for a status choice");
            },
            None => panic!("no frame for a status choice"),
        }
    }

    // --- the codec round-trips: frames in the wire format, through serde and
    // the live-event translation, as the live connection sees them -----------
    //
    // Note the tags: the `Down` frame is tagged "t", but the event inside it
    // is tagged "e" (chat-model fixes this; the wire study's §2 example
    // printed "t" for the inner event — the source wins and the doc is fixed).
    // `MessageKind` carries its own "k" tag; `Presence` is a plain string.

    #[test]
    fn a_send_frame_survives_the_codec_and_lands_as_a_message_row() {
        // `Down::Event` of a `MessageCreated` — the recorded wire JSON for a
        // `send`'s fact, exactly as idea_state/chat-model's serde shapes it.
        let held = r#"{"t":"event","seq":3,"event":{"e":"message_created","message":{"id":"00000000-0000-0000-0000-000000000064","channel":"00000000-0000-0000-0000-00000000000a","author":"00000000-0000-0000-0000-000000000007","kind":{"k":"text"},"body":"hello there","attachments":[],"reply_to":null,"reactions":[],"thread":null,"mentions":[],"mentions_everyone":false,"at":1700000000000,"edited_at":null}}}"#;
        let frame = serde_json::from_str::<Down>(held);
        match frame {
            Err(e) => panic!("the frame wire shape moved: {e:?}"),
            Ok(frame) => {
                // re-encode and decode back: the codec round-trips
                let again = serde_json::to_string(&frame).unwrap_or_default();
                match serde_json::from_str::<Down>(again.as_str()) {
                    Err(e) => panic!("re-encode failed: {e:?}"),
                    Ok(back) => assert_eq!(back == frame, true),
                }
                match frame {
                    Down::Event { seq, event } => {
                        assert_eq!(seq, 3);
                        let frames = frames_for(event.clone());
                        assert_eq!(frames.len(), 1);
                        match frames.get(0) {
                            Some(WsServerMsg::Message { content, new, .. }) => {
                                assert_eq!(*content == "hello there".to_string(), true);
                                assert_eq!(*new, true);
                            },
                            _ => panic!("a MessageCreated frame answered the wrong UI frame"),
                        }
                    },
                    _ => panic!("the recorded wire frame was not an event"),
                }
            },
        }
    }

    fn channel(id: u128, kind: ChannelKind, space: Option<Id>) -> Channel {
        Channel {
            id: uid(id),
            kind,
            space,
            name: String::new(),
            topic: String::new(),
            category: None,
            position: 0,
            parent: None,
            starter: None,
            view: 0,
            post: 0,
            members: Vec::new(),
            archived: false,
            overwrites: std::collections::BTreeMap::new(),
            last_message: None,
            message_count: 0,
            created_by: uid(7),
            created_at: 0,
        }
    }

    #[test]
    fn a_message_in_a_direct_conversation_answers_the_dm_screens_frame() {
        let message = |channel: u128| Message {
            id: uid(100), channel: uid(channel), author: uid(7),
            kind: MessageKind::Text, body: "hello there".to_string(),
            attachments: Vec::new(), reply_to: None, reactions: Vec::new(),
            thread: None, mentions: Vec::new(), mentions_everyone: false, sticker: None,
            mention_roles: Vec::new(),
            at: 1_700_000_000_000, edited_at: None,
        };
        let mut world = State::default();
        world.channels.insert(uid(10), channel(10, ChannelKind::Text, Some(uid(1))));
        world.channels.insert(uid(11), channel(11, ChannelKind::Direct, None));
        match message_arrived(message(11), &world) {
            WsServerMsg::DmMessage { dm_id, author_id, content, .. } => {
                assert_eq!((dm_id, author_id, content.as_str()), (see(uid(11)), see(uid(7)), "hello there"));
            }
            _ => panic!("a direct message answered a channel's frame"),
        }
        assert!(matches!(message_arrived(message(10), &world), WsServerMsg::Message { new: true, .. }));
    }

    #[test]
    fn an_edit_and_a_delete_frame_round_trip_through_the_codec() {
        // `edit`'s fact answers `MessageEdited` (the fresh body and edited_at);
        // `delete`'s answers `MessageDeleted {channel, message}`.
        let edit = r#"{"t":"event","seq":4,"event":{"e":"message_edited","message":{"id":"00000000-0000-0000-0000-000000000064","channel":"00000000-0000-0000-0000-00000000000a","author":"00000000-0000-0000-0000-000000000007","kind":{"k":"text"},"body":"hello *there*","attachments":[],"reply_to":null,"reactions":[],"thread":null,"mentions":[],"mentions_everyone":false,"at":1700000000000,"edited_at":1700000005000}}}"#;
        let deleted = r#"{"t":"event","seq":5,"event":{"e":"message_deleted","channel":"00000000-0000-0000-0000-00000000000a","message":"00000000-0000-0000-0000-000000000064"}}"#;
        let texts: Vec<String> = vec![edit.to_string(), deleted.to_string()];
        for text in texts.iter() {
            let frame = serde_json::from_str::<Down>(text.as_str());
            match frame {
                Err(why) => panic!("the frame wire shape moved: {why:?}"),
                Ok(frame) => {
                    let again = serde_json::to_string(&frame).unwrap_or_default();
                    match serde_json::from_str::<Down>(again.as_str()) {
                        Err(e) => panic!("re-encode failed: {e:?}"),
                        Ok(back) => assert_eq!(back == frame, true),
                    }
                    match frame {
                        Down::Event { seq, event } => {
                            let frames = frames_for(event.clone());
                            assert_eq!(frames.len(), 1);
                            if seq == 4 {
                                match frames.get(0) {
                                    Some(WsServerMsg::MessageEdited { content, edited_at, .. }) => {
                                        assert_eq!(*content == "hello *there*".to_string(), true);
                                        assert_eq!(*edited_at, 1_700_000_005_000);
                                    },
                                    _ => panic!("an edit answered a wrong UI frame"),
                                }
                            }
                            if seq == 5 {
                                match frames.get(0) {
                                    Some(WsServerMsg::MessageDeleted { .. }) => {},
                                    _ => panic!("a delete answered a wrong UI frame"),
                                }
                            }
                        },
                        _ => panic!("recorded wires were not events"),
                    }
                },
            }
        }
    }

    #[test]
    fn a_history_page_round_trips_through_the_codec() {
        // The `history` RPC's answer is a chat_model::Page — messages oldest
        // first with the older/present flags; its rows arrive as `new: false`.
        let page = Page {
            messages: vec![
                Message {
                    id: uid(100), channel: uid(10), author: uid(7),
                    kind: MessageKind::Text, body: "one".to_string(),
                    attachments: Vec::new(), reply_to: None, reactions: Vec::new(),
                    thread: None, mentions: Vec::new(), mentions_everyone: false, sticker: None,
                    mention_roles: Vec::new(),
                    at: 1_700_000_000_000, edited_at: None,
                },
                Message {
                    id: uid(101), channel: uid(10), author: uid(8),
                    kind: MessageKind::Text, body: "two".to_string(),
                    attachments: Vec::new(), reply_to: None, reactions: Vec::new(),
                    thread: None, mentions: Vec::new(), mentions_everyone: false, sticker: None,
                    mention_roles: Vec::new(),
                    at: 1_700_000_001_000, edited_at: None,
                },
            ],
            older: true,
            present: false,
        };
        let held = serde_json::to_string(&page).unwrap_or_default();
        let back = serde_json::from_str::<Page>(held.as_str());
        match back {
            Err(why) => panic!("the page wire shape moved: {why:?}"),
            Ok(restored) => {
                assert_eq!(restored, page);
                let frames: Vec<WsServerMsg> = restored.messages.iter().map(move |m| message_row(m.clone(), false)).collect();
                assert_eq!(frames.len(), 2);
                match frames.get(0) {
                    Some(WsServerMsg::Message { new, .. }) => assert_eq!(*new, false),
                    _ => panic!("a history row answered a wrong UI frame"),
                }
            },
        }
    }

    #[test]
    fn a_read_frame_folds_to_an_unread_count_of_zero() {
        // `mark_read`'s fact on the wire, folded into a small world that has
        // one channel sitting on one unread message: after the fold the badge
        // is zero, and one frame says where to look (the state holds the count).
        let mut world = State::default();
        world.channels.insert(uid(10), Channel {
            id: uid(10),
            kind: ChannelKind::Text,
            space: Some(uid(1)),
            name: "general".to_string(),
            topic: "".to_string(),
            category: None,
            position: 0,
            parent: None,
            starter: None,
            view: 0,
            post: 0,
            members: Vec::new(),
            archived: false,
            overwrites: std::collections::BTreeMap::new(),
            last_message: Some(uid(100)),
            message_count: 1,
            created_by: uid(2),
            created_at: 0,
        });
        let read = r#"{"t":"event","seq":6,"event":{"e":"read","channel":"00000000-0000-0000-0000-00000000000a","last_read":"00000000-0000-0000-0000-000000000064"}}"#;
        let frame = serde_json::from_str::<Down>(read);
        match frame {
            Err(why) => panic!("the read frame shape moved: {why:?}"),
            Ok(frame) => {
                match frame {
                    Down::Event { seq, event } => {
                        assert_eq!(seq, 6);
                        assert_eq!(frames_for(event.clone()).len(), 1);
                        world.apply(&event);
                        let counts = crate::backend::idea_chat::impl_messages::unread_of(world.clone(), uid(1));
                        assert_eq!(counts.len(), 1);
                        match counts.get(0) {
                            Some(row) => assert_eq!(row.count, 0),
                            None => panic!("no unread row for the read channel"),
                        }
                    },
                    _ => panic!("recorded read frame was not an event"),
                }
            },
        }
    }

    #[test]
    fn a_presence_round_trip_lands_both_ways() {
        // Viewer side: `set_status`'s fresh `Me` event answers a StatusChoice;
        // witness side: `PresenceChanged` answers a Presence frame.
        let me_json = r#"{"t":"event","seq":7,"event":{"e":"me_updated","me":{"user":{"id":"00000000-0000-0000-0000-000000000007","handle":"al","display_name":"al","avatar":null,"bio":""},"email":"al","status":{"presence":"idle","text":null}}}}"#;
        let presence_json = r#"{"t":"event","seq":8,"event":{"e":"presence_changed","user":"00000000-0000-0000-0000-000000000008","status":{"presence":"busy","text":null}}}"#;
        let texts: Vec<(String, String)> = vec![
            (me_json.to_string(), "idle".to_string()),
            (presence_json.to_string(), "dnd".to_string()),
        ];
        for pair in texts.iter() {
            let text = pair.0.clone();
            let expect_word = pair.1.clone();
            let is_me = pair.0 == me_json;
            let frame = serde_json::from_str::<Down>(text.as_str());
            match frame {
                Err(why) => panic!("the presence frame shape moved: {why:?}"),
                Ok(frame) => {
                    let again = serde_json::to_string(&frame).unwrap_or_default();
                    match serde_json::from_str::<Down>(again.as_str()) {
                        Err(e) => panic!("re-encode failed: {e:?}"),
                        Ok(back) => assert_eq!(back == frame, true),
                    }
                    match frame {
                        Down::Event { seq, event } => {
                            assert_eq!(seq, if is_me { 7 } else { 8 });
                            let frames = frames_for(event.clone());
                            assert_eq!(frames.len(), 1);
                            match frames.get(0) {
                                Some(WsServerMsg::StatusChoice { status, .. }) => assert_eq!(*status == expect_word, true),
                                Some(WsServerMsg::Presence { status, .. }) => assert_eq!(*status == expect_word, true),
                                _ => panic!("a presence event answered a wrong UI frame"),
                            }
                        },
                        _ => panic!("recorded presence was not an event"),
                    }
                },
            }
        }
    }
}

#[cfg(test)]
mod ws_url_tests {
    use super::ws_url;

    #[test]
    fn an_http_origin_becomes_a_websocket_one() {
        assert_eq!(ws_url("https://rwnd.chat"), "wss://rwnd.chat");
        assert_eq!(ws_url("http://127.0.0.1:3000"), "ws://127.0.0.1:3000");
        assert_eq!(ws_url("wss://rwnd.chat"), "wss://rwnd.chat");
        assert_eq!(ws_url(""), "");
    }
}
