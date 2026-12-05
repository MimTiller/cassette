//! Direct messages: a DM is a channel on this server (`Direct`/`Group` kinds
//! outside any space), so `open_direct`/`create_group` answer channels and the
//! roster rides the snapshot. A sticker send rides `send` too; the server
//! refuses a sticker that is not one of the space's, which a DM never has.

use crate::backend::*;
use crate::backend::idea_chat::{client, emoji, live};
use chat_model::live::State;
use chat_model::{Channel, ChannelKind, Id, Message};
use discord_server::dms::{DmParticipant};
use serde_json::Value;

impl DmsApi for IdeaChatBackend {
    // No list RPC: DM channels appear in the snapshot with no space.
    async fn list_dms() -> Result<Vec<Dm>, ServerError> {
        Ok(dms_of(live::snapshot()))
    }

    // `open_direct(with)` answers the conversation's channel.
    async fn start_dm(user_id: i64) -> Result<Dm, ServerError> {
        let mut args = Vec::new();
        args.push(client::arg(live::wire_of(user_id)));
        match client::call_as::<Channel>("open_direct", args).await {
            Err(e) => Err(e),
            Ok(channel) => Ok(dm_of(channel)),
        }
    }

    // A DM is a channel: `send(channel, body, reply?, attachments, sticker)`;
    // a sticker must be one of the space's, so a DM's sticker is refused by the
    // server, and an empty body with a sticker sends there.
    async fn send_dm_message(channel_id: i64, content: String, sticker_id: Option<i64>) -> Result<SendDmMessageResult, ServerError> {
        let mut args = Vec::new();
        args.push(client::arg(live::wire_of(channel_id)));
        args.push(client::arg(&content));
        args.push(Value::Null);
        args.push(client::arg(Vec::<chat_model::Message>::new()));
        args.push(match sticker_id {
            Some(id) => client::arg(live::wire_of(id)),
            None => Value::Null,
        });
        match client::call_as::<Message>("send", args).await {
            Err(e) => Err(e),
            Ok(message) => Ok(SendDmMessageResult {
                message: dm_message_of(message, &live::snapshot()),
            }),
        }
    }

    // `history(channel, Window::Latest)` answers the newest page.
    async fn list_dm_messages(channel_id: i64, limit: Option<i64>) -> Result<Vec<DmMessage>, ServerError> {
        let page = match live::history(channel_id, None).await {
            Err(e) => return Err(e),
            Ok(page) => page,
        };
        let world = live::snapshot();
        let mut out: Vec<DmMessage> = Vec::new();
        for message in page.messages.iter() {
            out.push(dm_message_of(message.clone(), &world));
        }
        match limit {
            None => Ok(out),
            Some(n) => {
                let mut kept: Vec<DmMessage> = Vec::new();
                let start = if (n as i64) < (out.len() as i64) { (out.len() as i64) - n } else { 0 };
                for (index, row) in out.iter().enumerate() {
                    if index as i64 >= start {
                        kept.push(row.clone());
                    }
                }
                Ok(kept)
            },
        }
    }

    // `create_group(with, name)` answers the group channel.
    async fn create_group_dm(user_ids: Vec<i64>, name: String) -> Result<Dm, ServerError> {
        let mut with: Vec<Id> = Vec::new();
        for user_id in user_ids.iter() {
            with.push(live::wire_of(*user_id));
        }
        let mut args = Vec::new();
        args.push(client::arg(with));
        args.push(client::arg(&name));
        match client::call_as::<Channel>("create_group", args).await {
            Err(e) => Err(e),
            Ok(channel) => Ok(dm_of(channel)),
        }
    }

    // `add_to_group(group, add)` answers the fresh channel.
    async fn add_group_dm_member(dm_id: i64, user_id: i64) -> Result<Dm, ServerError> {
        let mut args = Vec::new();
        args.push(client::arg(live::wire_of(dm_id)));
        args.push(client::arg(live::wire_of(user_id)));
        match client::call_as::<Channel>("add_to_group", args).await {
            Err(e) => Err(e),
            Ok(channel) => Ok(dm_of(channel)),
        }
    }

    // `leave_group(group)` drops the caller from it (the wire has no verb
    // that removes an arbitrary member from someone else's group), so a
    // remove naming anyone else is refused here without posting anything.
    async fn remove_group_dm_member(dm_id: i64, user_id: i64) -> Result<(), ServerError> {
        if !leave_is_own(&live::snapshot(), user_id) {
            return Err(ServerError::failed("you can only leave a group you're in; you can't remove another member"));
        }
        let mut args = Vec::new();
        args.push(client::arg(live::wire_of(dm_id)));
        match client::post("leave_group", args).await {
            Err(e) => Err(e),
            Ok(_) => Ok(()),
        }
    }

    // `update_channel(channel, name, topic, category, view, post)` answers the
    // fresh channel; only the name is the rename's, the rest is restated
    // unchanged from the state.
    async fn rename_group_dm(dm_id: i64, name: String) -> Result<Dm, ServerError> {
        let world = live::snapshot();
        let channel = live::wire_of(dm_id);
        let (topic, view, post) = match world.channels.get(&channel) {
            None => ("".to_string(), 0, 0),
            Some(found) => (found.topic.clone(), found.view, found.post),
        };
        let mut args = Vec::new();
        args.push(client::arg(channel));
        args.push(client::arg(&name));
        args.push(client::arg(&topic));
        args.push(Value::Null);
        args.push(client::arg(view));
        args.push(client::arg(post));
        match client::call_as::<Channel>("update_channel", args).await {
            Err(e) => Err(e),
            Ok(fresh) => Ok(dm_of(fresh)),
        }
    }
}

// --- the DM shapes, built from the channel/message vocab -------------------

/// Whether a `leave_group` post for `user_id` is the caller leaving: the wire
/// id of the UI id matched against the snapshot's viewer. Anyone else is
/// refused before anything goes on the wire.
pub(crate) fn leave_is_own(world: &State, user_id: i64) -> bool {
    match world.me.as_ref() {
        Some(me) => live::see(me.user.id) == user_id,
        None => false,
    }
}

/// One DM channel as RWND's `Dm`: participants from its member ids.
pub(crate) fn dm_of(channel: Channel) -> Dm {
    let world = live::snapshot();
    let mut participants: Vec<DmParticipant> = Vec::new();
    for user_id in channel.members.iter() {
        match world.users.get(&user_id) {
            None => {},
            Some(user) => participants.push(DmParticipant {
                user_id: live::see(*user_id),
                username: user.handle.clone(),
                display_name: live::display_of(user.clone()),
                avatar_url: user.avatar.clone(),
                avatar_decoration: user.avatar_decoration.clone(),
            }),
        }
    }
    Dm {
        channel_id: live::see(channel.id),
        created_at: live::millis_at(channel.created_at),
        participants: participants,
        is_group: channel.kind == ChannelKind::Group,
        name: match channel.name.is_empty() {
            true => None,
            false => Some(channel.name),
        },
        owner_id: Some(live::see(channel.created_by)),
    }
}

/// One wire message as RWND's `DmMessage`: the body comes back readable — a
/// `<@uuid>` token becomes the person's name, like `message_row` does.
pub(crate) fn dm_message_of(message: Message, world: &State) -> DmMessage {
    let author_name = match world.users.get(&message.author) {
        None => live::see(message.author).to_string(),
        Some(found) => found.handle.clone(),
    };
    let author_avatar = match world.users.get(&message.author) {
        None => None,
        Some(found) => found.avatar.clone(),
    };
    DmMessage {
        message_id: live::see(message.id),
        channel_id: live::see(message.channel),
        author_id: live::see(message.author),
        author_username: author_name,
        author_avatar: author_avatar,
        // The client registers what the frame says; "none" here would erase the decoration the roster gave.
        author_decoration: world.users.get(&message.author).and_then(|found| found.avatar_decoration.clone()),
        content: live::readable_body(&message.body, &world),
        created_at: live::millis_at(message.at),
        edited_at: match message.edited_at {
            Some(at) => Some(live::millis_at(at)),
            None => None,
        },
        sticker: match message.sticker {
            Some(sticker) => emoji::sticker_copy(&world, sticker),
            None => None,
        },
    }
}

/// The DM channels in the snapshot: `Direct`/`Group` kinds with no space.
pub(crate) fn dms_of(world: chat_model::live::State) -> Vec<Dm> {
    let mut out: Vec<Dm> = Vec::new();
    for (id, channel) in world.channels.iter() {
        let _ = id;
        match channel.space {
            Some(space) => {
                let _ = space;
            },
            None => {
                if channel.kind == ChannelKind::Direct || channel.kind == ChannelKind::Group {
                    out.push(dm_of(channel.clone()));
                }
            },
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chat_model::{Channel, ChannelKind, Id};
    use chat_model::live::State;

    fn uid(n: u128) -> Id {
        Id::from_u128(n)
    }

    fn blank(kind: ChannelKind, space: Option<Id>, name: String, members: Vec<Id>) -> Channel {
        Channel {
            id: uid(11),
            kind: kind,
            space: space,
            name: name,
            topic: "".to_string(),
            category: None,
            position: 0,
            parent: None,
            starter: None,
            view: 0,
            post: 0,
            members: members,
            archived: false,
            overwrites: std::collections::BTreeMap::new(),
            last_message: None,
            message_count: 0,
            created_by: uid(2),
            created_at: 0,
        }
    }

    #[test]
    fn only_direct_and_group_channels_outside_a_space_are_dms() {
        // Feed a snapshot-shaped state with one space channel, one Direct and
        // one Group channel; only the last two are DMs.
        let mut s = State::default();
        let direct = blank(ChannelKind::Direct, None, "".to_string(), vec![uid(7)]);
        let group = blank(ChannelKind::Group, None, "crew".to_string(), vec![uid(7), uid(8)]);
        let spacey = blank(ChannelKind::Text, Some(uid(1)), "general".to_string(), Vec::new());
        s.channels.insert(uid(20), direct.clone());
        s.channels.insert(uid(21), group.clone());
        s.channels.insert(uid(22), spacey.clone());
        assert_eq!(dms_of(s).len(), 2);
        assert_eq!(dm_of(direct).is_group, false);
        assert_eq!(dm_of(group).is_group, true);
        assert_eq!(dm_of(spacey).name, Some("general".to_string()));
    }

    #[test]
    fn a_dm_row_names_the_person_behind_a_mention_token() {
        // The mapping is pure over the message and the state: a `<@uuid>` body
        // comes back as `@handle`; a token the state cannot name stays raw.
        let mut world = State::default();
        world.users.insert(uid(7), chat_model::User { id: uid(7), handle: "al".to_string(), display_name: "Al".to_string(), avatar: None, bio: "".to_string(), avatar_decoration: None, profile_effect: None });
        let message = Message {
            id: uid(100),
            channel: uid(11),
            author: uid(7),
            kind: chat_model::MessageKind::Text,
            body: format!("hi <@{}>", uid(7)),
            attachments: Vec::new(),
            reply_to: None,
            reactions: Vec::new(),
            thread: None,
            mentions: Vec::new(),
            mentions_everyone: false,
            sticker: None,
            mention_roles: Vec::new(),
            at: 1_700_000_000_000,
            edited_at: None,
        };
        assert_eq!(dm_message_of(message.clone(), &world).content, "hi @al".to_string());
        let gone = uid(99);
        let raw = Message { body: format!("hi <@{}>", gone), ..message.clone() };
        assert_eq!(dm_message_of(raw.clone(), &world).content, raw.body.clone());
    }

    #[test]
    fn an_empty_name_stays_unnamed_on_the_wire() {
        assert_eq!(dm_of(blank(ChannelKind::Direct, None, "".to_string(), vec![uid(7)])).name, None);
    }

    #[test]
    fn a_leave_is_own_id_and_another_member_is_refused() {
        // The refusal check is pure: the viewer's id is the only one a
        // `leave_group` post may name; a member who is not the viewer is not.
        let mut world = State::default();
        world.me = Some(chat_model::Me {
            user: chat_model::User { id: uid(7), handle: "me".to_string(), display_name: "Me".to_string(), avatar: None, bio: "".to_string(), avatar_decoration: None, profile_effect: None },
            email: "".to_string(),
            status: chat_model::Status::default(),
        });
        let mine = live::see(uid(7));
        assert_eq!(leave_is_own(&world, mine), true);
        assert_eq!(leave_is_own(&world, mine + 1), false);
        // A snapshot with no viewer (the empty state) names no one.
        assert_eq!(leave_is_own(&State::default(), live::see(uid(7))), false);
    }
}
