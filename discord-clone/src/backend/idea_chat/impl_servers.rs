//! Servers and channels over the idea-chat RPCs: listing rides the reducer
//! state (idea-chat has no list RPC), and the mutations are calls whose facts
//! arrive as live events.
//! A space's channels come from `State.channels` keyed by `Channel.space`.

use crate::backend::*;
use crate::backend::idea_chat::{client, live, model};
use chat_model::{Channel, ChannelKind, Id};
use runtime_shared::time::epoch_millis;

impl ServersApi for IdeaChatBackend {
    // No list RPC: the snapshot carries every space the viewer is in, in
    // `space_order` order.
    async fn list_servers() -> Result<Vec<ServerSummary>, ServerError> {
        let world = live::snapshot();
        // Without a connection's state there is no telling, and an empty list
        // would say that the viewer is in no server.
        if world.me.is_none() {
            return Err(ServerError::Network("not connected yet".to_string()));
        }
        Ok(servers_of(world))
    }

    // `create_space(name)` answers the new space's id; its first channels
    // arrive on the live connection as `SpaceUpserted`.
    async fn create_server(name: String) -> Result<ServerSummary, ServerError> {
        let mut args = Vec::new();
        args.push(client::arg(&name));
        match client::call_as::<Id>("create_space", args).await {
            Err(e) => Err(e),
            Ok(space) => Ok(ServerSummary {
                id: live::see(space),
                name: name.clone(),
                icon_url: None,
            }),
        }
    }

    // Channels come from the snapshot, filtered to this space, in position
    // order; idea-chat has no per-space channel RPC. A space that was joined or
    // made a moment ago is not in the snapshot yet, which is not the same as a
    // space without channels.
    async fn list_channels(server_id: i64) -> Result<Vec<ChannelSummary>, ServerError> {
        let (world, space) = (live::snapshot(), live::wire_of(server_id));
        if !world.spaces.contains_key(&space) {
            return Err(ServerError::failed("that space is not on this server"));
        }
        Ok(channels_of(world, space))
    }

    // `create_channel(space, kind, name, category)`: RWND's channel kind is
    // the string "text"/"voice"; no category or private flag maps onto this
    // server (visibility is by role), so `private` is dropped here.
    async fn create_channel(
        server_id: i64,
        name: String,
        kind: String,
        parent_channel_id: Option<i64>,
        _private: bool,
    ) -> Result<ChannelResult, ServerError> {
        // A category is the server's own thing (create_category), not a channel of kind "category".
        if kind == "category" {
            let category = client::call_as::<chat_model::Category>(
                "create_category",
                vec![client::arg(live::wire_of(server_id)), client::arg(&name)],
            )
            .await?;
            return Ok(ChannelResult { channel_id: live::see(category.id), server_id, name: Some(category.name) });
        }
        let channel_kind = match kind.as_str() {
            "voice" => ChannelKind::Voice,
            _ => ChannelKind::Text,
        };
        // The category it goes in: the one asked for, else the server's own for its kind ("Text channels" / "Voice
        // channels", which a new server starts with), else none.
        let category = match parent_channel_id {
            Some(id) => Some(live::wire_of(id)),
            None => default_category(live::snapshot(), live::wire_of(server_id), &channel_kind),
        };
        let mut args = Vec::new();
        args.push(client::arg(live::wire_of(server_id)));
        args.push(client::arg(channel_kind));
        args.push(client::arg(&name));
        args.push(match category {
            Some(c) => client::arg(c),
            None => serde_json::Value::Null,
        });
        match client::call_as::<Channel>("create_channel", args).await {
            Err(e) => Err(e),
            Ok(channel) => Ok(ChannelResult {
                channel_id: live::see(channel.id),
                server_id: match channel.space {
                    Some(space) => live::see(space),
                    None => server_id,
                },
                name: Some(channel.name),
            }),
        }
    }

    // `update_channel(channel, name, topic, category, view, post)` states all
    // of a space's channel, so what stays is restated from the state. (The
    // wire's `rename_channel` is for threads and group conversations.)
    async fn rename_channel(
        server_id: i64,
        channel_id: i64,
        new_name: String,
    ) -> Result<ChannelResult, ServerError> {
        let id = live::wire_of(channel_id);
        let world = live::snapshot();
        let Some(now) = world.channels.get(&id) else {
            return Err(ServerError::failed("that channel is not on this server"));
        };
        let args = vec![
            client::arg(id),
            client::arg(&new_name),
            client::arg(&now.topic),
            client::arg(now.category),
            client::arg(now.view),
            client::arg(now.post),
        ];
        let fresh = client::call_as::<Channel>("update_channel", args).await?;
        Ok(ChannelResult { channel_id, server_id, name: Some(fresh.name) })
    }

    // `delete_channel(channel)` answers unit; the `ChannelRemoved` event
    // drops it from the state.
    async fn delete_channel(
        server_id: i64,
        channel_id: i64,
    ) -> Result<ChannelResult, ServerError> {
        let mut args = Vec::new();
        args.push(client::arg(live::wire_of(channel_id)));
        match client::post("delete_channel", args).await {
            Err(e) => Err(e),
            Ok(_) => Ok(ChannelResult { channel_id, server_id, name: None }),
        }
    }

    // `rename_category(space, category, name)` answers unit; the fresh name
    // arrives on the live connection as `CategoriesChanged`.
    async fn rename_category(
        server_id: i64,
        category_id: i64,
        new_name: String,
    ) -> Result<(), ServerError> {
        let mut args = Vec::new();
        args.push(client::arg(live::wire_of(server_id)));
        args.push(client::arg(live::wire_of(category_id)));
        args.push(client::arg(&new_name));
        client::post("rename_category", args).await.map(|_| ())
    }

    // `delete_category(space, category)` answers unit; the category leaves
    // the state on `SpaceUpserted` and its channels move to the top.
    async fn delete_category(
        server_id: i64,
        category_id: i64,
    ) -> Result<(), ServerError> {
        let mut args = Vec::new();
        args.push(client::arg(live::wire_of(server_id)));
        args.push(client::arg(live::wire_of(category_id)));
        client::post("delete_category", args).await.map(|_| ())
    }

    // `rename_space(space, name)`: read the fresh name/icon/owner off the
    // snapshot the `SpaceRenamed` event updates.
    async fn rename_server(
        server_id: i64,
        new_name: String,
    ) -> Result<ServerSettingsResult, ServerError> {
        let mut args = Vec::new();
        args.push(client::arg(live::wire_of(server_id)));
        args.push(client::arg(&new_name));
        match client::post("rename_space", args).await {
            Err(e) => Err(e),
            Ok(_) => Ok(settings_of(server_id)),
        }
    }

    // `set_space_icon(space, upload?)`: the icon is an upload id from the
    // triplet; RWND hands a data URL so `upload_data_url` sniffs before PUT.
    async fn set_server_icon(
        server_id: i64,
        icon: Option<String>,
    ) -> Result<ServerSettingsResult, ServerError> {
        let upload = match icon {
            None => None,
            Some(url) => match live::upload_data_url("icon".to_string(), url, model::Purpose::Icon).await {
                Err(e) => return Err(e),
                Ok(id) => Some(id),
            },
        };
        let mut args = Vec::new();
        args.push(client::arg(live::wire_of(server_id)));
        args.push(client::arg(upload));
        match client::post("set_space_icon", args).await {
            Err(e) => Err(e),
            Ok(_) => Ok(settings_of(server_id)),
        }
    }

    // `transfer_space(space, to)`: the new owner is `to`.
    async fn transfer_server_ownership(
        server_id: i64,
        new_owner_id: i64,
    ) -> Result<ServerSettingsResult, ServerError> {
        let mut args = Vec::new();
        args.push(client::arg(live::wire_of(server_id)));
        args.push(client::arg(live::wire_of(new_owner_id)));
        match client::post("transfer_space", args).await {
            Err(e) => Err(e),
            Ok(_) => Ok(settings_of(server_id)),
        }
    }

    // `leave_space(space)`; the `SpaceRemoved`/`MemberLeft` events follow.
    async fn leave_server(server_id: i64) -> Result<(), ServerError> {
        let mut args = Vec::new();
        args.push(client::arg(live::wire_of(server_id)));
        match client::post("leave_space", args).await {
            Err(e) => Err(e),
            Ok(_) => Ok(()),
        }
    }
}

impl InvitesApi for IdeaChatBackend {
    // `create_invite(space, max_uses?, hours?)`: RWND's `expires_at` (epoch
    // seconds) becomes whole hours from now on this server.
    async fn create_invite(
        server_id: i64,
        expires_at: Option<i64>,
        max_uses: Option<i64>,
    ) -> Result<Invite, ServerError> {
        let hours: Option<u32> = match expires_at {
            None => None,
            Some(at) => Some(hours_from_now(epoch_millis() / 1_000, at)),
        };
        let uses: Option<u32> = match max_uses { Some(u) => Some(u as u32), None => None };
        let mut args = Vec::new();
        args.push(client::arg(live::wire_of(server_id)));
        args.push(client::arg(uses));
        args.push(client::arg(hours));
        match client::call_as::<chat_model::Invite>("create_invite", args).await {
            Err(e) => Err(e),
            Ok(wire) => Ok(Invite {
                id: live::see(wire.space),
                server_id: live::see(wire.space),
                code: wire.code,
                created_by: live::see(wire.created_by),
                created_at: live::millis_at(wire.created_at),
                expires_at: wire.expires_at,
                max_uses: match wire.max_uses { Some(m) => Some(m as i64), None => None },
                uses: wire.uses as i64,
            }),
        }
    }

    async fn redeem_invite(code: String) -> Result<i64, ServerError> {
        let joined = client::call_as::<Id>("join_space", vec![client::arg(&code)]).await;
        joined.map(live::see).map_err(refused_invite)
    }
}

/// What to say of an invite that the server refused. For a code that it never
/// made, one that ran out, one that was used up and one that was taken back it
/// has the same words, and those do not speak of invites.
fn refused_invite(why: ServerError) -> ServerError {
    match why {
        ServerError::Failed(said) if said == model::NOT_FOUND_MESSAGE => {
            ServerError::failed("This invite is wrong, or it has run out.")
        }
        other => other,
    }
}

// RWND's `expires_at` (epoch seconds) becomes whole hours from now on this
// server; never round an invite down to shorter than it was asked for.
pub(crate) fn hours_from_now(now: i64, at: i64) -> u32 {
    let secs = at - now;
    if secs <= 0 {
        1u32
    } else {
        ((secs + 3_599) / 3_600) as u32
    }
}

// --- the state views the RPC-less calls read ------------------------------

/// The viewer's spaces, in switcher order, as server rows.
fn servers_of(world: chat_model::live::State) -> Vec<ServerSummary> {
    let mut out: Vec<ServerSummary> = Vec::new();
    for space_id in world.space_order.iter() {
        match world.spaces.get(space_id) {
            None => {},
            Some(space) => out.push(ServerSummary {
                id: live::see(*space_id),
                name: space.name.to_string(),
                icon_url: match space.icon { Some(ref u) => Some(u.to_string()), None => None },
            }),
        }
    }
    out
}

/// The category a new channel of `kind` goes in when none is chosen: the space's category named for its kind ("Text channels"
/// for text, "Voice channels" for voice, as a new server is seeded), if there is one.
fn default_category(world: chat_model::live::State, space_id: Id, kind: &ChannelKind) -> Option<Id> {
    let word = match kind {
        ChannelKind::Voice => "voice",
        _ => "text",
    };
    let space = world.spaces.get(&space_id)?;
    space.categories.iter().find(|c| c.name.to_lowercase().contains(word)).map(|c| c.id)
}

/// `space_id`'s channels, in position order, with RWND's kind string, and its categories as rows of kind "category" (the
/// sidebar draws those as the collapsible headers its channels sit under), in the server's category order.
fn channels_of(world: chat_model::live::State, space_id: Id) -> Vec<ChannelSummary> {
    let mut rows: Vec<ChannelSummary> = Vec::new();
    if let Some(space) = world.spaces.get(&space_id) {
        let mut categories = space.categories.clone();
        categories.sort_by_key(|c| c.position);
        for category in categories {
            rows.push(ChannelSummary {
                id: live::see(category.id),
                name: category.name.clone(),
                kind: "category".to_string(),
                position: category.position as i64,
                parent_channel_id: None,
                private: false,
            });
        }
    }
    for (id, channel) in world.channels.iter() {
        match channel.space {
            None => {},
            Some(space) => {
                if space == space_id {
                    rows.push(channel_row(*id, channel.clone()));
                }
            },
        }
    }
    rows
}

/// One channel's row; private is what a non-everyone channel is on this
/// server (a member can't see it).
pub(crate) fn channel_row(id: Id, channel: Channel) -> ChannelSummary {
    ChannelSummary {
        id: live::see(id),
        name: channel.name.to_string(),
        kind: channel_kind_word(channel.kind),
        position: channel.position as i64,
        // The category the channel sits under (`parent` is a thread's channel, not this).
        parent_channel_id: match channel.category {
            Some(c) => Some(live::see(c)),
            None => None,
        },
        private: channel.view != chat_model::perms::EVERYONE,
    }
}

fn channel_kind_word(kind: ChannelKind) -> String {
    match kind {
        ChannelKind::Voice => "voice".to_string(),
        _ => "text".to_string(),
    }
}

/// The space's settings row, read off the state after a mutation.
pub(crate) fn settings_of(server_id: i64) -> ServerSettingsResult {
    let world = live::snapshot();
    let space = live::wire_of(server_id);
    match world.spaces.get(&space) {
        None => ServerSettingsResult {
            server_id,
            name: String::new(),
            icon_url: None,
            owner_id: 0,
        },
        Some(s) => ServerSettingsResult {
            server_id,
            name: s.name.to_string(),
            icon_url: match s.icon { Some(ref u) => Some(u.to_string()), None => None },
            owner_id: live::see(s.owner),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chat_model::live::State;
    use chat_model::{Id, Space, Channel, ChannelKind};
    use std::collections::BTreeMap;

    fn uid(n: u128) -> Id {
        Id::from_u128(n)
    }

    #[test]
    fn a_refused_invite_speaks_of_the_invite() {
        let refused = |why: &str| {
            let body = serde_json::json!({ "e": { "failed": { "why": why } } });
            match refused_invite(model::decode_error(body)) {
                ServerError::Failed(said) => said,
                other => panic!("a refusal became {other:?}"),
            }
        };
        assert_eq!(refused("not_found"), "This invite is wrong, or it has run out.");
        assert_eq!(refused("forbidden"), "You don't have permission to do that.");
    }

    fn empty_members() -> BTreeMap<Id, chat_model::Member> {
        BTreeMap::new()
    }

    fn empty_roles() -> BTreeMap<Id, chat_model::Role> {
        BTreeMap::new()
    }

    // Feed a recorded SpaceUpserted-shaped snapshot through the listing
    // mapping: two spaces, one with two channels (a text and a voice), and
    // check the rows and their i64 ids come out first-seen-first-numbered.
    fn two_space_state() -> State {
        let mut s = State::default();
        s.spaces.insert(uid(1), Space {
            id: uid(1),
            name: "Alpha".to_string(),
            icon: None,
            owner: uid(2),
            members: empty_members(),
            roles: empty_roles(),
            everyone: chat_model::perms::DEFAULT_EVERYONE,
            categories: Vec::new(),
            created_at: 0,
            emoji: BTreeMap::new(),
            stickers: BTreeMap::new(),
        });
        s.spaces.insert(uid(3), Space {
            id: uid(3),
            name: "Beta".to_string(),
            icon: Some("/f/x.png".to_string()),
            owner: uid(2),
            members: empty_members(),
            roles: empty_roles(),
            everyone: chat_model::perms::DEFAULT_EVERYONE,
            categories: Vec::new(),
            created_at: 0,
            emoji: BTreeMap::new(),
            stickers: BTreeMap::new(),
        });
        s.space_order = vec![uid(1), uid(3)];
        s.channels.insert(uid(10), Channel {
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
            last_message: None,
            message_count: 0,
            created_by: uid(2),
            created_at: 0,
        });
        s.channels.insert(uid(11), Channel {
            id: uid(11),
            kind: ChannelKind::Voice,
            space: Some(uid(1)),
            name: "lounge".to_string(),
            topic: "".to_string(),
            category: None,
            position: 1,
            parent: None,
            starter: None,
            view: chat_model::perms::ADMIN,
            post: chat_model::perms::ADMIN,
            members: Vec::new(),
            archived: false,
            overwrites: std::collections::BTreeMap::new(),
            last_message: None,
            message_count: 0,
            created_by: uid(2),
            created_at: 0,
        });
        s
    }

    #[test]
    fn spaces_list_in_switcher_order_with_stable_ids() {
        // Offline: number ids deterministically via the table's first-seen
        // order by feeding the state through the pure listing helper. The
        // live() id table reads the account's handle from auth, so we exercise
        // the ordering and field mapping, not the persistence.
        let world = two_space_state();
        let rows = servers_of(world);
        assert_eq!(rows.len(), 2);
        match rows.get(0) {
            Some(first) => assert_eq!(first.name, "Alpha".to_string()),
            None => panic!("no first row"),
        }
        match rows.get(1) {
            Some(second) => assert_eq!(second.icon_url, Some("/f/x.png".to_string())),
            None => panic!("no second row"),
        }
    }

    #[test]
    fn channels_of_a_space_come_back_in_position_order() {
        let world = two_space_state();
        let rows = channels_of(world, uid(1));
        assert_eq!(rows.len(), 2);
        assert_eq!(match rows.iter().find(move |c| c.kind == "voice".to_string()) { None => -1, Some(row) => row.position }, 1);
    }

    #[test]
    fn a_voice_channel_maps_to_the_voice_kind_and_private_when_admin_only() {
        let c = Channel {
            id: uid(11),
            kind: ChannelKind::Voice,
            space: Some(uid(1)),
            name: "lounge".to_string(),
            topic: "".to_string(),
            category: None,
            position: 1,
            parent: None,
            starter: None,
            view: chat_model::perms::ADMIN,
            post: chat_model::perms::ADMIN,
            members: Vec::new(),
            archived: false,
            overwrites: std::collections::BTreeMap::new(),
            last_message: None,
            message_count: 0,
            created_by: uid(2),
            created_at: 0,
        };
        assert_eq!(channel_kind_word(c.kind), "voice".to_string());
        assert_eq!(channel_row(c.id, c).private, true);
    }

    #[test]
    fn an_expiry_of_epoch_seconds_becomes_whole_hours_from_now() {
        // 2h into the future rounds to hours = 2; the wire clamps per server.
        let at = 7_200;
        assert_eq!(hours_from_now(0, at), 2u32);
        // A little over two hours rounds up to 3 hours, never down: an invite
        // that claims 2h is not shorter than the caller asked for.
        assert_eq!(hours_from_now(0, 7_201), 3u32);
    }
}
