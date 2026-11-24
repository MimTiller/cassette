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
use chat_model::expressions::Sticker as SpaceSticker;
use discord_server::server_settings::StickerCopy;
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

/// `text` with the id of every custom-emoji token (`<:name:ID>`) mapped by `f`. A token `f` has no answer for, and
/// anything that is not a token, stays as it is.
fn map_tokens(text: &str, f: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("<:") {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let mapped = tail.find('>').and_then(|end| {
            let (name, id) = tail[2..end].split_once(':')?;
            if !discord_server::server_emoji::name_ok(name) || id.is_empty() || id.contains(':') {
                return None;
            }
            Some((end, format!("<:{name}:{}>", f(id)?)))
        });
        match mapped {
            Some((end, token)) => {
                out.push_str(&token);
                rest = &tail[end + 1..];
            }
            None => {
                out.push_str("<:");
                rest = &tail[2..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// A message body for the wire. The app's tokens carry this account's own number for an emoji (the id table is per
/// account, first seen first numbered), which means nothing to anyone else, so each goes out as the emoji's wire id.
pub(crate) fn to_wire(text: &str) -> String {
    map_tokens(text, |id| {
        let wire = live::wire_of(id.parse::<i64>().ok()?);
        (!wire.is_nil()).then(|| wire.to_string())
    })
}

/// A body from the wire for the app: each token's wire id becomes this account's number for that emoji.
pub(crate) fn from_wire(text: &str) -> String {
    map_tokens(text, |id| Id::parse_str(id).ok().map(|wire| live::see(wire).to_string()))
}

#[cfg(test)]
mod wire_token_tests {
    use super::map_tokens;

    fn tag(id: &str) -> Option<String> {
        Some(format!("W{id}"))
    }

    #[test]
    fn every_token_gets_its_id_mapped() {
        assert_eq!(map_tokens("hi <:cat_2:12> and <:dog:7>!", tag), "hi <:cat_2:W12> and <:dog:W7>!");
        assert_eq!(map_tokens("<:cat_2:12>", tag), "<:cat_2:W12>");
    }

    #[test]
    fn text_that_is_not_a_token_is_left_alone() {
        for t in ["plain", "a < b", "<b>bold</b>", "<:", "<:cat:1", "<::1>", "<:bad name:1>", "<:cat:>", ":cat:", "<@0190c1a2-0000-7000-8000-000000000001>"] {
            assert_eq!(map_tokens(t, tag), t, "{t}");
        }
    }

    #[test]
    fn a_token_without_an_answer_stays_as_it_was() {
        assert_eq!(map_tokens("<:cat:1> <:dog:2>", |id| (id == "2").then(|| "X".to_string())), "<:cat:1> <:dog:X>");
    }

    #[test]
    fn a_stray_opener_does_not_hide_the_next_token() {
        assert_eq!(map_tokens("<: <:cat:1>", tag), "<: <:cat:W1>");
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

/// Which space defines the sticker `sticker`, if any of the viewer's do.
pub(crate) fn space_of_sticker(world: &chat_model::live::State, sticker: Id) -> Option<Id> {
    for (space_id, space) in world.spaces.iter() {
        if space.stickers.contains_key(&sticker) {
            return Some(*space_id)
        }
    }
    None
}

/// Whether an edit asks for a different description than the record holds:
/// this server only renames, so a changed one is refused before anything
/// happens; an empty request means the screen left the field blank.
fn description_changed(current: &str, requested: &str) -> bool {
    !requested.is_empty() && requested != current
}

fn description_refusal() -> ServerError {
    ServerError::failed("this server only renames a sticker; the description is set when it is uploaded")
}

/// A sticker record as the screens hold it: `related_emoji` has no counterpart
/// in a chat_model record, so a listed sticker answers empty.
pub(crate) fn sticker_row(space: Id, sticker: SpaceSticker, related_emoji: String) -> Sticker {
    Sticker {
        id: live::see(sticker.id),
        server_id: live::see(space),
        name: sticker.name,
        description: sticker.description,
        related_emoji,
        image: live::file_url(sticker.upload),
    }
}

/// The sticker copied onto a message row, read off the snapshot: the copy keeps
/// rendering after the sticker itself is deleted.
pub(crate) fn sticker_copy(world: &chat_model::live::State, sticker: Id) -> Option<StickerCopy> {
    let space = space_of_sticker(world, sticker)?;
    let record = world.spaces.get(&space)?.stickers.get(&sticker)?.clone();
    Some(StickerCopy {
        id: live::see(sticker),
        name: record.name,
        image: live::file_url(record.upload),
    })
}

impl StickersApi for IdeaChatBackend {
    // `list_stickers(space)` reads the snapshot's records, membership only.
    async fn list_stickers(server_id: i64) -> Result<Vec<Sticker>, ServerError> {
        let space = live::wire_of(server_id);
        let mut args = Vec::new();
        args.push(client::arg(space));
        match client::call_as::<Vec<SpaceSticker>>("list_stickers", args).await {
            Err(e) => Err(e),
            Ok(stickers) => Ok(stickers.into_iter().map(move |s| sticker_row(space, s, String::new())).collect()),
        }
    }

    // `create_sticker(space, name, description, upload)`: the image rides the
    // upload triplet (purpose `sticker`, cap 512 KiB), and the description is
    // fixed here because this server only renames a sticker afterwards.
    async fn upload_sticker(
        server_id: i64,
        name: String,
        description: String,
        related_emoji: String,
        data_url: String,
    ) -> Result<Sticker, ServerError> {
        let space = live::wire_of(server_id);
        match upload_data_url(name.clone(), data_url, model::Purpose::Sticker).await {
            Err(e) => Err(e),
            Ok(upload) => {
                let mut args = Vec::new();
                args.push(client::arg(space));
                args.push(client::arg(&name));
                args.push(client::arg(&description));
                args.push(client::arg(upload));
                match client::call_as::<SpaceSticker>("create_sticker", args).await {
                    Err(e) => Err(e),
                    Ok(sticker) => Ok(sticker_row(space, sticker, related_emoji)),
                }
            },
        }
    }

    // `rename_sticker(space, sticker, name)` takes the name only: a changed
    // description is refused in plain words, since this server cannot store one
    // after create. An unchanged one rides through as the record already holds it.
    async fn edit_sticker(
        sticker_id: i64,
        name: String,
        description: String,
        related_emoji: String,
    ) -> Result<Sticker, ServerError> {
        let sticker_wire = live::wire_of(sticker_id);
        let world = live::snapshot();
        match space_of_sticker(&world, sticker_wire) {
            None => Err(ServerError::failed("that sticker is not on this server")),
            Some(space) => {
                let held = match world.spaces.get(&space).and_then(move |s| s.stickers.get(&sticker_wire)) {
                    None => return Err(ServerError::failed("that sticker is not on this server")),
                    Some(record) => record.clone(),
                };
                if description_changed(&held.description, &description) {
                    return Err(description_refusal());
                }
                let mut args = Vec::new();
                args.push(client::arg(space));
                args.push(client::arg(sticker_wire));
                args.push(client::arg(&name));
                match client::post("rename_sticker", args).await {
                    Err(e) => Err(e),
                    Ok(_) => match live::snapshot().spaces.get(&space).and_then(move |s| s.stickers.get(&sticker_wire)) {
                        None => Err(ServerError::failed("the sticker is not on this server")),
                        Some(sticker) => Ok(sticker_row(space, sticker.clone(), related_emoji)),
                    },
                }
            },
        }
    }

    // `delete_sticker(space, sticker)` answers unit; the event drops it from the
    // space and its upload becomes unclaimed, so the sweep clears it.
    async fn delete_sticker(sticker_id: i64) -> Result<(), ServerError> {
        let sticker_wire = live::wire_of(sticker_id);
        match space_of_sticker(&live::snapshot(), sticker_wire) {
            None => Err(ServerError::failed("that sticker is not on this server")),
            Some(space) => {
                let mut args = Vec::new();
                args.push(client::arg(space));
                args.push(client::arg(sticker_wire));
                match client::post("delete_sticker", args).await {
                    Err(e) => Err(e),
                    Ok(_) => Ok(()),
                }
            },
        }
    }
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

    fn sticker(n: u128, upload: u128, name: &str, description: &str) -> SpaceSticker {
        SpaceSticker { id: uid(n), name: name.to_string(), description: description.to_string(), upload: uid(upload), created_by: uid(7), created_at: 0 }
    }

    #[test]
    fn a_sticker_record_reads_as_a_sticker_row() {
        // The row the sticker screen holds: wire ids through the idmap, name and
        // description verbatim, image at the upload's url, and no related emoji
        // because a chat_model record has no such field.
        let record = sticker(30, 31, "wave", "a waving cat");
        let row = sticker_row(uid(3), record.clone(), String::new());
        assert_eq!(row.name, "wave".to_string());
        assert_eq!(row.description, "a waving cat".to_string());
        assert_eq!(row.related_emoji, String::new());
        assert_eq!(row.server_id, live::see(uid(3)));
        assert_eq!(row.id, live::see(record.id));
        assert_eq!(row.image, live::file_url(record.upload));
    }

    #[test]
    fn the_defining_space_is_found_for_a_sticker_too() {
        let mut world = State::default();
        let mut defs: std::collections::BTreeMap<Id, SpaceSticker> = std::collections::BTreeMap::new();
        defs.insert(uid(30), sticker(30, 31, "wave", "a waving cat"));
        world.spaces.insert(uid(3), Space {
            id: uid(3), name: "Alpha".to_string(), icon: None, owner: uid(7),
            members: std::collections::BTreeMap::new(), roles: std::collections::BTreeMap::new(),
            everyone: chat_model::perms::DEFAULT_EVERYONE, categories: Vec::new(), created_at: 0,
            emoji: std::collections::BTreeMap::new(), stickers: defs,
        });
        assert_eq!(space_of_sticker(&world, uid(30)) == Some(uid(3)), true);
        assert_eq!(space_of_sticker(&world, uid(99)) == None, true);
    }

    #[test]
    fn a_message_row_carries_the_sticker_copy_from_the_snapshot() {
        // A sticker message renders from the copy the row carries, so it shows
        // even after the sticker itself is deleted later.
        let mut world = State::default();
        let mut defs: std::collections::BTreeMap<Id, SpaceSticker> = std::collections::BTreeMap::new();
        defs.insert(uid(30), sticker(30, 31, "wave", "a waving cat"));
        world.spaces.insert(uid(3), Space {
            id: uid(3), name: "Alpha".to_string(), icon: None, owner: uid(7),
            members: std::collections::BTreeMap::new(), roles: std::collections::BTreeMap::new(),
            everyone: chat_model::perms::DEFAULT_EVERYONE, categories: Vec::new(), created_at: 0,
            emoji: std::collections::BTreeMap::new(), stickers: defs,
        });
        let copy = sticker_copy(&world, uid(30));
        match copy {
            None => panic!("the sticker message row answered no copy"),
            Some(copy) => {
                assert_eq!(copy.id, live::see(uid(30)));
                assert_eq!(copy.name, "wave".to_string());
                assert_eq!(copy.image, live::file_url(uid(31)));
            },
        }
        assert_eq!(sticker_copy(&world, uid(99)) == None, true);
    }

    #[test]
    fn a_sticker_edit_refuses_a_changed_description() {
        // This server only renames: a different description is refused before
        // the call, and the same one (or a blank field) rides through.
        assert_eq!(description_changed("a waving cat", "a waving cat"), false);
        assert_eq!(description_changed("a waving cat", ""), false);
        assert_eq!(description_changed("a waving cat", "a sleeping cat"), true);
        assert_eq!(description_changed("", "a waving cat"), true);
        assert_eq!(crate::errors::friendly(&description_refusal()), "this server only renames a sticker; the description is set when it is uploaded");
    }

    #[test]
    fn the_sticker_verb_args_are_the_space_then_the_names_in_declaration_order() {
        // Recorded call shapes on the wire: list_stickers(space),
        // create_sticker(space, name, description, upload),
        // rename_sticker(space, sticker, name), delete_sticker(space, sticker).
        let held = serde_json::to_string(&vec!(client::arg(uid(3)))).unwrap_or_default();
        assert_eq!(held, "[\"00000000-0000-0000-0000-000000000003\"]");
        let held = serde_json::to_string(&vec!(
            client::arg(uid(3)),
            client::arg("wave"),
            client::arg("a waving cat"),
            client::arg(uid(31)),
        )).unwrap_or_default();
        assert_eq!(held, "[\"00000000-0000-0000-0000-000000000003\",\"wave\",\"a waving cat\",\"00000000-0000-0000-0000-00000000001f\"]");
        let held = serde_json::to_string(&vec!(
            client::arg(uid(3)),
            client::arg(uid(30)),
            client::arg("wave"),
        )).unwrap_or_default();
        assert_eq!(held, "[\"00000000-0000-0000-0000-000000000003\",\"00000000-0000-0000-0000-00000000001e\",\"wave\"]");
        let held = serde_json::to_string(&vec!(
            client::arg(uid(3)),
            client::arg(uid(30)),
        )).unwrap_or_default();
        assert_eq!(held, "[\"00000000-0000-0000-0000-000000000003\",\"00000000-0000-0000-0000-00000000001e\"]");
    }

    #[test]
    fn a_send_with_a_sticker_passes_the_sticker_id_last() {
        // `send(channel, body, reply, attachments, sticker)`: a sticker-only
        // message sends with an empty body and the sticker id in its slot.
        let mut args: Vec<serde_json::Value> = Vec::new();
        args.push(client::arg(uid(10)));
        args.push(client::arg(String::new()));
        args.push(serde_json::Value::Null);
        args.push(client::arg(Vec::<chat_model::Attachment>::new()));
        args.push(client::arg(uid(30)));
        let held = serde_json::to_string(&args).unwrap_or_default();
        assert_eq!(held, "[\"00000000-0000-0000-0000-00000000000a\",\"\",null,[],\"00000000-0000-0000-0000-00000000001e\"]");
    }

    #[test]
    fn the_sticker_cap_is_the_larger_one_the_server_uses() {
        // 512 KiB is the sticker cap: one byte over earns the text, the cap
        // itself passes, and the emoji cap stays the smaller one.
        assert_eq!(model::Purpose::Sticker.size_refusal(512 * 1024), None);
        let refusal = model::Purpose::Sticker.size_refusal(512 * 1024 + 1);
        assert_eq!(crate::errors::friendly(&refusal.unwrap_or(model::not_supported())), "Files can be up to 512 KiB.");
        assert_eq!(model::Purpose::Emoji.size_refusal(512 * 1024) != None, true);
    }
}
