//! Notification settings over the idea-chat wire: the two verbs, and the two
//! directions of the row mapping. RWND's `NotificationSetting` names its target
//! by scope plus an i64; the wire record names it by scope plus a UUID
//! (`chat_model`'s `Id`), so the ids ride the account's id table. The level and
//! the mute end are the same vocabulary on both sides — `All`/`Mentions`/`Nothing`,
//! `None` (not muted), `MUTED_UNTIL_TURNED_OFF` and an epoch-ms deadline — so
//! those pass straight through.
//!
//! The rule the UI applies (`crate::notif_prefs`) is the server's rule read
//! through these rows: a level of `None` inherits a channel's from its server,
//! a mute in force hides the unread dot but keeps the mention badge, `Mentions`
//! hides the dot, `Nothing` hides both. `impl_messages::unread_of` applies it at
//! the current clock.

use crate::backend::*;
use crate::backend::idea_chat::{client, live, model};

impl NotificationsApi for IdeaChatBackend {
    /// The caller's own rows: all of them, or one server's (its own row and its
    /// channels' rows) — the wire's `space` argument. An i64 of 0 means "none
    /// selected", so it asks for all.
    async fn notification_settings(server_id: Option<i64>) -> Result<Vec<NotificationSetting>, ServerError> {
        let space = match server_id {
            Some(id) if id != 0 => Some(live::wire_of(id)),
            _ => None,
        };
        let mut args = Vec::new();
        args.push(client::arg(space));
        match client::call_as::<Vec<model::NotificationSetting>>("notification_settings", args).await {
            Err(e) => Err(e),
            Ok(rows) => Ok(rows.iter().map(rwnd_row).collect()),
        }
    }

    /// One row saved (or, with no level and no mute, cleared). The server reads
    /// the wire record whole, so the answer is the same row, mapped back.
    async fn set_notification_setting(setting: NotificationSetting) -> Result<NotificationSetting, ServerError> {
        let mut args = Vec::new();
        args.push(client::arg(wire_row(&setting)));
        match client::call_as::<model::NotificationSetting>("set_notification_setting", args).await {
            Err(e) => Err(e),
            Ok(answer) => Ok(rwnd_row(&answer)),
        }
    }
}

// --- the mapping -----------------------------------------------------------

/// RWND's scope on the wire: a server is the wire's `Space`, a channel stays a
/// channel.
pub(crate) fn wire_scope(scope: Scope) -> model::Scope {
    match scope {
        Scope::Server => model::Scope::Space,
        Scope::Channel => model::Scope::Channel,
    }
}

/// The wire scope back as the UI's: `Space` reads as the person's server.
pub(crate) fn rwnd_scope(scope: model::Scope) -> Scope {
    match scope {
        model::Scope::Space => Scope::Server,
        model::Scope::Channel => Scope::Channel,
    }
}

pub(crate) fn wire_level(level: Option<Level>) -> Option<model::Level> {
    level.map(|l| match l {
        Level::All => model::Level::All,
        Level::Mentions => model::Level::Mentions,
        Level::Nothing => model::Level::Nothing,
    })
}

pub(crate) fn rwnd_level(level: Option<model::Level>) -> Option<Level> {
    level.map(|l| match l {
        model::Level::All => Level::All,
        model::Level::Mentions => Level::Mentions,
        model::Level::Nothing => Level::Nothing,
    })
}

/// One row out to the wire: the target becomes the account's UUID, the level
/// and the mute end ride unchanged.
pub(crate) fn wire_row(setting: &NotificationSetting) -> model::NotificationSetting {
    wire_row_to(setting, live::wire_of(setting.scope_id))
}

/// `wire_row` with the target already looked up (the id table needs a signed-in
/// account, so the mapping itself is kept free of it and tested on its own).
pub(crate) fn wire_row_to(setting: &NotificationSetting, target: chat_model::Id) -> model::NotificationSetting {
    model::NotificationSetting {
        scope: wire_scope(setting.scope),
        target,
        level: wire_level(setting.level),
        muted_until: setting.muted_until,
    }
}

/// One row back: the UUID becomes the i64 the UI holds (first seen, first
/// numbered), so `crate::notif_prefs` reads the same row the dialog painted.
pub(crate) fn rwnd_row(setting: &model::NotificationSetting) -> NotificationSetting {
    rwnd_row_as(setting, live::see(setting.target))
}

/// `rwnd_row` with the UI's id already looked up (see `wire_row_to`).
pub(crate) fn rwnd_row_as(setting: &model::NotificationSetting, scope_id: i64) -> NotificationSetting {
    NotificationSetting {
        scope: rwnd_scope(setting.scope),
        scope_id,
        level: rwnd_level(setting.level),
        muted_until: setting.muted_until,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chat_model::Id;

    fn uid(n: u128) -> Id {
        Id::from_u128(n)
    }

    fn row(scope: Scope, scope_id: i64, level: Option<Level>, muted_until: Option<i64>) -> NotificationSetting {
        NotificationSetting { scope, scope_id, level, muted_until }
    }

    #[test]
    fn a_server_maps_to_the_wire_space_and_a_channel_stays_one() {
        assert_eq!(wire_scope(Scope::Server), model::Scope::Space);
        assert_eq!(wire_scope(Scope::Channel), model::Scope::Channel);
        assert_eq!(rwnd_scope(model::Scope::Space), Scope::Server);
        assert_eq!(rwnd_scope(model::Scope::Channel), Scope::Channel);
    }

    #[test]
    fn every_level_maps_both_ways() {
        for level in [Level::All, Level::Mentions, Level::Nothing].into_iter() {
            assert_eq!(wire_level(Some(level)), model::Level::from_db(level.db_str()), "{level:?}");
            assert_eq!(rwnd_level(Some(model::Level::from_db(level.db_str()).unwrap())), Some(level), "{level:?}");
        }
        // `None` inherits: it stays `None` on the wire, not `All`.
        assert_eq!(wire_level(None), None);
        assert_eq!(rwnd_level(None), None);
    }

    #[test]
    fn a_whole_row_survives_the_round_trip_on_both_scopes() {
        let rows = vec![
            row(Scope::Server, 3, Some(Level::Mentions), None),
            row(Scope::Channel, 4, Some(Level::Nothing), Some(MUTED_UNTIL_TURNED_OFF)),
            row(Scope::Server, 3, None, Some(1780000000000)),
            row(Scope::Channel, 9, Some(Level::All), Some(1780000000001)),
            row(Scope::Channel, 4, None, None),
        ];
        for setting in rows.iter() {
            assert_eq!(rwnd_row_as(&wire_row_to(setting, uid(setting.scope_id as u128)), setting.scope_id), *setting, "the row must read back as it went out");
        }
    }

    #[test]
    fn the_wire_row_names_its_target_by_uuid() {
        // The wire form is the record the chat server decodes: a `Space` scope,
        // the target as its UUID string, `Mentions` by its db name.
        let setting = row(Scope::Server, 2, Some(Level::Mentions), Some(MUTED_UNTIL_TURNED_OFF));
        let wire = wire_row_to(&setting, uid(2));
        assert_eq!(wire.scope, model::Scope::Space);
        assert_eq!(wire.target, uid(2));
        assert_eq!(wire.level, Some(model::Level::Mentions));
        assert_eq!(wire.muted_until, Some(MUTED_UNTIL_TURNED_OFF));
        let held = serde_json::to_string(&wire).unwrap_or_default();
        assert_eq!(held.contains("00000000-0000-0000-0000-000000000002"), true, "the target serde's as its UUID: {held}");
    }

    #[test]
    fn the_no_end_marker_is_the_same_on_both_sides() {
        assert_eq!(MUTED_UNTIL_TURNED_OFF, model::MUTED_UNTIL_TURNED_OFF);
    }

    #[test]
    fn a_mute_counts_until_its_deadline_and_not_after_it() {
        // The app's rule and the server's rule agree on the clock.
        assert_eq!(is_muted(Some(MUTED_UNTIL_TURNED_OFF), 5), chat_model::is_muted(Some(model::MUTED_UNTIL_TURNED_OFF), 5));
        assert_eq!(is_muted(Some(1000), 999), true);
        assert_eq!(is_muted(Some(1000), 1000), false, "expired at the deadline");
        assert_eq!(is_muted(None, 1000), false);
        // A stored mute end the server would refuse is never sent by the app.
        assert_eq!(chat_model::mute_end_ok(Some(0)), false);
        assert_eq!(chat_model::mute_end_ok(Some(MUTED_UNTIL_TURNED_OFF)), true);
        assert_eq!(chat_model::mute_end_ok(Some(1)), true);
        assert_eq!(chat_model::mute_end_ok(None), true);
    }

    #[test]
    fn the_rule_applies_the_same_way_to_a_channel_and_its_server() {
        use chat_model::live::State;
        use chat_model::{Channel, ChannelKind};

        let mut world = State::default();
        let channel = Channel {
            id: uid(20),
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
        };
        world.channels.insert(channel.id, channel.clone());

        // No row at all: the default shows everything.
        assert_eq!(world.notification_shows(channel.id, 1000), (true, true));

        // The server's level reaches the channel through inheritance.
        world.settings.insert(uid(1), model::NotificationSetting {
            scope: model::Scope::Space,
            target: uid(1),
            level: Some(model::Level::Mentions),
            muted_until: None,
        });
        assert_eq!(world.notification_shows(channel.id, 1000), (false, true), "Mentions keeps the badge");

        // The channel's own row overrides the server's.
        world.settings.insert(channel.id, model::NotificationSetting {
            scope: model::Scope::Channel,
            target: channel.id,
            level: Some(model::Level::Nothing),
            muted_until: None,
        });
        assert_eq!(world.notification_shows(channel.id, 1000), (false, false), "Nothing hides both");

        // A mute in force hides the dot and keeps the badge; an expired one
        // reads as not muted again.
        world.settings.remove(&channel.id);
        world.settings.insert(channel.id, model::NotificationSetting {
            scope: model::Scope::Channel,
            target: channel.id,
            level: Some(model::Level::All),
            muted_until: Some(2000),
        });
        assert_eq!(world.notification_shows(channel.id, 1000), (false, true), "muted for a while");
        assert_eq!(world.notification_shows(channel.id, 2000), (true, true), "past its deadline");
        world.settings.insert(channel.id, model::NotificationSetting {
            scope: model::Scope::Channel,
            target: channel.id,
            level: Some(model::Level::All),
            muted_until: Some(model::MUTED_UNTIL_TURNED_OFF),
        });
        assert_eq!(world.notification_shows(channel.id, 999999999999), (false, true), "a mute with no end");
    }
}
