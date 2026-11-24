//! GIF search over idea-chat's `gif_search` verb. idea-chat's `Gif`/`GifPage`
//! carry the same fields as RWND's, so `map_page` is a field-for-field copy;
//! the media URL keeps its `#WxH` fragment.
//!
//! The types below restate chat-api's wire `Gif`/`GifPage` (this crate links
//! chat-api's model only through chat-model, per Cargo.toml); their serde
//! trait instances are the shared ones, so deserializing the verb's answer
//! into them is exact.

use crate::backend::GifPage;
use discord_server::gifs::Gif;
use server::ServerError;

/// One Giphy result as idea-chat's `gif_search` verb answers it.
#[derive(Debug, Clone, serde::Deserialize)]
struct ChatGif {
    id: String,
    title: String,
    preview_url: String,
    preview_width: u32,
    preview_height: u32,
    url: String,
    width: u32,
    height: u32,
}

/// A page as idea-chat's `gif_search` verb answers it: the same fields as
/// RWND's `GifPage`.
#[derive(Debug, Clone, serde::Deserialize)]
pub(super) struct ChatPage {
    gifs: Vec<ChatGif>,
    next_offset: Option<u32>,
}

/// Map idea-chat's page onto RWND's, field for field. The `url` carries its
/// `#WxH` fragment, which is preserved.
pub(super) fn map_page(page: ChatPage) -> GifPage {
    GifPage {
        gifs: page
            .gifs
            .into_iter()
            .map(|g| Gif {
                id: g.id,
                title: g.title,
                preview_url: g.preview_url,
                preview_width: g.preview_width,
                preview_height: g.preview_height,
                url: g.url,
                width: g.width,
                height: g.height,
            })
            .collect(),
        next_offset: page.next_offset,
    }
}

/// Turn the verb's refusal into a `ServerError` the picker can read. The
/// client already decodes the wire envelope's typed refusal into a
/// `ServerError` whose text is the server's own sentence (the "not
/// configured" refusal carries `GIF search isn't set up on this server.`);
/// keep that text, and only fall back to the sentence when the refusal
/// carried none at all.
pub(super) fn gif_error(err: ServerError) -> ServerError {
    match err {
        ServerError::Failed(message) if !message.trim().is_empty() => ServerError::Failed(message),
        _ => ServerError::Failed("GIF search isn't set up on this server.".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chat_gif(id: &str, url: &str) -> ChatGif {
        ChatGif {
            id: id.to_string(),
            title: format!("{id} title"),
            preview_url: format!("https://media2.giphy.com/preview/{id}.webp"),
            preview_width: 120,
            preview_height: 90,
            url: url.to_string(),
            width: 480,
            height: 360,
        }
    }

    fn chat_page(next: Option<u32>) -> ChatPage {
        ChatPage {
            gifs: vec![
                chat_gif("abc", "https://media2.giphy.com/media/abc/giphy.gif#480x360"),
                chat_gif("def", "https://media2.giphy.com/media/def/giphy.gif#320x240"),
            ],
            next_offset: next,
        }
    }

    #[test]
    fn a_page_with_next_maps_field_for_field_and_keeps_the_fragment() {
        let page = map_page(chat_page(Some(25)));
        assert_eq!(page.next_offset, Some(25));
        assert_eq!(page.gifs.len(), 2);
        assert_eq!(page.gifs[0].id, "abc");
        assert_eq!(page.gifs[0].title, "abc title");
        assert_eq!(
            page.gifs[0].url,
            "https://media2.giphy.com/media/abc/giphy.gif#480x360"
        );
        assert_eq!(page.gifs[0].preview_width, 120);
        assert_eq!(page.gifs[0].width, 480);
        assert_eq!(page.gifs[1].id, "def");
        assert_eq!(
            page.gifs[1].url,
            "https://media2.giphy.com/media/def/giphy.gif#320x240"
        );
    }

    #[test]
    fn a_page_without_next_maps_to_none() {
        let page = map_page(chat_page(None));
        assert_eq!(page.next_offset, None);
        assert_eq!(page.gifs.len(), 2);
        assert_eq!(
            page.gifs[0].url,
            "https://media2.giphy.com/media/abc/giphy.gif#480x360"
        );
    }

    #[test]
    fn the_not_configured_refusal_reads_as_a_sentence() {
        // The server's typed "not configured" refusal decodes to a `Failed`
        // carrying its own sentence; `gif_error` keeps that text, readable
        // and not a Debug dump (no braces, no enum variant name).
        let err = gif_error(ServerError::Failed(
            "GIF search isn't set up on this server.".to_string(),
        ));
        let message = match err {
            ServerError::Failed(ref text) => text.clone(),
            other => panic!("expected the sentence to survive, got {other:?}"),
        };
        assert!(!message.is_empty());
        assert!(!message.contains('{'));
        assert!(!message.contains('}'));
        assert!(!message.contains("ServerError"));
        assert!(!message.contains("Unavailable"));
        assert_eq!(crate::errors::friendly(&err), "GIF search isn't set up on this server.");
    }

    #[test]
    fn a_refusal_with_no_message_reads_as_the_fallback_sentence() {
        // Any other refusal without text of its own gets the same sentence.
        let err = gif_error(ServerError::Failed(String::new()));
        assert_eq!(
            crate::errors::friendly(&err),
            "GIF search isn't set up on this server."
        );
    }
}
