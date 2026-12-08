//! Link preview cards: the wire type the server serializes and the wasm client
//! deserializes. The fetching and SSRF guard stay server-side in
//! `discord-server::link_previews`; only the card shape lives here so the client
//! can name it without depending on the server crate.

use serde::{Deserialize, Serialize};

/// One preview card.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Embed {
    pub url: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub site_name: Option<String>,
    /// A `/media/…` path.
    pub image: Option<String>,
    /// The image's pixel size, so a client can lay it out before it loads.
    #[serde(default)]
    pub image_size: Option<(u32, u32)>,
}