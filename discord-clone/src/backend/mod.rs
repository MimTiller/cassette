//! The chat-backend seam: the single interface the UI talks to, and today's
//! implementation of it.
//!
//! The client reaches its chat backend only through this module. The
//! interface is a set of traits grouped by area — [`MessagesApi`] (sending,
//! read state, pins, reactions) and [`DmsApi`] (direct messages) — and a realtime
//! [`EventStreamApi`] for the gateway connection: [`connect`] returns a
//! [`Gateway`] handle whose verbs ([`Gateway.request_history`] etc.) carry
//! the outbound frames and whose [`Gateway.incoming`] feed yields everything
//! the backend pushes. The implementation files beside this one
//! ([`realtime`] etc.) fill the traits in with today's `discord-server` RPC
//! stubs and its gateway socket; a different backend later replaces only
//! those files, not the UI. Only the CALLS moved
//! here — the wire types still ride in from `discord_server` (a shared types
//! crate is a later decision). Audio, video and screenshare stay out of this
//! seam and get their own interface later.
//!
//! UI sites reach an operation as `crate::backend::<verb>` (the free
//! functions below) or through the [`Gateway`] handle — never a raw RPC, a
//! wire frame, or a trait method — so the backend never has to be imported
//! or constructed at a call site.

use runtime_core::Signal;
use server::ServerError;
use server::SocketStatus;

pub use discord_server::server_settings::{
    AttachmentInput,
    ChannelResult,
    MarkReadResult,
    PinResult,
    PinnedMessage,
    ReactionResult,
    ServerSettingsResult,
    UnreadCount,
    WsServerMsg,
};
/// The gateway's CLIENT frame type: only the Cassette socket's verbs speak it,
/// so the idea-chat build (whose `Gateway` posts RPCs instead of frames) leaves
/// it out, keeping that build warning-free.
pub use discord_server::server_settings::WsClientMsg;
pub use discord_server::dms::{Dm, DmMessage};
pub use discord_server::servers::{ChannelSummary, ServerSummary};
pub use discord_server::invites::Invite;
pub use discord_server::friends::{FriendList, FriendUser, SendFriendRequestResult};
pub use discord_server::blocks::BlockedUser;
pub use discord_server::auth::{
    LoginResult,
    SignupResult,
    ChangeUsernameResult,
    ChangePasswordResult,
    LogoutResult,
    AvatarResult,
};
pub use discord_server::password_resets::ResetPasswordResult;
pub use discord_server::profiles::{ProfileFields, UserProfile};
/// How many characters an "About me" may have.
pub use chat_model::text::ABOUT_MAX;
pub use discord_server::notification_settings::NotificationSetting;
/// Notification rows the settings screens draw: RWND's own vocabulary, so
/// only the Cassette build reads them.
pub use discord_server::notification_settings::{
    Level,
    Scope,
    MUTED_UNTIL_TURNED_OFF,
    is_muted,
};
pub use discord_server::server_emoji::ServerEmoji;
pub use discord_server::stickers::{Sticker, MAX_PER_SERVER as STICKERS_MAX_PER_SERVER};
pub use discord_server::gifs::GifPage;
pub use discord_server::server_settings::{MemberInfo, MemberResult};
pub use discord_server::server_roles::{RolesSnapshot, CustomRole};
pub use discord_server::permissions::{Permissions, Target, MyPermissions, Overwrite};
pub use discord_server::voice::{CallTicket, LeaveVoiceResult};
pub use discord_server::custom_themes::CustomTheme;

// --- the interface, by area -------------------------------------------------

/// Message operations over the REST half of the backend: sending, read state
/// (unread counts, mark-read), pins, and reactions. Editing, deleting, loading
/// history pages and the typing indicator are realtime, and ride the
/// [`Gateway`] handle instead.
pub trait MessagesApi {
    /// Put a file on the server for a message to attach. Answers the id the
    /// attachment will have.
    async fn upload_file(file: AttachmentInput) -> Result<i64, ServerError>;

    /// Post to a channel or a direct conversation, with the files uploaded for
    /// it. Answers the message's id; the message itself arrives through
    /// [`Gateway::incoming`].
    async fn send_message(
        channel_id: i64,
        content: String,
        reply_to_message_id: Option<i64>,
        attachments: Vec<i64>,
        sticker_id: Option<i64>,
    ) -> Result<i64, ServerError>;

    /// Delete a message. It leaves the screen with the live event, as it does
    /// for everybody else.
    async fn delete_message(message_id: i64) -> Result<(), ServerError>;

    async fn unread_counts(server_id: i64) -> Result<Vec<UnreadCount>, ServerError>;
    async fn mark_read(channel_id: i64, message_id: i64) -> Result<MarkReadResult, ServerError>;

    async fn pin_message(message_id: i64) -> Result<PinResult, ServerError>;
    async fn unpin_message(message_id: i64) -> Result<PinResult, ServerError>;
    async fn list_pinned(channel_id: i64) -> Result<Vec<PinnedMessage>, ServerError>;
    async fn pinned_count(channel_id: i64) -> Result<i64, ServerError>;

    async fn add_reaction(message_id: i64, emoji: String) -> Result<ReactionResult, ServerError>;
    async fn remove_reaction(message_id: i64, emoji: String) -> Result<ReactionResult, ServerError>;
}

/// Servers and channels: discover them, create them, and edit their
/// settings (name, icon, ownership) — plus leaving a server. A channel's
/// permission edits are `PermissionsApi`'s; reading a member roster is
/// `MembersApi`'s.
pub trait ServersApi {
    async fn list_servers() -> Result<Vec<ServerSummary>, ServerError>;
    async fn create_server(name: String) -> Result<ServerSummary, ServerError>;
    async fn list_channels(server_id: i64) -> Result<Vec<ChannelSummary>, ServerError>;

    async fn create_channel(
        server_id: i64,
        name: String,
        kind: String,
        parent_channel_id: Option<i64>,
        private: bool,
    ) -> Result<ChannelResult, ServerError>;
    async fn rename_channel(
        server_id: i64,
        channel_id: i64,
        new_name: String,
    ) -> Result<ChannelResult, ServerError>;
    async fn delete_channel(
        server_id: i64,
        channel_id: i64,
    ) -> Result<ChannelResult, ServerError>;

    // Categories belong to the server; both answer unit and their facts
    // arrive as live events (`CategoriesChanged` / `SpaceUpserted`).
    async fn rename_category(
        server_id: i64,
        category_id: i64,
        new_name: String,
    ) -> Result<(), ServerError>;
    async fn delete_category(
        server_id: i64,
        category_id: i64,
    ) -> Result<(), ServerError>;

    async fn rename_server(
        server_id: i64,
        new_name: String,
    ) -> Result<ServerSettingsResult, ServerError>;
    async fn set_server_icon(
        server_id: i64,
        icon: Option<String>,
    ) -> Result<ServerSettingsResult, ServerError>;
    async fn transfer_server_ownership(
        server_id: i64,
        new_owner_id: i64,
    ) -> Result<ServerSettingsResult, ServerError>;
    async fn leave_server(server_id: i64) -> Result<(), ServerError>;
}

/// Invites: mint a shareable code for a server, and join through one.
pub trait InvitesApi {
    async fn create_invite(
        server_id: i64,
        expires_at: Option<i64>,
        max_uses: Option<i64>,
    ) -> Result<Invite, ServerError>;
    /// Answers the server, also to somebody who is in it already.
    async fn redeem_invite(code: String) -> Result<i64, ServerError>;
}

/// Direct messages: open a conversation, load its messages, and change its
/// membership (1:1 and group).
pub trait DmsApi {
    async fn list_dms() -> Result<Vec<Dm>, ServerError>;
    async fn start_dm(user_id: i64) -> Result<Dm, ServerError>;
    /// The newest page of a conversation, or the one before the message
    /// `before`, oldest first, and whether there are older messages than that.
    async fn list_dm_messages(channel_id: i64, before: Option<i64>) -> Result<(Vec<DmMessage>, bool), ServerError>;

    async fn create_group_dm(user_ids: Vec<i64>, name: String) -> Result<Dm, ServerError>;
    async fn add_group_dm_member(dm_id: i64, user_id: i64) -> Result<Dm, ServerError>;
    async fn remove_group_dm_member(dm_id: i64, user_id: i64) -> Result<(), ServerError>;
    async fn rename_group_dm(dm_id: i64, name: String) -> Result<Dm, ServerError>;
    /// Take a conversation off the signed-in user's list, for them alone. It
    /// comes back with its next message, or when they open it again.
    async fn close_dm(dm_id: i64) -> Result<(), ServerError>;
}

/// Social graph: the signed-in user's friends, requests, and blocks. A
/// mutation answers with the single changed relationship; the refreshed
/// lists the UI re-renders from come from the accessors below.
pub trait SocialApi {
    async fn list_friends() -> Result<FriendList, ServerError>;
    async fn send_friend_request(username: String) -> Result<SendFriendRequestResult, ServerError>;
    async fn accept_friend_request(user_id: i64) -> Result<FriendUser, ServerError>;
    async fn decline_or_cancel(user_id: i64) -> Result<FriendUser, ServerError>;
    async fn remove_friend(user_id: i64) -> Result<FriendUser, ServerError>;

    async fn list_blocked() -> Result<Vec<BlockedUser>, ServerError>;
    async fn block_user(user_id: i64) -> Result<BlockedUser, ServerError>;
    async fn unblock_user(user_id: i64) -> Result<BlockedUser, ServerError>;
}

/// The realtime event stream: a backend offers exactly one connection
/// point; [`connect`] hands back the [`Gateway`] handle that carries every
/// frame the backend pushes (and the client's own outbound verbs).
pub trait EventStreamApi {
    fn connect(token: String) -> Gateway;
}

/// The signed-in account itself: sign in and out, rename, change password,
/// the avatar, and the profile (display name, about). The identity providers
/// in `crate::identity` sit on this area.
pub trait AccountApi {
    async fn login(username: String, password: String) -> Result<LoginResult, ServerError>;
    async fn signup(username: String, password: String) -> Result<SignupResult, ServerError>;
    async fn logout() -> Result<LogoutResult, ServerError>;
    async fn logout_everywhere() -> Result<LogoutResult, ServerError>;
    async fn change_password(current_password: String, new_password: String) -> Result<ChangePasswordResult, ServerError>;
    async fn change_username(new_username: String) -> Result<ChangeUsernameResult, ServerError>;
    async fn reset_password(token: String, new_password: String) -> Result<ResetPasswordResult, ServerError>;
    /// Email a password-reset code to an address. The backend answers the
    /// same for known and unknown addresses, so this never says whether the
    /// account exists; a refusal is only a failed send.
    async fn forgot_password(email: String) -> Result<(), ServerError>;

    async fn set_avatar(avatar_url: Option<String>) -> Result<AvatarResult, ServerError>;

    async fn get_user_profile(user_id: i64, server_id: Option<i64>) -> Result<UserProfile, ServerError>;
    /// Change the display name, "About me", or both; what is `None` stays as
    /// it is.
    async fn set_profile(display_name: Option<String>, about: Option<String>) -> Result<ProfileFields, ServerError>;
    /// Wear a catalog avatar decoration (`None` takes it off); returns what is now worn.
    async fn set_avatar_decoration(decoration: Option<String>) -> Result<Option<String>, ServerError>;
    /// Put a catalog effect on the profile card (`None` takes it off); returns what is now set.
    async fn set_profile_effect(effect: Option<String>) -> Result<Option<String>, ServerError>;
    /// Put a banner at the top of the profile card: a catalog id, or a picture as a `data:` URL (`None` takes it off); returns what
    /// is now set, for a picture the address it is stored at.
    async fn set_profile_banner(banner: Option<String>) -> Result<Option<String>, ServerError>;
}

/// Notification preferences: the user's whole settings table, and saving
/// one row (mute windows and notification levels per server/channel).
pub trait NotificationsApi {
    async fn notification_settings(server_id: Option<i64>) -> Result<Vec<NotificationSetting>, ServerError>;
    async fn set_notification_setting(setting: NotificationSetting) -> Result<NotificationSetting, ServerError>;
}

/// Custom emoji: the server's emoji table, and upload / rename / delete.
pub trait EmojiApi {
    async fn list_server_emoji(server_id: i64) -> Result<Vec<ServerEmoji>, ServerError>;
    async fn upload_emoji(server_id: i64, name: String, data_url: String) -> Result<ServerEmoji, ServerError>;
    async fn rename_emoji(emoji_id: i64, name: String) -> Result<ServerEmoji, ServerError>;
    async fn delete_emoji(emoji_id: i64) -> Result<(), ServerError>;
}

/// A server's stickers: the list, upload, rename and delete.
pub trait StickersApi {
    async fn list_stickers(server_id: i64) -> Result<Vec<Sticker>, ServerError>;
    async fn upload_sticker(
        server_id: i64,
        name: String,
        description: String,
        data_url: String,
    ) -> Result<Sticker, ServerError>;
    async fn rename_sticker(sticker_id: i64, name: String) -> Result<(), ServerError>;
    async fn delete_sticker(sticker_id: i64) -> Result<(), ServerError>;
}

/// The GIF search service: paging through results for a query.
pub trait GifApi {
    async fn gif_search(query: String, offset: u32) -> Result<GifPage, ServerError>;
}

/// Text search over one server's messages.
pub trait SearchApi {
    async fn search_messages(server_id: i64, query: String, tz_offset_minutes: i64, offset: i64) -> Result<SearchPage, ServerError>;
}

/// One page of a text search.
pub struct SearchPage {
    pub hits: Vec<discord_server::search::SearchHit>,
    /// The offset of the next page, while there may be one.
    pub next: Option<i64>,
}

/// A server's members: the roster, and kicking, banning or timing out a
/// member.
pub trait MembersApi {
    async fn list_members(server_id: i64) -> Result<Vec<MemberInfo>, ServerError>;
    async fn remove_member(server_id: i64, user_id: i64) -> Result<MemberResult, ServerError>;
    async fn ban_member(server_id: i64, user_id: i64, reason: Option<String>) -> Result<MemberResult, ServerError>;
    async fn timeout_member(server_id: i64, user_id: i64, duration_secs: i64) -> Result<MemberResult, ServerError>;
}

/// Named roles: the snapshot, and create / rename / recolour / reorder /
/// delete, and which of them a member holds.
pub trait RolesApi {
    async fn server_roles(server_id: i64) -> Result<RolesSnapshot, ServerError>;
    async fn create_role(server_id: i64, name: String, color: String, mentionable: bool) -> Result<CustomRole, ServerError>;
    async fn update_role(role_id: i64, name: String, color: String, mentionable: bool, permissions: Option<Permissions>) -> Result<CustomRole, ServerError>;
    async fn set_role_hoist(role_id: i64, hoist: bool) -> Result<CustomRole, ServerError>;
    async fn move_role(role_id: i64, position: i64) -> Result<CustomRole, ServerError>;
    async fn delete_role(role_id: i64) -> Result<(), ServerError>;
    /// The member holds `role_ids` from now on, and no other role.
    async fn set_member_roles(server_id: i64, user_id: i64, role_ids: Vec<i64>) -> Result<(), ServerError>;
}

/// What the caller may do: the server-wide answer and per-channel overwrites.
pub trait PermissionsApi {
    async fn my_permissions(server_id: i64) -> Result<MyPermissions, ServerError>;
    async fn channel_overwrites(channel_id: i64) -> Result<Vec<Overwrite>, ServerError>;
    async fn set_channel_overwrite(channel_id: i64, target: Target, allow: Permissions, deny: Permissions) -> Result<Vec<Overwrite>, ServerError>;
    async fn set_everyone_permissions(server_id: i64, permissions: Permissions) -> Result<Permissions, ServerError>;
}

/// Voice calls: joining a voice channel asks the backend for the server's
/// provider-agnostic call ticket, and leaving clears the roster entry. The UI
/// treats a ticket as opaque provider data and never talks to a provider
/// directly.
pub trait CallApi {
    async fn join_voice(channel_id: i64) -> Result<CallTicket, ServerError>;
    async fn leave_voice(channel_id: i64) -> Result<LeaveVoiceResult, ServerError>;
    /// Mute and deafen the caller's own connection (the server owns the
    /// flags: a browser's own toggles are invisible to peers, so every client
    /// must see the same icons). Refuses unless the caller is connected to
    /// this channel.
    async fn set_voice_flags(
        channel_id: i64,
        muted: bool,
        deafened: bool,
        camera: bool,
        screen_share: bool,
    ) -> Result<(), ServerError>;
}

/// Colour themes a person makes for themselves: the per-account store
/// behind the custom-theme screens.
pub trait ThemesApi {
    async fn list_custom_themes() -> Result<Vec<CustomTheme>, ServerError>;
    async fn save_custom_theme(
        name: String,
        base: String,
        colors: Vec<String>,
    ) -> Result<CustomTheme, ServerError>;
    async fn rename_custom_theme(
        from: String,
        to: String,
    ) -> Result<CustomTheme, ServerError>;
    async fn delete_custom_theme(name: String) -> Result<(), ServerError>;
}


/// The backend: the implementation files below implement the areas
/// above for this type.
pub struct IdeaChatBackend;

// --- the capability report --------------------------------------------------

pub(crate) mod capabilities_impl;

/// The search placeholder label per search source (on-device says so).
pub(crate) use capabilities_impl::search_label;
/// The sentence a voice row shows when no call provider is enabled.
pub(crate) use capabilities_impl::VOICE_NOT_ENABLED;
/// The call provider the voice rows compare against.
pub(crate) use capabilities_impl::VoiceProvider;
/// The cached report for UI sites (reads the report signal under the hood,
/// so a capability change re-renders the sites that read it).
pub(crate) use capabilities_impl::capabilities;

/// The event-stream handle: what the UI holds after [`connect`]. Cheap to
/// clone. Its verbs ask the backend for a history page, a message edit,
/// the typing indicator, or a status pick; [`incoming`]
/// yields every frame the backend pushes and [`connection_status`] reports
/// the connection. The UI only calls these — it never builds a frame or
/// connects itself.
/// The event-stream handle the UI holds: either flavor, picked at app
/// start from the chat backend setting. Its verbs
/// dispatch on the flavor; the UI never sees which.
#[derive(Clone, Copy)]
pub enum Gateway {
    Cassette(server::UseSocket<WsServerMsg, WsClientMsg>),
    IdeaChat(crate::backend::idea_chat::live::GatewayHandle),
}

impl Gateway {
    pub fn request_history(self: Gateway, channel_id: i64, before_id: Option<i64>) {
        match self {
            Gateway::Cassette(handle) => { handle.send(WsClientMsg::History { channel_id, before_id }); }
            Gateway::IdeaChat(handle) => { handle.request_history(channel_id, before_id); }
        }
    }
    /// Change a message's text. `done` hears what the server says; by then
    /// [`incoming`] has the new text.
    pub fn edit_message(self: Gateway, message_id: i64, content: String, done: impl FnOnce(Result<(), String>) + 'static) {
        match self {
            Gateway::Cassette(handle) => {
                handle.send(WsClientMsg::EditMessage { message_id, content });
                done(Ok(()));
            }
            Gateway::IdeaChat(handle) => handle.edit_message(message_id, content, done),
        }
    }
    /// Tell [`incoming`] of a message that was deleted from here.
    pub fn message_deleted(self: Gateway, channel_id: i64, message_id: i64) {
        match self {
            Gateway::Cassette(_) => {}
            Gateway::IdeaChat(handle) => handle.message_deleted(channel_id, message_id),
        }
    }
    pub fn announce_typing(self: Gateway, channel_id: i64) {
        match self {
            Gateway::Cassette(handle) => { handle.send(WsClientMsg::Typing { channel_id }); },
            Gateway::IdeaChat(handle) => { handle.announce_typing(channel_id); },
        }
    }
    pub fn set_status(self: Gateway, status: String) {
        match self {
            Gateway::Cassette(handle) => { handle.send(WsClientMsg::SetStatus { status }); },
            Gateway::IdeaChat(handle) => { handle.set_status(status); },
        }
    }
    pub fn incoming(self: Gateway) -> Signal<Option<WsServerMsg>> {
        match self {
            Gateway::Cassette(handle) => handle.incoming(),
            Gateway::IdeaChat(handle) => handle.incoming(),
        }
    }
    pub fn connection_status(self: Gateway) -> SocketStatus {
        match self {
            Gateway::Cassette(handle) => handle.status(),
            Gateway::IdeaChat(handle) => handle.connection_status(),
        }
    }
}

// The areas' implementations, with today's server behind them.
mod calls;
mod call_media;
mod video_feeds;

// The SECOND backend's areas, talked to over the idea-chat wire.
mod idea_chat;

// --- the accessors (the single place the UI gets the backend) ---------------

/// The i64 the UI holds for a chat handle, from the live snapshot's id table
/// (the robot suite needs it to name a person to the user-menu hook: the chat
/// database speaks UUIDs, the app its first-seen i64s).
pub fn chat_user_id_of(handle: &str) -> i64 {
    idea_chat::live::handle_id_of(handle)
}

/// The name of a channel, whichever server it is in; `None` for a direct
/// conversation or a channel this person cannot see.
pub fn channel_name(channel_id: i64) -> Option<String> {
    idea_chat::live::channel_name(channel_id)
}

/// Whether a channel was deleted, or the user is out of the server it is in.
pub fn channel_gone(channel_id: i64) -> bool {
    idea_chat::live::is_gone(&idea_chat::live::snapshot(), idea_chat::live::wire_of(channel_id))
}

/// Whether the user is in a server.
pub fn in_server(server_id: i64) -> bool {
    idea_chat::live::snapshot().spaces.contains_key(&idea_chat::live::wire_of(server_id))
}

/// How many members of a server are around.
pub fn online_in(server_id: i64) -> usize {
    idea_chat::live::online_in(server_id)
}

/// What you may do with the messages of a channel.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MessageRights {
    pub edit_own: bool,
    pub delete_own: bool,
    pub delete_others: bool,
}

/// What the server lets you do with the messages of a channel.
pub fn message_rights(channel_id: i64) -> MessageRights {
    idea_chat::live::message_rights(channel_id)
}

/// What the server knows to be unread in a channel or a direct conversation.
/// The count only says whether there is anything (0 or 1).
pub fn unread_in(channel_id: i64) -> UnreadCount {
    let (count, unread_mentions) = idea_chat::live::unread_in(channel_id);
    UnreadCount { channel_id, count, unread_mentions }
}

pub use idea_chat::impl_messages::UnreadSpan;

/// The messages of a channel that you have not read, if there are any.
pub fn unread_span(channel_id: i64) -> Option<UnreadSpan> {
    idea_chat::live::unread_span(channel_id)
}

/// Seed the idea-chat client's schema config (the open question in wire doc
/// §7: the `x-srv-schema` header is sent only when a value has been
/// configured).
pub fn install_idea_chat_config() {
    idea_chat::client::install_srv_schema();
}

/// Open the realtime stream: the signed session token authenticates the
/// connect (an empty token gets no working socket).
pub fn connect(token: String) -> Gateway {
    IdeaChatBackend::connect(token)
}

// --- the server and channel accessors ---------------------------------------

pub async fn list_custom_themes() -> Result<Vec<CustomTheme>, String> {
    IdeaChatBackend::list_custom_themes().await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn save_custom_theme(name: String, base: String, colors: Vec<String>) -> Result<CustomTheme, String> {
    IdeaChatBackend::save_custom_theme(name, base, colors).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn rename_custom_theme(from: String, to: String) -> Result<CustomTheme, String> {
    IdeaChatBackend::rename_custom_theme(from, to).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn delete_custom_theme(name: String) -> Result<(), String> {
    IdeaChatBackend::delete_custom_theme(name).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn list_servers() -> Result<Vec<ServerSummary>, String> {
    IdeaChatBackend::list_servers().await
        .map_err(|e| crate::errors::friendly(&e))
}

// --- the invite accessors ---------------------------------------------------

pub async fn create_invite(
    server_id: i64,
    expires_at: Option<i64>,
    max_uses: Option<i64>,
) -> Result<Invite, String> {
    IdeaChatBackend::create_invite(server_id, expires_at, max_uses).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn redeem_invite(code: String) -> Result<i64, String> {
    IdeaChatBackend::redeem_invite(code).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn create_server(name: String) -> Result<ServerSummary, String> {
    IdeaChatBackend::create_server(name).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn list_channels(server_id: i64) -> Result<Vec<ChannelSummary>, String> {
    IdeaChatBackend::list_channels(server_id).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn create_channel(
    server_id: i64,
    name: String,
    kind: String,
    parent_channel_id: Option<i64>,
    private: bool,
) -> Result<ChannelResult, String> {
    IdeaChatBackend::create_channel(server_id, name, kind, parent_channel_id, private).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn rename_channel(
    server_id: i64,
    channel_id: i64,
    new_name: String,
) -> Result<ChannelResult, String> {
    IdeaChatBackend::rename_channel(server_id, channel_id, new_name).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn delete_channel(
    server_id: i64,
    channel_id: i64,
) -> Result<ChannelResult, String> {
    IdeaChatBackend::delete_channel(server_id, channel_id).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn rename_category(
    server_id: i64,
    category_id: i64,
    new_name: String,
) -> Result<(), String> {
    IdeaChatBackend::rename_category(server_id, category_id, new_name).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn delete_category(
    server_id: i64,
    category_id: i64,
) -> Result<(), String> {
    IdeaChatBackend::delete_category(server_id, category_id).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn rename_server(
    server_id: i64,
    new_name: String,
) -> Result<ServerSettingsResult, String> {
    IdeaChatBackend::rename_server(server_id, new_name).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn set_server_icon(
    server_id: i64,
    icon: Option<String>,
) -> Result<ServerSettingsResult, String> {
    IdeaChatBackend::set_server_icon(server_id, icon).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn transfer_server_ownership(
    server_id: i64,
    new_owner_id: i64,
) -> Result<ServerSettingsResult, String> {
    IdeaChatBackend::transfer_server_ownership(server_id, new_owner_id).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn leave_server(server_id: i64) -> Result<(), String> {
    IdeaChatBackend::leave_server(server_id).await
        .map_err(|e| crate::errors::friendly(&e))
}

/// The `Error` frame reason that means the server refused this browser's session.
pub(crate) const SIGNED_OUT: &str = idea_chat::live::SIGNED_OUT;

// --- the message accessors --------------------------------------------------
// The message accessors keep the per-area wrappers' behaviour: a rejection
// becomes friendly text (`Result<_, String>`), so the UI shows the server's
// own message verbatim.

/// Why a message was not sent.
#[derive(Clone, Debug, PartialEq)]
pub struct NotSent {
    pub reason: String,
    /// Whether that is certain. When no answer came, the server may have taken
    /// the message all the same.
    pub certain: bool,
}

/// Put a file on the server for a message to attach, and answer the id the
/// attachment will have.
pub async fn upload_file(file: AttachmentInput) -> Result<i64, NotSent> {
    IdeaChatBackend::upload_file(file).await
        .map_err(|e| NotSent { reason: crate::errors::friendly(&e), certain: true })
}

/// Post to a channel or a direct conversation, and answer the message's id. The
/// message itself arrives through [`Gateway::incoming`], for its author too.
pub async fn send_message(
    channel_id: i64,
    content: String,
    reply_to_message_id: Option<i64>,
    attachments: Vec<i64>,
    sticker_id: Option<i64>,
) -> Result<i64, NotSent> {
    IdeaChatBackend::send_message(channel_id, content, reply_to_message_id, attachments, sticker_id).await
        .map_err(|e| NotSent {
            reason: crate::errors::friendly(&e),
            // Anything in the 500s can come from a proxy that lost the server's answer.
            certain: matches!(e, ServerError::Failed(_) | ServerError::Server { status: 400..=499, .. }),
        })
}

pub async fn mark_read(channel_id: i64, message_id: i64) -> Result<MarkReadResult, String> {
    IdeaChatBackend::mark_read(channel_id, message_id).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn unread_counts(server_id: i64) -> Result<Vec<UnreadCount>, String> {
    IdeaChatBackend::unread_counts(server_id).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn delete_message(message_id: i64) -> Result<(), String> {
    IdeaChatBackend::delete_message(message_id).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn pin_message(message_id: i64) -> Result<PinResult, String> {
    IdeaChatBackend::pin_message(message_id).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn unpin_message(message_id: i64) -> Result<PinResult, String> {
    IdeaChatBackend::unpin_message(message_id).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn list_pinned(channel_id: i64) -> Result<Vec<PinnedMessage>, String> {
    IdeaChatBackend::list_pinned(channel_id).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn pinned_count(channel_id: i64) -> Result<i64, String> {
    IdeaChatBackend::pinned_count(channel_id).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn add_reaction(message_id: i64, emoji: String) -> Result<ReactionResult, String> {
    IdeaChatBackend::add_reaction(message_id, emoji).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn remove_reaction(message_id: i64, emoji: String) -> Result<ReactionResult, String> {
    IdeaChatBackend::remove_reaction(message_id, emoji).await
        .map_err(|e| crate::errors::friendly(&e))
}

// --- the direct-message accessors -------------------------------------------

/// The DM accessors keep the client glue the per-area wrappers used to hold:
/// a rejection becomes friendly text (`Result<_, String>`).

pub async fn list_dms() -> Result<Vec<Dm>, String> {
    IdeaChatBackend::list_dms().await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn start_dm(user_id: i64) -> Result<Dm, String> {
    IdeaChatBackend::start_dm(user_id).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn list_dm_messages(channel_id: i64, before: Option<i64>) -> Result<(Vec<DmMessage>, bool), String> {
    IdeaChatBackend::list_dm_messages(channel_id, before).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn create_group_dm(user_ids: Vec<i64>, name: String) -> Result<Dm, String> {
    IdeaChatBackend::create_group_dm(user_ids, name).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn add_group_dm_member(dm_id: i64, user_id: i64) -> Result<Dm, String> {
    IdeaChatBackend::add_group_dm_member(dm_id, user_id).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn remove_group_dm_member(dm_id: i64, user_id: i64) -> Result<(), String> {
    IdeaChatBackend::remove_group_dm_member(dm_id, user_id).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn rename_group_dm(dm_id: i64, name: String) -> Result<Dm, String> {
    IdeaChatBackend::rename_group_dm(dm_id, name).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn close_dm(dm_id: i64) -> Result<(), String> {
    IdeaChatBackend::close_dm(dm_id).await
        .map_err(|e| crate::errors::friendly(&e))
}

// --- the friends and blocks accessors ---------------------------------------

pub async fn list_friends() -> Result<FriendList, String> {
    IdeaChatBackend::list_friends().await
        .map_err(|e| crate::errors::friendly(&e))
}

/// Send a friend request, then answer with the actor's refreshed list — the
/// backend's `FriendChanged` frame only reaches the other user.
pub async fn send_friend_request(username: String) -> Result<FriendList, String> {
    IdeaChatBackend::send_friend_request(username).await
        .map_err(|e| crate::errors::friendly(&e))?;
    list_friends().await
}

pub async fn accept_friend_request(user_id: i64) -> Result<FriendList, String> {
    IdeaChatBackend::accept_friend_request(user_id).await
        .map_err(|e| crate::errors::friendly(&e))?;
    list_friends().await
}

pub async fn decline_or_cancel(user_id: i64) -> Result<FriendList, String> {
    IdeaChatBackend::decline_or_cancel(user_id).await
        .map_err(|e| crate::errors::friendly(&e))?;
    list_friends().await
}

pub async fn remove_friend(user_id: i64) -> Result<FriendList, String> {
    IdeaChatBackend::remove_friend(user_id).await
        .map_err(|e| crate::errors::friendly(&e))?;
    list_friends().await
}

pub async fn list_blocked() -> Result<Vec<BlockedUser>, String> {
    IdeaChatBackend::list_blocked().await
        .map_err(|e| crate::errors::friendly(&e))
}

/// Block (or, with `block` false, unblock) `user_id`, then answer with the
/// refreshed blocked list so the message list can re-filter.
pub async fn set_blocked(user_id: i64, block: bool) -> Result<Vec<BlockedUser>, String> {
    if block {
        IdeaChatBackend::block_user(user_id).await
            .map_err(|e| crate::errors::friendly(&e))?;
    } else {
        IdeaChatBackend::unblock_user(user_id).await
            .map_err(|e| crate::errors::friendly(&e))?;
    }
    IdeaChatBackend::list_blocked().await
        .map_err(|e| crate::errors::friendly(&e))
}

// --- the account accessors --------------------------------------------------

pub async fn login(username: String, password: String) -> Result<LoginResult, String> {
    let result = IdeaChatBackend::login(username, password).await
        .map_err(|e| crate::errors::friendly(&e));
    if result.is_ok() {
        capabilities_impl::refresh();
    }
    result
}

pub async fn signup(username: String, password: String) -> Result<SignupResult, String> {
    let result = IdeaChatBackend::signup(username, password).await
        .map_err(|e| crate::errors::friendly(&e));
    if result.is_ok() {
        capabilities_impl::refresh();
    }
    result
}

// The email-code half of the auth surface: only the idea-chat server has
// one, so these accessors reach the idea_chat entry points directly and the
// built-in screens never call them.

/// Create an account with an email, password, handle and display name;
/// answers the email the verification code was sent to.
pub async fn signup_email(email: String, password: String, handle: String, display_name: String) -> Result<String, String> {
    idea_chat::impl_account::signup_email(email, password, handle, display_name).await
        .map_err(|e| crate::errors::friendly(&e))
}

/// Sign in with an email and password. Answers the signed-in account's
/// login (the caller records the identity it carries), or `None` when the
/// server said the email is unverified (a fresh code went to it) and the form
/// must move to the emailed-code step.
pub async fn sign_in_email(email: String, password: String) -> Result<Option<LoginResult>, String> {
    idea_chat::impl_account::sign_in_email(email, password).await
        .map(move |answer| match answer {
            idea_chat::impl_account::SignInAnswer::SignedIn(login) => Some(login),
            idea_chat::impl_account::SignInAnswer::VerifyEmail(_) => None,
        })
        .map_err(|e| crate::errors::friendly(&e))
}

/// Confirm the emailed code; on success the response's `session` cookie
/// signs the browser in, so the caller lands as after a normal login.
pub async fn verify_email(email: String, code: String) -> Result<LoginResult, String> {
    idea_chat::impl_account::verify_email(email, code).await
        .map_err(|e| crate::errors::friendly(&e))
}

/// Set a new password with the code from a reset email, for the account the
/// link names; answers the account's username so the login form can fill
/// itself in.
pub async fn reset_password_with_code(email: String, code: String, new_password: String) -> Result<String, String> {
    idea_chat::impl_account::reset_password_with_code(email, code, new_password).await
        .map(|r| r.username)
        .map_err(|e| crate::errors::friendly(&e))
}

/// Email a password-reset code to an address. The server answers the same
/// for known and unknown addresses — a refusal is only a failed send, so the
/// screen never says whether the account exists — and stays silent inside
/// the resend window (one code per minute).
pub async fn forgot_password(email: String) -> Result<(), String> {
    IdeaChatBackend::forgot_password(email)
        .await
        .map_err(|e| crate::errors::friendly(&e))
}

/// Send another verification code. The server is silent for unknown or
/// already-verified addresses; success only says the call went through.
pub async fn resend_code(email: String) -> Result<(), String> {
    idea_chat::impl_account::resend_code(email).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn logout() -> Result<LogoutResult, String> {
    IdeaChatBackend::logout().await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn logout_everywhere() -> Result<LogoutResult, String> {
    IdeaChatBackend::logout_everywhere().await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn change_password(current_password: String, new_password: String) -> Result<ChangePasswordResult, String> {
    IdeaChatBackend::change_password(current_password, new_password).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn change_username(new_username: String) -> Result<ChangeUsernameResult, String> {
    IdeaChatBackend::change_username(new_username).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn reset_password(token: String, new_password: String) -> Result<String, String> {
    IdeaChatBackend::reset_password(token, new_password).await
        .map(|r| r.username)
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn set_avatar(avatar_url: Option<String>) -> Result<AvatarResult, String> {
    IdeaChatBackend::set_avatar(avatar_url).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn get_user_profile(user_id: i64, server_id: Option<i64>) -> Result<UserProfile, String> {
    IdeaChatBackend::get_user_profile(user_id, server_id).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn set_profile(display_name: Option<String>, about: Option<String>) -> Result<ProfileFields, String> {
    IdeaChatBackend::set_profile(display_name, about).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn set_avatar_decoration(decoration: Option<String>) -> Result<Option<String>, String> {
    IdeaChatBackend::set_avatar_decoration(decoration).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn set_profile_effect(effect: Option<String>) -> Result<Option<String>, String> {
    IdeaChatBackend::set_profile_effect(effect).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn set_profile_banner(banner: Option<String>) -> Result<Option<String>, String> {
    IdeaChatBackend::set_profile_banner(banner).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn notification_settings(server_id: Option<i64>) -> Result<Vec<NotificationSetting>, String> {
    IdeaChatBackend::notification_settings(server_id).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn set_notification_setting(setting: NotificationSetting) -> Result<NotificationSetting, String> {
    IdeaChatBackend::set_notification_setting(setting).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn list_server_emoji(server_id: i64) -> Result<Vec<ServerEmoji>, String> {
    IdeaChatBackend::list_server_emoji(server_id).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn upload_emoji(server_id: i64, name: String, data_url: String) -> Result<ServerEmoji, String> {
    IdeaChatBackend::upload_emoji(server_id, name, data_url).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn rename_emoji(emoji_id: i64, name: String) -> Result<ServerEmoji, String> {
    IdeaChatBackend::rename_emoji(emoji_id, name).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn delete_emoji(emoji_id: i64) -> Result<(), String> {
    IdeaChatBackend::delete_emoji(emoji_id).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn list_stickers(server_id: i64) -> Result<Vec<Sticker>, String> {
    IdeaChatBackend::list_stickers(server_id).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn upload_sticker(
    server_id: i64,
    name: String,
    description: String,
    data_url: String,
) -> Result<Sticker, String> {
    IdeaChatBackend::upload_sticker(server_id, name, description, data_url).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn rename_sticker(sticker_id: i64, name: String) -> Result<(), String> {
    IdeaChatBackend::rename_sticker(sticker_id, name).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn delete_sticker(sticker_id: i64) -> Result<(), String> {
    IdeaChatBackend::delete_sticker(sticker_id).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn gif_search(query: String, offset: u32) -> Result<GifPage, String> {
    IdeaChatBackend::gif_search(query, offset).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn search_messages(server_id: i64, query: String, tz_offset_minutes: i64, offset: i64) -> Result<SearchPage, String> {
    IdeaChatBackend::search_messages(server_id, query, tz_offset_minutes, offset).await
        .map_err(|e| crate::errors::friendly(&e))
}

// --- members, roles and permissions -----------------------------------------

pub async fn list_members(server_id: i64) -> Result<Vec<MemberInfo>, String> {
    IdeaChatBackend::list_members(server_id).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn remove_member(server_id: i64, user_id: i64) -> Result<MemberResult, String> {
    IdeaChatBackend::remove_member(server_id, user_id).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn ban_member(server_id: i64, user_id: i64, reason: Option<String>) -> Result<MemberResult, String> {
    IdeaChatBackend::ban_member(server_id, user_id, reason).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn timeout_member(server_id: i64, user_id: i64, duration_secs: i64) -> Result<MemberResult, String> {
    IdeaChatBackend::timeout_member(server_id, user_id, duration_secs).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn server_roles(server_id: i64) -> Result<RolesSnapshot, String> {
    IdeaChatBackend::server_roles(server_id).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn create_role(server_id: i64, name: String, color: String, mentionable: bool) -> Result<CustomRole, String> {
    IdeaChatBackend::create_role(server_id, name, color, mentionable).await
        .map_err(|e| crate::errors::friendly(&e))
}

/// Turn a role's own section in the member list on or off.
pub async fn set_role_hoist(role_id: i64, hoist: bool) -> Result<CustomRole, String> {
    IdeaChatBackend::set_role_hoist(role_id, hoist).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn update_role(role_id: i64, name: String, color: String, mentionable: bool, permissions: Option<Permissions>) -> Result<CustomRole, String> {
    IdeaChatBackend::update_role(role_id, name, color, mentionable, permissions).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn move_role(role_id: i64, position: i64) -> Result<CustomRole, String> {
    IdeaChatBackend::move_role(role_id, position).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn delete_role(role_id: i64) -> Result<(), String> {
    IdeaChatBackend::delete_role(role_id).await
        .map_err(|e| crate::errors::friendly(&e))
}

thread_local! {
    /// Who the relay last reported speaking in the joined voice channel.
    static SPEAKING: std::cell::RefCell<Vec<i64>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Ask the call who is speaking in `channel_id` now; true when that changed
/// since the last ask (the caller repaints the voice rows then).
pub async fn refresh_speaking(channel_id: i64) -> bool {
    let mut now = call_media::speaking_ids(channel_id).await;
    now.sort_unstable();
    SPEAKING.with(|s| {
        let mut s = s.borrow_mut();
        if *s == now {
            false
        } else {
            *s = now;
            true
        }
    })
}

/// Forget who was speaking (after leaving the call); true when that changed.
pub fn clear_speaking() -> bool {
    SPEAKING.with(|s| {
        let mut s = s.borrow_mut();
        let had = !s.is_empty();
        s.clear();
        had
    })
}

/// Whether `user_id` was speaking at the last ask.
pub fn is_speaking(user_id: i64) -> bool {
    SPEAKING.with(|s| s.borrow().contains(&user_id))
}

/// Refresh the call's videos for `channel_id`; true when the tiles must repaint.
pub async fn refresh_video_feeds(channel_id: i64) -> bool {
    call_media::refresh_videos(channel_id).await
}

/// Which video `user_id` sends in `channel_id`, their `screen` or their
/// camera. The name stays while the same one is sent, whatever else changes in
/// the call.
pub fn video_track(channel_id: i64, user_id: i64, screen: bool) -> Option<String> {
    video_feeds::track(channel_id, user_id, screen)
}

/// The live video of that, if this tab has it.
pub fn video_feed(channel_id: i64, user_id: i64, screen: bool) -> Option<media_stream::MediaStream> {
    video_feeds::feed(channel_id, user_id, screen)
}

/// The content a "joined the server" entry carries (it has no body of its own): the message list draws it as a system line.
/// Starts with an invisible separator so no typed message can equal it.
pub const JOINED_MARKER: &str = "\u{2063}joined";

/// The microphones and speakers the browser lists: (id, label, is_microphone). Empty where the platform has no device listing yet.
pub async fn audio_devices() -> Vec<(String, String, bool)> {
    calls::audio_devices().await
}

/// Take over the saved threshold and whether the volume is evened out.
pub fn apply_voice() {
    calls::apply_voice()
}

/// Let sound start. Only right in a press does every browser allow it.
pub fn wake_sound() {
    calls::wake_sound();
}

/// Whether the browser is asking for the microphone now.
pub fn asking_for_mic() -> bool {
    calls::asking_for_mic()
}

/// Open the call's microphone again, if there is a call, the way it is chosen now.
pub async fn reopen_mic() {
    calls::reopen_mic().await;
}

/// Play this device's microphone back to its owner, cleaned as a call would
/// have it.
pub async fn start_mic_test() -> Result<(), String> {
    calls::start_mic_test().await
}

pub fn stop_mic_test() {
    calls::stop_mic_test()
}

/// How this device's microphone does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MicLevel {
    /// How loud it is once cleaned, from 0 to 1.
    pub level: f32,
    /// Whether the threshold keeps it from being sent.
    pub gated: bool,
    /// Whether it is set so high that it distorts.
    pub distorted: bool,
}

/// `None` while neither a test nor a call has the microphone.
pub fn mic_level() -> Option<MicLevel> {
    calls::mic_level()
}

/// Apply the saved microphone and speaker choice to the audio layer (the speaker immediately, the microphone from the next join).
pub fn apply_audio_devices() {
    calls::apply_audio_devices()
}

/// What the next screen share is sent at (picture height 720 or 1080, frames per second 15, 30 or 60), and a way to change it.
pub fn screen_options() -> (u32, u32, bool) {
    calls::screen_options()
}

pub fn set_screen_options(height: u32, fps: u32, smooth: bool) {
    calls::set_screen_options(height, fps, smooth)
}

/// What keeps sound from going through the call in `channel_id`, as a sentence, or `None` while it does: the microphone or the
/// call's server could not be had when the call was joined, or the connection to it was lost since.
pub fn call_trouble(channel_id: i64) -> Option<String> {
    idea_chat::impl_voice::media_error()
        .or_else(|| (!call_media::is_open(channel_id)).then(|| "The connection to the call was lost.".to_string()))
}

/// The live call's microphone: "muted", "live" or "no call" (robot hook).
pub fn mic_state() -> String {
    call_media::mic_state()
}

/// How many <video> elements on the page are painting (robot hook).
pub fn playing_videos() -> u32 {
    video_feeds::playing_videos()
}

/// Whether the browser is still holding the call's audio back.
pub async fn call_audio_blocked(channel_id: i64) -> bool {
    call_media::audio_blocked(channel_id).await
}

/// The call's audio elements as JSON, for the robot hook.
pub fn call_audio_state(channel_id: i64) -> String {
    call_media::audio_state(channel_id)
}

/// Whether this tab's screen share in a voice channel was ended without the
/// app: by the browser's own "Stop sharing" bar, or with the shared window.
pub fn screen_share_ended(channel_id: i64) -> bool {
    call_media::screen_share_ended(channel_id)
}

pub async fn set_member_roles(server_id: i64, user_id: i64, role_ids: Vec<i64>) -> Result<(), String> {
    IdeaChatBackend::set_member_roles(server_id, user_id, role_ids).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn my_permissions(server_id: i64) -> Result<MyPermissions, String> {
    IdeaChatBackend::my_permissions(server_id).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn channel_overwrites(channel_id: i64) -> Result<Vec<Overwrite>, String> {
    IdeaChatBackend::channel_overwrites(channel_id).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn set_channel_overwrite(channel_id: i64, target: Target, allow: Permissions, deny: Permissions) -> Result<Vec<Overwrite>, String> {
    IdeaChatBackend::set_channel_overwrite(channel_id, target, allow, deny).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn set_everyone_permissions(server_id: i64, permissions: Permissions) -> Result<Permissions, String> {
    IdeaChatBackend::set_everyone_permissions(server_id, permissions).await
        .map_err(|e| crate::errors::friendly(&e))
}

// --- the call accessors ------------------------------------------------------

/// Everybody who is in a call now, by its channel.
pub fn voice_rosters() -> std::collections::HashMap<i64, Vec<discord_server::voice::VoiceUser>> {
    idea_chat::live::rosters_of(&idea_chat::live::snapshot())
}

pub async fn join_voice(channel_id: i64) -> Result<CallTicket, String> {
    IdeaChatBackend::join_voice(channel_id).await
        .map_err(|e| crate::errors::friendly(&e))
}

pub async fn leave_voice(channel_id: i64) -> Result<LeaveVoiceResult, String> {
    IdeaChatBackend::leave_voice(channel_id).await
        .map_err(|e| crate::errors::friendly(&e))
}

/// End this tab's call for an account that signs out, and forget what it set
/// for the people in it. The server hears of it by the live connection, which
/// closes too.
pub fn end_calls() {
    idea_chat::impl_voice::let_go();
    call_media::end();
}

/// What this tab sends into its call, and whether it plays what comes in.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VoiceFlags {
    pub muted: bool,
    pub deafened: bool,
    pub camera: bool,
    pub screen_share: bool,
}

impl VoiceFlags {
    /// Only what both send, and quiet where one of them is.
    pub fn least(self, other: VoiceFlags) -> VoiceFlags {
        VoiceFlags {
            muted: self.muted || other.muted,
            deafened: self.deafened || other.deafened,
            camera: self.camera && other.camera,
            screen_share: self.screen_share && other.screen_share,
        }
    }
}

/// Turn this tab's microphone and its playback off or on, in the call it is in
/// and in the next ones. Somebody deafened sends no voice either: the server
/// shows them to the others as muted.
pub fn hush(flags: VoiceFlags) {
    call_media::hush(flags.muted || flags.deafened, flags.deafened);
}

/// Start sending the camera, once the person has allowed the browser to.
/// Answers whether the call sends it now: it may have been left meanwhile.
pub async fn start_camera(channel_id: i64) -> Result<bool, String> {
    match call_media::set_camera(channel_id, true).await {
        Ok(()) => Ok(call_media::is_camera_on(channel_id)),
        Err(why) => Err(idea_chat::impl_voice::camera_trouble(&why)),
    }
}

/// Start sending the screen that the person picks in the browser's own dialog.
/// Answers false when they closed it without picking one.
pub async fn start_screen_share(channel_id: i64) -> Result<bool, String> {
    match call_media::set_screen_share(channel_id, true).await {
        Ok(()) => Ok(call_media::is_screen_sharing(channel_id)),
        Err(why) => match idea_chat::impl_voice::screen_trouble(&why, calls::has_screen_dialog()) {
            Some(why) => Err(why),
            None => Ok(false),
        },
    }
}

/// Stop sending the camera and the screen where `flags` have them off.
pub async fn stop_captures(channel_id: i64, flags: VoiceFlags) {
    if !flags.camera {
        let _ = call_media::set_camera(channel_id, false).await;
    }
    if !flags.screen_share {
        let _ = call_media::set_screen_share(channel_id, false).await;
    }
}

/// Tell the server, and by it everybody in the call, what this tab sends.
/// Doing so is up to [`hush`], [`start_camera`], [`start_screen_share`] and
/// [`stop_captures`].
pub async fn set_voice_flags(channel_id: i64, flags: VoiceFlags) -> Result<(), String> {
    let VoiceFlags { muted, deafened, camera, screen_share } = flags;
    IdeaChatBackend::set_voice_flags(channel_id, muted, deafened, camera, screen_share).await
        .map_err(|e| crate::errors::friendly(&e))
}

// --- per-person local volume (LOCAL ONLY, no server call) -------------------
// These never touch the trait: a remote's volume and a local mute are this
// tab's own playback state inside its live call session, so there is nothing
// to ask the backend. Keyed by RWND user id; the idea-chat call maps it to
// the relay numbers that user holds through the roster.

pub fn set_user_volume(channel_id: i64, user_id: i64, position: f32) -> Result<(), String> {
    call_media::set_user_volume(channel_id, user_id, position)
}

pub fn set_user_mute(channel_id: i64, user_id: i64, on: bool) -> Result<(), String> {
    call_media::set_user_mute(channel_id, user_id, on)
}

/// Be sent the pictures of the screens of only those `shown` in the call, and
/// the sound of only those `heard`; `passed` are the others who share one.
pub fn watch_streams(channel_id: i64, shown: &[i64], heard: &[i64], passed: &[i64]) {
    call_media::watch_streams(channel_id, shown, heard, passed)
}

/// How loud the sound of somebody's screen share is, on top of their volume.
pub fn set_stream_volume(channel_id: i64, user_id: i64, position: f32) {
    call_media::set_stream_volume(channel_id, user_id, position)
}

pub fn get_stream_volume(user_id: i64) -> f32 {
    call_media::get_stream_volume(user_id)
}

pub fn get_user_volume(channel_id: i64, user_id: i64) -> f32 {
    call_media::get_user_volume(channel_id, user_id)
}

pub fn get_user_muted(channel_id: i64, user_id: i64) -> bool {
    call_media::get_user_muted(channel_id, user_id)
}

/// This tab's whole local volume table, for the robot hook.
pub fn call_volume_state() -> String {
    call_media::volume_state()
}
