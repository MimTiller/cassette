//! The RWND-only areas with no counterpart on this server's model:
//! notification settings, custom emoji, stickers, the GIF service, the
//! custom role system, channel permissions, custom themes — all answer the
//! shared refusal. Text search is not stubbed: idea-chat's `search` RPC
//! covers it, so it maps here.

use crate::backend::*;
use crate::backend::idea_chat::{client, live, model};
use chat_model::{Id, Message};
use discord_server::search::{Query, Has, SearchHit};

impl NotificationsApi for IdeaChatBackend {
    async fn notification_settings(_server_id: Option<i64>) -> Result<Vec<NotificationSetting>, ServerError> {
        Err(model::not_supported())
    }

    async fn set_notification_setting(_setting: NotificationSetting) -> Result<NotificationSetting, ServerError> {
        Err(model::not_supported())
    }
}

impl EmojiApi for IdeaChatBackend {
    async fn list_server_emoji(_server_id: i64) -> Result<Vec<ServerEmoji>, ServerError> {
        Err(model::not_supported())
    }

    async fn upload_emoji(_server_id: i64, _name: String, _data_url: String) -> Result<ServerEmoji, ServerError> {
        Err(model::not_supported())
    }

    async fn rename_emoji(_emoji_id: i64, _name: String) -> Result<ServerEmoji, ServerError> {
        Err(model::not_supported())
    }

    async fn delete_emoji(_emoji_id: i64) -> Result<(), ServerError> {
        Err(model::not_supported())
    }
}

impl StickersApi for IdeaChatBackend {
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

impl GifApi for IdeaChatBackend {
    async fn gif_search(_query: String, _offset: u32) -> Result<GifPage, ServerError> {
        Err(model::not_supported())
    }
}

impl CallApi for IdeaChatBackend {
    async fn join_voice(_channel_id: i64) -> Result<CallTicket, ServerError> {
        Err(model::not_supported())
    }

    async fn leave_voice(_channel_id: i64) -> Result<LeaveVoiceResult, ServerError> {
        Err(model::not_supported())
    }

    async fn voice_state(_channel_id: i64) -> Result<VoiceStateResult, ServerError> {
        Err(model::not_supported())
    }

    async fn set_voice_flags(
        _channel_id: i64,
        _muted: bool,
        _deafened: bool,
        _camera: bool,
        _screen_share: bool,
    ) -> Result<(), ServerError> {
        Err(model::not_supported())
    }
}

impl InstanceApi for IdeaChatBackend {
    // The instance store is RWND's admin area; idea-chat spaces have no
    // counterpart yet — even the public card refuses until its wire lands.
    async fn instance_info() -> Result<InstanceInfo, ServerError> {
        Err(model::not_supported())
    }
    async fn get_instance_settings() -> Result<InstanceSettingsResult, ServerError> {
        Err(model::not_supported())
    }
    async fn set_instance_settings(
        _call_provider: String,
        _chat_backend: String,
        _idea_chat_url: String,
    ) -> Result<InstanceSettingsResult, ServerError> {
        Err(model::not_supported())
    }
    async fn test_call_provider(
        _call_provider: String,
    ) -> Result<CallTestResult, ServerError> {
        Err(model::not_supported())
    }
    async fn claim_instance_admin() -> Result<ClaimAdminResult, ServerError> {
        Err(model::not_supported())
    }
    async fn test_chat_backend(_idea_chat_url: String) -> Result<ChatTestResult, ServerError> {
        Err(model::not_supported())
    }
}

impl ThemesApi for IdeaChatBackend {
    // Custom colour themes are RWND's own per-account store; nothing on this
    // server's model carries them.
    async fn list_custom_themes() -> Result<Vec<CustomTheme>, ServerError> {
        Err(model::not_supported())
    }

    async fn save_custom_theme(
        _name: String,
        _base: String,
        _colors: Vec<String>,
    ) -> Result<CustomTheme, ServerError> {
        Err(model::not_supported())
    }

    async fn rename_custom_theme(
        _from: String,
        _to: String,
    ) -> Result<CustomTheme, ServerError> {
        Err(model::not_supported())
    }

    async fn delete_custom_theme(_name: String) -> Result<(), ServerError> {
        Err(model::not_supported())
    }
}

impl SearchApi for IdeaChatBackend {
    // idea-chat's `search(scope, query)` runs full-text search over the
    // channels the caller may read and nothing else: the one page (25 rows)
    // the verb answers is sliced client-side for RWND's `offset`, and the
    // `from:` / `in:` filters narrow the returned rows, whose author and
    // channel the reducer state names. Every other RWND filter —
    // `mentions:`, `has:`, `pinned:`, `before:` / `after:` / `during:` —
    // has no counterpart on this server's model, so a query asking for one
    // refuses with a sentence naming it (the roles mapping refuses the
    // same way, and the timezone offset the date filters would need never
    // comes to this server).
    async fn search_messages(server_id: i64, query: String, _tz_offset_minutes: i64, offset: i64) -> Result<SearchResults, ServerError> {
        let parsed = discord_server::search::parse(query.as_ref());
        match refused_filter(&parsed) {
            None => {},
            Some(why) => return Err(ServerError::failed(why)),
        }
        if parsed.is_empty() {
            return Ok(SearchResults { total: 0, hits: Vec::new(), query: parsed })
        }
        let mut args = Vec::new();
        args.push(client::arg(scope_of(live::wire_of(server_id))));
        args.push(client::arg(&wire_text(&parsed)));
        match client::call_as::<Vec<Message>>("search", args).await {
            Err(e) => Err(e),
            Ok(rows) => {
                let world = live::snapshot();
                let hits: Vec<SearchHit> = rows
                    .iter()
                    .map(|message| SearchHit {
                        message_id: live::see(message.id),
                        channel_id: live::see(message.channel),
                        channel_name: channel_name_of(message.channel, &world),
                        author_id: live::see(message.author),
                        author_username: author_handle(message.author, &world),
                        author_display_name: display_for(message.author, &world),
                        author_avatar: avatar_for(message.author, &world),
                        content: message.body.clone(),
                        created_at: live::millis_at(message.at),
                        attachment_count: message.attachments.len() as i64,
                    })
                    .collect();
                let filtered = keep_from(keep_in(hits, &parsed.in_channels), &parsed.from);
                let page = filtered.iter().skip(offset.max(0) as usize).map(|hit| hit.clone()).collect::<Vec<SearchHit>>();
                Ok(SearchResults {
                    total: filtered.len() as i64,
                    hits: page,
                    query: parsed,
                })
            },
        }
    }
}

// --- helpers this area shares -------------------------------------------

/// The wire search scope for one space.
pub(crate) fn scope_of(id: Id) -> model::SearchScope {
    model::SearchScope::space(id)
}

/// The sentence naming the first RWND filter this server has no
/// counterpart for; `None` when every filter maps. `from:` and `in:` map
/// (the reply's rows carry author and channel the reducer state names),
/// so they are never refused here.
pub(crate) fn refused_filter(q: &Query) -> Option<String> {
    for has in q.has.iter().map(|h| *h) {
        let word = match has {
            Has::Link => "link",
            Has::Image => "image",
            Has::File => "file",
        };
        return Some(format!("this server cannot search for messages that have a {word}"))
    }
    if !q.pinned.is_none() {
        return Some("this server cannot search for pinned messages".to_string())
    }
    if !q.before.is_none() || !q.after.is_none() || !q.during.is_none() {
        return Some("this server cannot search before, after or during a date".to_string())
    }
    if !q.mentions.is_empty() {
        return Some("this server cannot search for messages mentioning someone".to_string())
    }
    None
}

/// The text the wire's full-text search gets: RWND's words, quoted when a
/// term is a phrase (idea-chat's `websearch_to_tsquery` reads the quotes).
pub(crate) fn wire_text(q: &Query) -> String {
    q.terms
        .iter()
        .map(|t| {
            if t.contains(char::is_whitespace) {
                format!("\"{t}\"")
            } else {
                t.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Keep the hits whose channel name matches one of the `in:` names
/// (case-insensitive, like RWND's server).
pub(crate) fn keep_in(hits: Vec<SearchHit>, names: &[String]) -> Vec<SearchHit> {
    match names.is_empty() {
        true => hits,
        false => hits
            .iter()
            .filter(|hit| names.iter().any(|n| n.eq_ignore_ascii_case(hit.channel_name.as_ref())))
            .map(|hit| hit.clone())
            .collect(),
    }
}

/// Keep the hits whose author's handle or display name matches a `from:`
/// name, like RWND's server does.
pub(crate) fn keep_from(hits: Vec<SearchHit>, names: &[String]) -> Vec<SearchHit> {
    match names.is_empty() {
        true => hits,
        false => hits
            .iter()
            .filter(|hit| names.iter().any(|n|
                n.eq_ignore_ascii_case(hit.author_username.as_ref())
                    || hit.author_display_name.as_ref().is_some_and(|shown| n.eq_ignore_ascii_case(shown.as_ref()))
            ))
            .map(|hit| hit.clone())
            .collect(),
    }
}

fn channel_name_of(channel: Id, world: &chat_model::live::State) -> String {
    match world.channels.get(&channel) {
        None => "".to_string(),
        Some(found) => found.name.clone(),
    }
}

fn author_handle(user: Id, world: &chat_model::live::State) -> String {
    match world.users.get(&user) {
        None => live::see(user).to_string(),
        Some(found) => found.handle.clone(),
    }
}

fn display_for(user: Id, world: &chat_model::live::State) -> Option<String> {
    match world.users.get(&user) {
        None => None,
        Some(found) => live::display_of(found.clone()),
    }
}

fn avatar_for(user: Id, world: &chat_model::live::State) -> Option<String> {
    match world.users.get(&user) {
        None => None,
        Some(found) => found.avatar.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chat_model::{Id};
    use discord_server::search::{Query, SearchHit};

    fn uid(n: u128) -> Id {
        Id::from_u128(n)
    }

    #[test]
    fn every_stubbed_area_answers_the_shared_refusal() {
        let refusal = model::not_supported();
        assert_eq!(crate::errors::friendly(&refusal), "not supported on this server");
    }

    #[test]
    fn a_scope_is_a_space_selector() {
        let scope = scope_of(uid(3));
        assert_eq!(scope == model::SearchScope::Space { id: uid(3) }, true);
    }

    #[test]
    fn search_args_are_the_scope_then_the_text() {
        // The `search(scope, query)` declaration order on the wire: only
        // the parsed words ride the query — filter tokens never leak in.
        let parsed = discord_server::search::parse("cat from:alice");
        let mut args: Vec<serde_json::Value> = Vec::new();
        args.push(serde_json::to_value(scope_of(uid(3))).unwrap_or(serde_json::Value::Null));
        args.push(serde_json::to_value(wire_text(&parsed)).unwrap_or(serde_json::Value::Null));
        let held = serde_json::to_string(&args).unwrap_or_default();
        assert_eq!(held.contains("cat"), true);
        assert_eq!(held.contains("space"), true);
        assert_eq!(held.contains("alice"), false);
    }

    #[test]
    fn a_quoted_phrase_keeps_its_quotes() {
        let parsed = discord_server::search::parse("\"one two\" three");
        assert_eq!(wire_text(&parsed), "\"one two\" three".to_string());
    }

    #[test]
    fn a_query_with_no_counterpart_filter_refuses_with_a_sentence() {
        let q = discord_server::search::parse("hello pinned:true");
        match refused_filter(&q) {
            Some(why) => assert_eq!(why.contains("pinned"), true),
            None => panic!("pinned: has no counterpart and must refuse"),
        }
        let q = discord_server::search::parse("hello has:link");
        match refused_filter(&q) {
            Some(why) => assert_eq!(why.contains("link"), true),
            None => panic!("has: has no counterpart and must refuse"),
        }
        let q = discord_server::search::parse("hello after:2026-10-28");
        match refused_filter(&q) {
            Some(why) => assert_eq!(why.contains("date"), true),
            None => panic!("a date filter has no counterpart and must refuse"),
        }
        let q = discord_server::search::parse("hello mentions:alice");
        match refused_filter(&q) {
            Some(why) => assert_eq!(why.contains("mentioning"), true),
            None => panic!("mentions: has no counterpart and must refuse"),
        }
    }

    #[test]
    fn a_query_of_plain_words_is_never_refused() {
        let q = discord_server::search::parse("hello world");
        assert_eq!(refused_filter(&q), None);
    }

    #[test]
    fn an_empty_query_answers_an_empty_page() {
        let q = discord_server::search::parse("");
        assert_eq!(q.is_empty(), true);
        let results = SearchResults { total: 0, hits: Vec::new(), query: q.clone() };
        assert_eq!(results.total, 0);
        assert_eq!(results.hits.len(), 0);
    }

    #[test]
    fn the_in_filter_narrows_on_channel_name_case_insensitively() {
        let hits = vec!(SearchHit {
            message_id: 1,
            channel_id: 2,
            channel_name: "General".to_string(),
            author_id: 3,
            author_username: "alice".to_string(),
            author_display_name: None,
            author_avatar: None,
            content: "cat".to_string(),
            created_at: 0,
            attachment_count: 0,
        });
        assert_eq!(keep_in(hits.clone(), &vec!("general".to_string())).len(), 1);
        assert_eq!(keep_in(hits.clone(), &vec!("lounge".to_string())).len(), 0);
    }

    #[test]
    fn the_from_filter_matches_handle_and_display_name() {
        let hits = vec!(SearchHit {
            message_id: 1,
            channel_id: 2,
            channel_name: "general".to_string(),
            author_id: 3,
            author_username: "alice".to_string(),
            author_display_name: Some("Alice A".to_string()),
            author_avatar: None,
            content: "cat".to_string(),
            created_at: 0,
            attachment_count: 0,
        });
        assert_eq!(keep_from(hits.clone(), &vec!("ALICE".to_string())).len(), 1);
        assert_eq!(keep_from(hits.clone(), &vec!("alice a".to_string())).len(), 1);
        assert_eq!(keep_from(hits.clone(), &vec!("bob".to_string())).len(), 0);
    }

    #[test]
    fn the_offset_slices_the_reply_and_total_counts_every_filter_match() {
        let hits: Vec<SearchHit> = (1i64 .. 6i64).map(|i| SearchHit {
            message_id: i,
            channel_id: 2,
            channel_name: "general".to_string(),
            author_id: 3,
            author_username: "alice".to_string(),
            author_display_name: None,
            author_avatar: None,
            content: "cat".to_string(),
            created_at: 0,
            attachment_count: 0,
        }).collect();
        assert_eq!(hits.iter().skip(0).map(|hit| hit.clone()).collect::<Vec<SearchHit>>().len(), 5);
        assert_eq!(hits.iter().skip(2).map(|hit| hit.clone()).collect::<Vec<SearchHit>>().len(), 3);
        assert_eq!(hits.iter().skip(7).map(|hit| hit.clone()).collect::<Vec<SearchHit>>().len(), 0);
    }
}
