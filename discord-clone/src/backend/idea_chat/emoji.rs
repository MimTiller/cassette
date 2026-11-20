//! Custom emoji and stickers over idea-chat's `spaces` verbs: the records
//! live in the space snapshot, images go through the same upload triplet an
//! attachment does, and the `EmojiChanged` / `StickersChanged` events keep
//! the snapshot fresh for the picker and the `:name:` completion.
//!
//! Permission: RWND's screens gate the Upload/Delete controls on
//! `Manage Expressions`, which maps from idea-chat's bit 24 through
//! `perms_map` — see `perms_map.rs` for the shared table.

use crate::backend::*;
use crate::backend::idea_chat::{client, live};
use chat_model::{Id};

/// A `ServerEmoji`'s image is a `/media/…` path; idea-chat serves an upload's
/// bytes at `/f/<key>`, so `media_url` turns that path into an absolute URL
/// for the browser.
pub(crate) fn server_emoji_of(space: Id, emoji: chat_model::Emoji) -> ServerEmoji {
    ServerEmoji {
        id: live::see(emoji.id),
        server_id: live::see(space),
        name: emoji.name,
        image: live::file_url(emoji.upload),
    }
}

pub(crate) fn sticker_of(space: Id, sticker: chat_model::Sticker) -> Sticker {
    Sticker {
        id: live::see(sticker.id),
        server_id: live::see(space),
        name: sticker.name,
        description: sticker.description,
        related_emoji: "",
        image: live::file_url(sticker.upload),
    }
}

impl EmojiApi for IdeaChatBackend {
    // `list_emoji(space)` reads the snapshot's records, membership only.
    async fn list_server_emoji(server_id: i64) -> Result<Vec<ServerEmoji>, ServerError> {
        let space = live::wire_of(server_id);
        let mut args = Vec::new();
        args.push(client::arg(space));
        match client::call_as::<Vec<chat_model::Emoji>>("list_emoji", args).await {
            Err(e) => Err(e),
            Ok(emoji) => Ok(emoji.map(move |e| server_emoji_of(space, e))),
        }
    }

    // `create_emoji(space, name, upload)`: the image rides the upload triplet
    // (purpose `emoji`, cap 256 KiB — the server's refusal names the limit),
    // then the fresh emoji's upload is claimed by the record and never swept.
    async fn upload_emoji(server_id: i64, name: String, data_url: String) -> Result<ServerEmoji, ServerError> {
        let space = live::wire_of(server_id);
        match upload_data_url(name, data_url, model::Purpose::Emoji).await {
            Err(e) => Err(e),
            Ok(upload) => {
                let mut args = Vec::new();
                args.push(client::arg(space));
                args.push(client::arg(&name));
                args.push(client::arg(upload));
                match client::call_as::<chat_model::Emoji>("create_emoji", args).await {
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
        match space_of(live::snapshot(), emoji_wire) {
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
                        Some(emoji) => Ok(server_emoji_of(space, emoji)),
                    },
                }
            },
        }
    }

    // `delete_emoji(space, emoji)` answers unit; the event drops it from the
    // space and its upload becomes unclaimed, so the sweep clears it.
    async fn delete_emoji(emoji_id: i64) -> Result<(), ServerError> {
        let emoji_wire = live::wire_of(emoji_id);
        match space_of(live::snapshot(), emoji_wire) {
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

impl StickersApi for IdeaChatBackend {
    // `list_stickers(space)` reads the snapshot's records, membership only.
    async fn list_stickers(_server_id: i64) -> Result<Vec<Sticker>, ServerError> {
        Err(model::not_supported())
    }

    async fn upload_sticker(
        _server_id: i64,
        _name: String,
        _description: String,
        _related_emoji: String,
        _data_url: String,
    ) -> Result<Sticker, ServerError> {
        Err(model::not_supported())
    }

    async fn edit_sticker(
        _sticker_id: i64,
        _name: String,
        _description: String,
        _related_emoji: String,
    ) -> Result<Sticker, ServerError> {
        Err(model::not_supported())
    }

    async fn delete_sticker(_sticker_id: i64) -> Result<(), ServerError> {
        Err(model::not_supported())
    }
}
