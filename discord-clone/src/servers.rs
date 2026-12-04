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

#[cfg(test)]
mod tests {
    use super::{is_category, ChannelSummary};

    fn row(id: i64, kind: &str) -> ChannelSummary {
        ChannelSummary {
            id,
            name: format!("row {id}"),
            kind: kind.to_string(),
            position: 0,
            parent_channel_id: None,
            private: false,
        }
    }

    #[test]
    fn a_category_id_in_the_list_is_a_category() {
        let list = vec![row(1, "text"), row(2, "category")];
        assert!(is_category(&list, 2));
        assert!(!is_category(&list, 1), "a text channel is not a category");
    }

    #[test]
    fn an_unknown_id_is_not_a_category() {
        let list = vec![row(2, "category")];
        assert!(!is_category(&list, 99));
    }

    #[test]
    fn an_empty_list_has_no_categories() {
        assert!(!is_category(&[], 1));
    }

    #[test]
    fn a_voice_channel_is_not_a_category() {
        let list = vec![row(1, "voice")];
        assert!(!is_category(&list, 1));
    }
}
