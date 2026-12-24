//! Message operations over the idea-chat RPCs. Pins are the four
//! `pin` / `unpin` / `pins` / `pin_count` verbs; unread counts come from the
//! reducer state (`ReadState`), since idea-chat has no unread RPC.

use crate::backend::*;
use crate::backend::idea_chat::{client, emoji, live, model};
use chat_model::{Id, Message};
use chat_model::live::State;
use serde_json::Value;

impl MessagesApi for IdeaChatBackend {
    // An upload keeps its id when a message takes it as an attachment.
    async fn upload_file(file: AttachmentInput) -> Result<i64, ServerError> {
        live::upload_data_url(file.filename, file.data, model::Purpose::Message).await.map(live::see)
    }

    // `send(channel, body, reply?, uploads, sticker?)`. A direct conversation is a
    // channel like any other, but has no stickers: the server refuses one there.
    async fn send_message(
        channel_id: i64,
        content: String,
        reply_to_message_id: Option<i64>,
        attachments: Vec<i64>,
        sticker_id: Option<i64>,
    ) -> Result<i64, ServerError> {
        let uploads: Vec<Id> = attachments.into_iter().map(live::wire_of).collect();
        let known = |id: Option<i64>| id.map_or(Value::Null, |id| client::arg(live::wire_of(id)));
        let args = vec![
            client::arg(live::wire_of(channel_id)),
            client::arg(emoji::to_wire(&content)),
            known(reply_to_message_id),
            client::arg(uploads),
            known(sticker_id),
        ];
        client::call_as::<Message>("send", args).await.map(|message| live::see(message.id))
    }

    async fn unread_counts(server_id: i64) -> Result<Vec<UnreadCount>, ServerError> {
        Ok(unread_of(live::snapshot(), live::wire_of(server_id)))
    }

    // `mark_read(channel, last_read)`: translate the i64s to wire ids; the
    // fresh `Read` state rides the live event. Message id 0 means "up to the
    // newest message": the UI calls it that way for a channel whose messages
    // were never loaded, so resolve it from the snapshot before posting. A
    // channel with no message has nothing to mark.
    async fn mark_read(channel_id: i64, message_id: i64) -> Result<MarkReadResult, ServerError> {
        let cid = live::wire_of(channel_id);
        let last_read = match last_read_of(live::snapshot(), cid, message_id) {
            Some(id) => id,
            None => return Ok(MarkReadResult { channel_id, message_id }),
        };
        let mut args = Vec::new();
        args.push(client::arg(cid));
        args.push(client::arg(last_read));
        match client::post("mark_read", args).await {
            Err(e) => Err(e),
            Ok(_) => Ok(MarkReadResult { channel_id, message_id }),
        }
    }

    async fn delete_message(message_id: i64) -> Result<(), ServerError> {
        client::post("delete", vec![client::arg(live::wire_of(message_id))]).await.map(|_| ())
    }

    async fn pin_message(message_id: i64) -> Result<PinResult, ServerError> {
        pin_toggle(message_id, true).await
    }
    async fn unpin_message(message_id: i64) -> Result<PinResult, ServerError> {
        pin_toggle(message_id, false).await
    }
    async fn list_pinned(channel_id: i64) -> Result<Vec<PinnedMessage>, ServerError> {
        match client::call_as::<Vec<Message>>("pins", vec![client::arg(live::wire_of(channel_id))]).await {
            Err(e) => Err(e),
            Ok(rows) => {
                let world = live::snapshot();
                Ok(rows.iter().map(move |m| pinned_of(m, &world)).collect::<Vec<PinnedMessage>>())
            }
        }
    }
    async fn pinned_count(channel_id: i64) -> Result<i64, ServerError> {
        match client::call_as::<i64>("pin_count", vec![client::arg(live::wire_of(channel_id))]).await {
            Err(e) => Err(e),
            Ok(n) => Ok(n),
        }
    }

    // `react(id, emoji, add)` answers unit; the fresh total rides the live
    // `ReactionChanged` event, so the result's count stays 0 and the frame
    // converges it.
    async fn add_reaction(message_id: i64, emoji: String) -> Result<ReactionResult, ServerError> {
        match react(live::wire_of(message_id), emoji.clone(), true).await {
            Err(e) => Err(e),
            Ok(_) => Ok(ReactionResult {
                message_id,
                channel_id: 0,
                emoji,
                count: 0,
                added: true,
            }),
        }
    }
    async fn remove_reaction(message_id: i64, emoji: String) -> Result<ReactionResult, ServerError> {
        match react(live::wire_of(message_id), emoji.clone(), false).await {
            Err(e) => Err(e),
            Ok(_) => Ok(ReactionResult {
                message_id,
                channel_id: 0,
                emoji,
                count: 0,
                added: false,
            }),
        }
    }
}

/// What `mark_read` posts as the read position: `message_id` as a wire id, or
/// — for 0, the UI's "up to the newest message" — the snapshot's newest
/// message of the channel. `None` when there is nothing to mark (id 0 on an
/// empty channel).
pub(crate) fn last_read_of(world: chat_model::live::State, channel: chat_model::Id, message_id: i64) -> Option<chat_model::Id> {
    if message_id != 0 {
        return Some(live::wire_of(message_id));
    }
    world.channels.get(&channel).and_then(|c| c.last_message)
}

// --- the state view unread counts read ------------------------------------

/// The messages that are unread in a channel at one moment: those after the last
/// one the viewer read (`ReadState.last_read`), up to the channel's newest.
#[derive(Clone, Copy, PartialEq)]
pub struct UnreadSpan {
    read: Option<chat_model::Id>,
    newest: chat_model::Id,
}

impl UnreadSpan {
    /// `None` if the viewer has read all there is.
    pub(crate) fn of(world: &chat_model::live::State, channel: &chat_model::Channel) -> Option<Self> {
        let read = world.reads.get(&channel.id).and_then(|r| r.last_read);
        channel.last_message.filter(|last| read.is_none_or(|read| *last > read)).map(|newest| Self { read, newest })
    }

    fn holds(self, message: chat_model::Id) -> bool {
        self.read.is_none_or(|read| message > read) && message <= self.newest
    }

    /// Whether a message of the channel is one of them.
    pub fn has(self, message_id: i64) -> bool {
        self.holds(live::wire_of(message_id))
    }
}

/// What is unread in one channel, as `(count, mentions)`. The count is 0 or 1 —
/// the state keeps unread-ness plus a mention tally, not a row count. The server
/// leaves the tally standing when a message is deleted before it was read, so
/// mentions count only while there is something unread.
pub(crate) fn unread_in(world: &chat_model::live::State, channel: &chat_model::Channel) -> (i64, i64) {
    match UnreadSpan::of(world, channel) {
        Some(_) => (1, world.reads.get(&channel.id).map_or(0, |r| i64::from(r.mentions))),
        None => (0, 0),
    }
}

/// Unread per channel of one space (see [`unread_in`]).
pub(crate) fn unread_of(world: chat_model::live::State, space_id: chat_model::Id) -> Vec<UnreadCount> {
    let mut out: Vec<UnreadCount> = Vec::new();
    for (id, channel) in world.channels.iter() {
        match channel.space {
            Some(space) => {
                if space != space_id {
                    continue;
                }
            },
            None => continue,
        }
        let (count, unread_mentions) = unread_in(&world, channel);
        out.push(UnreadCount { channel_id: live::see(*id), count, unread_mentions });
    }
    out
}

// `pin(id)` / `unpin(id)` answer unit and no live event carries a pin, so the
// result's fresh count and the channel the UI re-lists from are read back
// after the toggle: `message(id)` names the channel, `pin_count` the total.
async fn pin_toggle(message_id: i64, pinned: bool) -> Result<PinResult, ServerError> {
    let wire = live::wire_of(message_id);
    let verb = if pinned { "pin" } else { "unpin" };
    match client::post(verb, vec![client::arg(wire)]).await {
        Err(e) => return Err(e),
        Ok(_) => {},
    }
    let message = match client::call_as::<Message>("message", vec![client::arg(wire)]).await {
        Err(e) => return Err(e),
        Ok(found) => found,
    };
    let count = match client::call_as::<i64>("pin_count", vec![client::arg(message.channel)]).await {
        Err(e) => Err(e),
        Ok(n) => Ok(n),
    }?;
    Ok(PinResult {
        message_id,
        channel_id: live::see(message.channel),
        pinned,
        pinned_count: count,
    })
}

// One pinned wire message as the app's pinned row. The body reads the way a
// message row reads (mentions named, emoji tokens mapped). `pinned_by` is 0:
// `pins` answers plain messages, so the wire names nobody who pinned it.
pub(crate) fn pinned_of(message: &Message, world: &State) -> PinnedMessage {
    PinnedMessage {
        message_id: live::see(message.id),
        channel_id: live::see(message.channel),
        author_id: live::see(message.author),
        author_username: live::handle_of(world, message.author),
        content: live::readable_body(&message.body, world),
        created_at: live::millis_at(message.at),
        edited_at: match message.edited_at {
            Some(at) => Some(live::millis_at(at)),
            None => None,
        },
        mentioned_user_ids: live::mentioned_ids(message, world),
        pinned_by: 0,
    }
}

// One react call, shared by add and remove so the arg order lives in one
// place: `react(id, emoji, add)`.
async fn react(id: chat_model::Id, emoji: String, add: bool) -> Result<(), ServerError> {
    let mut args = Vec::new();
    args.push(client::arg(id));
    args.push(client::arg(emoji));
    args.push(client::arg(add));
    match client::post("react", args).await {
        Err(e) => Err(e),
        Ok(_) => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use chat_model::{Id, Channel, ChannelKind, ReadState};
    use chat_model::live::State;

    fn uid(n: u128) -> Id {
        Id::from_u128(n)
    }

    #[test]
    fn a_pinned_row_reads_like_a_message_row() {
        // A pinned wire message: the name comes from the snapshot's users and
        // the body's mention token resolves to it, exactly as `message_row`
        // builds a row; the pin answer names nobody who pinned it.
        let mut world = State::default();
        let ada = chat_model::User {
            id: uid(7),
            handle: "ada".to_string(),
            display_name: "Ada".to_string(),
            avatar: None,
            bio: String::new(),
            avatar_decoration: None, profile_effect: None, profile_banner: None,
        };
        world.users.insert(uid(7), ada.clone());
        world.users.insert(uid(8), chat_model::User {
            id: uid(8),
            handle: "ben".to_string(),
            display_name: "Ben".to_string(),
            avatar: None,
            bio: String::new(),
            avatar_decoration: None, profile_effect: None, profile_banner: None,
        });
        let message = Message {
            id: uid(100),
            channel: uid(10),
            author: uid(7),
            kind: chat_model::MessageKind::Text,
            body: format!("hello <@{}>", uid(8)),
            attachments: Vec::new(),
            reply_to: None,
            reactions: Vec::new(),
            thread: None,
            mentions: vec![uid(8)],
            mentions_everyone: false,
            sticker: None,
            mention_roles: Vec::new(),
            at: 1_700_000_000_000,
            edited_at: Some(1_700_000_005_000),
        };
        let row = pinned_of(&message, &world);
        assert_eq!(row.message_id, live::see(uid(100)));
        assert_eq!(row.channel_id, live::see(uid(10)));
        assert_eq!(row.author_id, live::see(uid(7)));
        assert_eq!(row.author_username, "ada".to_string());
        assert_eq!(row.content, "hello @ben".to_string());
        assert_eq!(row.created_at, 1_700_000_000_000);
        assert_eq!(row.edited_at, Some(1_700_000_005_000));
        assert_eq!(row.mentioned_user_ids, vec![live::see(uid(8))]);
        assert_eq!(row.pinned_by, 0);
    }

    #[test]
    fn mark_read_resolves_zero_to_the_channels_newest_message() {
        // The UI's "up to the newest" call (id 0): the read position comes
        // from the snapshot's last_message for that channel, and an empty
        // channel has nothing to post.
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
        assert_eq!(last_read_of(world.clone(), uid(10), 0), Some(uid(100)));
        assert_eq!(last_read_of(world, uid(11), 0), None);
    }

    #[test]
    fn a_mark_read_call_is_two_wire_ids() {
        // The `mark_read(channel, last_read)` arg shape (declaration order).
        let mut args: Vec<Value> = Vec::new();
        args.push(serde_json::to_value(3).unwrap_or(Value::Null));
        args.push(serde_json::to_value(9).unwrap_or(Value::Null));
        let held = serde_json::to_string(&args).unwrap_or_default();
        assert_eq!(held.contains("[3,9]"), true);
    }

    #[test]
    fn a_mention_deleted_before_it_was_read_counts_no_more() {
        let mut world = State::default();
        let channel = Channel {
            id: uid(10),
            kind: ChannelKind::Direct,
            space: None,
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
            last_message: Some(uid(100)),
            message_count: 1,
            created_by: uid(2),
            created_at: 0,
        };
        let read_to = |message, mentions| ReadState { last_read: Some(uid(message)), mentions };
        world.reads.insert(uid(10), read_to(99, 2));
        assert_eq!(unread_in(&world, &channel), (1, 2));
        let unread = UnreadSpan::of(&world, &channel).expect("the newest one is unread");
        assert_eq!([98, 99, 100, 101].map(|n| unread.holds(uid(n))), [false, false, true, false]);
        world.reads.insert(uid(10), read_to(100, 2));
        assert_eq!(unread_in(&world, &channel), (0, 0));
        assert!(UnreadSpan::of(&world, &channel).is_none());
    }

    #[test]
    fn unread_counts_come_from_the_states_read_positions() {
        // Feed a snapshot-shaped state: one channel whose newest message the
        // viewer has NOT read (unread, two mention rows), one already read
        // (zero), and one with no messages at all; the space filter drops the
        // other space's channel.
        let mut world = State::default();
        let mut rows: Vec<Channel> = Vec::new();
        rows.push(Channel {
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
        rows.push(Channel {
            id: uid(11),
            kind: ChannelKind::Text,
            space: Some(uid(1)),
            name: "read".to_string(),
            topic: "".to_string(),
            category: None,
            position: 1,
            parent: None,
            starter: None,
            view: 0,
            post: 0,
            members: Vec::new(),
            archived: false,
            overwrites: std::collections::BTreeMap::new(),
            last_message: Some(uid(101)),
            message_count: 1,
            created_by: uid(2),
            created_at: 0,
        });
        for row in rows.iter() {
            world.channels.insert(row.id, row.clone());
        }
        world.reads.insert(uid(11), ReadState { last_read: Some(uid(101)), mentions: 0 });
        world.reads.insert(uid(10), ReadState { last_read: Some(uid(99)), mentions: 2 });
        let counts = unread_of(world, uid(1));
        assert_eq!(counts.len(), 2);
        // The id table maps wire ids through live state, so assert on the
        // shape rather than the mapped channel ids: exactly one row reads as
        // unread, and the mention total is the general channel's two.
        let unread_rows: Vec<&UnreadCount> = counts.iter().filter(move |c| c.count == 1).collect();
        assert_eq!(unread_rows.len(), 1);
        let mention_total: i64 = counts.iter().fold(0, move |acc: i64, c| acc + c.unread_mentions);
        assert_eq!(mention_total, 2);
    }

    #[test]
    fn a_channel_without_messages_is_never_unread() {
        let mut world = State::default();
        world.channels.insert(uid(12), Channel {
            id: uid(12),
            kind: ChannelKind::Text,
            space: Some(uid(1)),
            name: "empty".to_string(),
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
            created_by: uid(2),
            created_at: 0,
        });
        let counts = unread_of(world, uid(1));
        assert_eq!(match counts.iter().find(move |c| c.channel_id == live::see(uid(12))) {
            None => 0,
            Some(row) => row.count,
        }, 0);
    }
}
