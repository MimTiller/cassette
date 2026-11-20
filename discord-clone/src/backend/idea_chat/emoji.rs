//! Custom emoji and stickers over idea-chat's `spaces` verbs: the records
//! live in the space snapshot, images go through the same upload triplet an
//! attachment does, and the `EmojiChanged` / `StickersChanged` events keep
//! the snapshot fresh for the picker and the `:name:` completion.
//!
//! Permission: RWND's screens gate the Upload/Delete controls on
//! `Manage Expressions`, which maps from idea-chat's bit 24 through
//! `perms_map` — see `perms_map.rs` for the shared table.

use crate::backend::*;
use crate::backend::idea_chat::{client, live, model};
use chat_model::Id;
use chat_model::expressions::Emoji;
use crate::backend::idea_chat::live::upload_data_url;
/// A `ServerEmoji`'s image is a `/media/…` path; idea-chat serves an upload's
/// bytes at `/f/<key>`, so `media_url` turns that path into an absolute URL
/// for the browser.
pub(crate) fn server_emoji_of(space: Id, emoji: Emoji) -> ServerEmoji {
    ServerEmoji {
        id: live::see(emoji.id),
        server_id: live::see(space),
        name: emoji.name,
        image: live::file_url(emoji.upload),
    }
}

impl EmojiApi for IdeaChatBackend {
    // `list_emoji(space)` reads the snapshot's records, membership only.
    async fn list_server_emoji(server_id: i64) -> Result<Vec<ServerEmoji>, ServerError> {
        let space = live::wire_of(server_id);
        let mut args = Vec::new();
        args.push(client::arg(space));
        match client::call_as::<Vec<Emoji>>("list_emoji", args).await {
            Err(e) => Err(e),
            Ok(emoji) => Ok(emoji.into_iter().map(move |e| server_emoji_of(space, e)).collect()),
        }
    }

    // `create_emoji(space, name, upload)`: the image rides the upload triplet
    // (purpose `emoji`, cap 256 KiB — the server's refusal names the limit),
    // then the fresh emoji's upload is claimed by the record and never swept.
    async fn upload_emoji(server_id: i64, name: String, data_url: String) -> Result<ServerEmoji, ServerError> {
        let space = live::wire_of(server_id);
        match upload_data_url(name.clone(), data_url, model::Purpose::Emoji).await {
            Err(e) => Err(e),
            Ok(upload) => {
                let mut args = Vec::new();
                args.push(client::arg(space));
                args.push(client::arg(&name));
                args.push(client::arg(upload));
                match client::call_as::<Emoji>("create_emoji", args).await {
                    Err(e) => Err(e),
                    Ok(emoji) => Ok(server_emoji_of(space, emoji)),
                }
            },
        }
    }

    // `rename_emoji(space, emoji, name)` answers unit; the fresh record is
    // read off the snapshot that the `EmojiChanged` event just updated.
    async fn rename_emoji(emoji_id: i64, name: String) -> Result<ServerEmoji, ServerError> {
        let emoji_wire = live::wire_of(emoji_id);
        match space_of_emoji(live::snapshot(), emoji_wire) {
            None => Err(ServerError::failed("that emoji is not on this server")),
            Some(space) => {
                let mut args = Vec::new();
                args.push(client::arg(space));
                args.push(client::arg(emoji_wire));
                args.push(client::arg(&name));
                match client::post("rename_emoji", args).await {
                    Err(e) => Err(e),
                    Ok(_) => match live::snapshot().spaces.get(&space).and_then(move |s| s.emoji.get(&emoji_wire)) {
                        None => Err(ServerError::failed("the emoji is not on this server")),
                        Some(emoji) => Ok(server_emoji_of(space, emoji.clone())),
                    },
                }
            },
        }
    }

    // `delete_emoji(space, emoji)` answers unit; the event drops it from the
    // space and its upload becomes unclaimed, so the sweep clears it.
    async fn delete_emoji(emoji_id: i64) -> Result<(), ServerError> {
        let emoji_wire = live::wire_of(emoji_id);
        match space_of_emoji(live::snapshot(), emoji_wire) {
            None => Err(ServerError::failed("that emoji is not on this server")),
            Some(space) => {
                let mut args = Vec::new();
                args.push(client::arg(space));
                args.push(client::arg(emoji_wire));
                match client::post("delete_emoji", args).await {
                    Err(e) => Err(e),
                    Ok(_) => Ok(()),
                }
            },
        }
    }
}

/// Which space defines the emoji `emoji`, if any of the viewer's do.
pub(crate) fn space_of_emoji(world: chat_model::live::State, emoji: Id) -> Option<Id> {
    for (space_id, space) in world.spaces.iter() {
        if space.emoji.contains_key(&emoji) {
            return Some(*space_id)
        }
    }
    None
}


#[cfg(test)]
mod tests {
    use super::*;
    use chat_model::Space;
    use chat_model::live::State;

    fn uid(n: u128) -> Id {
        Id::from_u128(n)
    }

    fn emoji(n: u128, upload: u128, name: &str) -> Emoji {
        Emoji { id: uid(n), name: name.to_string(), upload: uid(upload), created_by: uid(7), created_at: 0 }
    }

    #[test]
    fn an_emoji_record_reads_as_a_server_emoji_row() {
        // The row the screens hold: wire ids through the idmap, name verbatim,
        // image at the upload's url.
        let record = emoji(20, 21, "wave");
        let row = server_emoji_of(uid(3), record.clone());
        assert_eq!(row.name, "wave".to_string());
        assert_eq!(row.server_id, live::see(uid(3)));
        assert_eq!(row.id, live::see(record.id));
        assert_eq!(row.image, live::file_url(record.upload));
    }

    #[test]
    fn the_defining_space_is_found_from_the_snapshot() {
        let mut world = State::default();
        let mut defs: std::collections::BTreeMap<Id, Emoji> = std::collections::BTreeMap::new();
        defs.insert(uid(20), emoji(20, 21, "wave"));
        world.spaces.insert(uid(3), Space {
            id: uid(3), name: "Alpha".to_string(), icon: None, owner: uid(7),
            members: std::collections::BTreeMap::new(), roles: std::collections::BTreeMap::new(),
            everyone: chat_model::perms::DEFAULT_EVERYONE, categories: Vec::new(), created_at: 0,
            emoji: defs, stickers: std::collections::BTreeMap::new(),
        });
        assert_eq!(space_of_emoji(world.clone(), uid(20)) == Some(uid(3)), true);
        assert_eq!(space_of_emoji(world, uid(99)) == None, true);
    }

    #[test]
    fn the_verb_args_are_the_space_then_the_names_in_declaration_order() {
        // Recorded call shapes on the wire: list_emoji(space),
        // create_emoji(space, name, upload), rename_emoji(space, emoji, name),
        // delete_emoji(space, emoji).
        let held = serde_json::to_string(&vec!(client::arg(uid(3)))).unwrap_or_default();
        assert_eq!(held, "[\"00000000-0000-0000-0000-000000000003\"]");
        let held = serde_json::to_string(&vec!(
            client::arg(uid(3)),
            client::arg("wave"),
            client::arg(uid(21)),
        )).unwrap_or_default();
        assert_eq!(held, "[\"00000000-0000-0000-0000-000000000003\",\"wave\",\"00000000-0000-0000-0000-000000000015\"]");
        let held = serde_json::to_string(&vec!(
            client::arg(uid(3)),
            client::arg(uid(20)),
            client::arg("wave"),
        )).unwrap_or_default();
        assert_eq!(held, "[\"00000000-0000-0000-0000-000000000003\",\"00000000-0000-0000-0000-000000000014\",\"wave\"]");
        let held = serde_json::to_string(&vec!(
            client::arg(uid(3)),
            client::arg(uid(20)),
        )).unwrap_or_default();
        assert_eq!(held, "[\"00000000-0000-0000-0000-000000000003\",\"00000000-0000-0000-0000-000000000014\"]");
    }

    #[test]
    fn a_refusal_names_the_cap_in_the_servers_own_words() {
        // 256 KiB is the emoji cap; one byte over earns the text before any
        // slot is PUT, and an ordinary attachment purpose has no cap here.
        assert_eq!(model::Purpose::Emoji.size_refusal(256 * 1024), None);
        let refusal = model::Purpose::Emoji.size_refusal(256 * 1024 + 1);
        assert_eq!(crate::errors::friendly(&refusal.unwrap_or(model::not_supported())), "Files can be up to 256 KiB.");
        assert_eq!(crate::errors::friendly(&model::Purpose::Message.size_refusal(9 * 1024 * 1024).unwrap_or(model::not_supported())), "not supported on this server");
    }
}
