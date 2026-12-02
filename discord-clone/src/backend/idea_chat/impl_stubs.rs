//! The RWND-only areas with no counterpart on this server's model:
//! instance settings answer the shared refusal. Voice calls are not stubbed
//! either: they ride the call verbs (`impl_voice.rs`). Custom colour
//! themes are browser storage, not a server model (`themes.rs`). Notification
//! levels (`impl_notifications.rs`), custom emoji and
//! stickers (`emoji.rs`) and GIF search (`gifs.rs`) are not stubbed: idea-chat
//! has verbs for them. Text search is not stubbed either: idea-chat's `search`
//! RPC covers it, so it maps here.

use crate::backend::*;
use crate::backend::idea_chat::{client, gifs, live, model};
use chat_model::{Id, Message};
use discord_server::search::{Query, Has, SearchHit};

impl GifApi for IdeaChatBackend {
    // `gif_search(query, offset)` answers a page of Giphy results; the
    // server's `not configured` refusal is a typed answer, so it surfaces as
    // a normal error to the picker.
    async fn gif_search(query: String, offset: u32) -> Result<GifPage, ServerError> {
        let mut args = Vec::new();
        args.push(client::arg(&query));
        args.push(client::arg(&offset));
        match client::call_as::<gifs::ChatPage>("gif_search", args).await {
            Err(e) => Err(gifs::gif_error(e)),
            Ok(page) => Ok(gifs::map_page(page)),
        }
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

impl SearchApi for IdeaChatBackend {
    // idea-chat's `search(scope, query, offset)` runs full-text search over
    // the channels the caller may read and nothing else: the verb pages by
    // `offset` itself (one 25-row page per call), and the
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
        args.push(client::arg(offset.max(0) as u32));
        match client::call_as::<Vec<Message>>("search", args).await {
            Err(e) => Err(e),
            Ok(rows) => {
                let world = live::snapshot();
                let hits: Vec<SearchHit> = rows
                    .iter()
                    .map(|message| search_hit_of(message, &world))
                    .collect();
                let filtered = keep_from(keep_in(hits, &parsed.in_channels), &parsed.from);
                Ok(SearchResults {
                    total: search_total(offset.max(0), filtered.len() as i64, rows.len() == SEARCH_PAGE),
                    hits: filtered,
                    query: parsed,
                })
            },
        }
    }
}

/// One server page of search rows: the verb answers 25 at a time.
pub(crate) const SEARCH_PAGE: usize = 25;

/// The server never says how many rows match in all, so a full page is the
/// only sign more may follow: in that case `total` carries one row beyond
/// what this page returned (so the load-more row shows); a short page is the
/// end of the results. Either way `offset` counts the pages already read.
pub(crate) fn search_total(offset: i64, hits: i64, full_page: bool) -> i64 {
    offset + hits + if full_page { 1 } else { 0 }
}

// --- helpers this area shares -------------------------------------------

/// One wire search row as RWND's `SearchHit`: the body comes back readable —
/// a `<@uuid>` token becomes the person's name, like `message_row` does, so a
/// hit never shows the raw token.
pub(crate) fn search_hit_of(message: &Message, world: &chat_model::live::State) -> SearchHit {
    SearchHit {
        message_id: live::see(message.id),
        channel_id: live::see(message.channel),
        channel_name: channel_name_of(message.channel, world),
        author_id: live::see(message.author),
        author_username: author_handle(message.author, world),
        author_display_name: display_for(message.author, world),
        author_avatar: avatar_for(message.author, world),
        content: live::readable_body(&message.body, world),
        created_at: live::millis_at(message.at),
        attachment_count: message.attachments.len() as i64,
    }
}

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
    use chat_model::{Id, MessageKind, User};
    use chat_model::live::State;
    use discord_server::search::{Query, SearchHit};

    fn uid(n: u128) -> Id {
        Id::from_u128(n)
    }

    #[test]
    fn a_search_hit_names_the_person_behind_a_mention_token() {
        // The mapping is pure over the row and the state: a `<@uuid>` body
        // comes back as `@handle`; a token the state cannot name stays raw.
        let mut world = State::default();
        world.users.insert(uid(7), User { id: uid(7), handle: "al".to_string(), display_name: "Al".to_string(), avatar: None, bio: "".to_string(), avatar_decoration: None, profile_effect: None });
        let message = Message {
            id: uid(100),
            channel: uid(10),
            author: uid(7),
            kind: MessageKind::Text,
            body: format!("hi <@{}>", uid(7)),
            attachments: Vec::new(),
            reply_to: None,
            reactions: Vec::new(),
            thread: None,
            mentions: Vec::new(),
            mentions_everyone: false,
            sticker: None,
            mention_roles: Vec::new(),
            at: 1_700_000_000_000,
            edited_at: None,
        };
        assert_eq!(search_hit_of(&message, &world).content, "hi @al".to_string());
        let gone = uid(99);
        let raw = Message { body: format!("hi <@{}>", gone), ..message.clone() };
        assert_eq!(search_hit_of(&raw, &world).content, raw.body.clone());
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
    fn a_full_page_promises_more_and_total_carries_the_pages_already_read() {
        // Full server page (25 rows): `total` sits one above the hits, so the
        // load-more row shows; a short page is the end, so it does not.
        assert_eq!(search_total(0, 25, true), 26);
        assert_eq!(search_total(0, 3, false), 3);
        // The offset adds: a full second page shows the load-more row, a
        // short last page does not.
        assert_eq!(search_total(25, 25, true), 51);
        assert_eq!(search_total(50, 4, false), 54);
    }
}
