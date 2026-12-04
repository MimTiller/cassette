//! Server and channel wire types for the UI.
//!
//! The UI reaches the backend only through `crate::backend::<verb>` (the
//! seam), so the RPCs never appear here — a different backend later
//! replaces only the implementation files under `crate::backend`, not this
//! file. Wire types still ride in from `discord_server` (a shared types
//! crate is a later decision).

pub use discord_server::server_settings::UnreadCount;
pub use discord_server::servers::{ChannelSummary, ServerSummary};

/// Whether `id` names a category row among `channels`. Categories are rows
/// of the same list as channels and share its id space, so the row's `kind`
/// is the only distinguisher.
pub fn is_category(channels: &[ChannelSummary], id: i64) -> bool {
    channels.iter().any(|c| c.id == id && c.kind == "category")
}
