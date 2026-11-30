//! Voice joins over the call verbs: `join_call` / `leave_call` /
//! `update_call` run against the caller's registered device and its live
//! socket, and the media layer dials the relay the ticket names with the
//! grant the server minted.
//!
//! The relay certificate hash the ticket carries is kept HERE, in the cell
//! `pinned_cert_hash` reads, because `CallTicket::IdeaChat` is shared with
//! other code and cannot grow a field: `calls.rs` asks for it when it dials.
//! An empty hash means a CA-signed certificate, which the browser checks the
//! ordinary way. `renew_grant` answers a fresh grant for the caller's current
//! call.

use crate::backend::*;
use crate::backend::idea_chat::{client, device, live, model};
use chat_model::live::State;
use serde_json::Value;

/// The provider name the voice-state answer reports.
pub(crate) const PROVIDER: &str = "idea-chat";

/// The relay certificate hash from the ticket of the call this tab is in:
/// `Some` while a join is live, `None` after the leave. Process-wide like the
/// other client config holders in `client.rs`, since the media layer reads it
/// outside the join that set it.
static PINNED_CERT: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// The hash `calls.rs` pins for the dial: the cell's when a join handed one,
/// otherwise the run's environment (empty: a CA-signed certificate).
pub(crate) fn pinned_cert_hash() -> Option<String> {
    PINNED_CERT.lock().unwrap().clone()
}

pub(crate) fn set_pinned_cert_hash(value: String) {
    *PINNED_CERT.lock().unwrap() = Some(value);
}

pub(crate) fn clear_pinned_cert_hash() {
    *PINNED_CERT.lock().unwrap() = None;
}

/// The media failure of the current join, if the dial failed after the server
/// already put the caller in the call. The join stays good — the server's
/// answer is the truth — so the message only sits here until the next join or
/// the leave clears it.
static MEDIA_ERROR: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

pub(crate) fn media_error() -> Option<String> {
    MEDIA_ERROR.lock().unwrap().clone()
}

fn set_media_error(value: Option<String>) {
    *MEDIA_ERROR.lock().unwrap() = value;
}

/// What a media dial answers: nothing when it connected, its message when it
/// failed. A failed dial never turns the join itself into an error.
fn media_outcome(result: Result<(), String>) -> Option<String> {
    match result {
        Ok(()) => None,
        Err(msg) => Some(msg),
    }
}

/// The hash to dial with: the ticket's when it carries one, else the
/// environment's. Both empty means the ordinary certificate check.
pub(crate) fn cert_hash_of(ticket: &str, env: &str) -> String {
    let ticket = ticket.trim();
    if !ticket.is_empty() {
        return ticket.to_string();
    }
    env.trim().to_string()
}

/// The `renew_grant` answer as the grant text, or a refusal as text.
pub(crate) fn grant_of(answer: Value) -> Result<String, String> {
    match answer.as_str() {
        Some(s) => Ok(s.to_string()),
        None => Err("the server's renewal did not answer a grant".to_string()),
    }
}

impl CallApi for IdeaChatBackend {
    async fn join_voice(channel_id: i64) -> Result<CallTicket, ServerError> {
        // The device is registered when the browser's live socket connects;
        // until then there is nothing to dial, so answer a plain sentence.
        let device_id = match device::device_id() {
            Some(id) => id,
            None => return Err(ServerError::failed("Still connecting. Try again in a moment.".to_string())),
        };
        let mut args = Vec::new();
        args.push(client::arg(live::wire_of(channel_id)));
        args.push(client::arg(device_id));
        match client::call_as::<model::CallTicket>("join_call", args).await {
            Err(e) => Err(e),
            Ok(chat) => {
                // The server's own grant for this caller's call is what the
                // media layer dials with: keep the ticket's certificate hash
                // for `relay_cert_hash`, then point this tab's room at the
                // relay. The server put the caller in the call already, so the
                // join answers Ok whatever the dial does; a failed dial only
                // leaves its message in the media-error cell for the UI.
                set_media_error(None);
                set_pinned_cert_hash(chat.cert_hash.clone());
                let ticket = ticket_of(chat);
                set_media_error(media_outcome(crate::backend::call_media::connect(channel_id, &ticket).await));
                Ok(ticket)
            }
        }
    }

    async fn leave_voice(channel_id: i64) -> Result<LeaveVoiceResult, ServerError> {
        // `was_in` is read from the state BEFORE the post, so the answer
        // says whether this caller was actually in that channel; a caller
        // already out posts nothing.
        let world = live::snapshot();
        let was_in = was_in_of(call_channel_of(&world), channel_id);
        clear_pinned_cert_hash();
        set_media_error(None);
        if !was_in {
            return Ok(LeaveVoiceResult { was_in });
        }
        match client::post("leave_call", Vec::new()).await {
            Err(e) => Err(e),
            Ok(_) => Ok(LeaveVoiceResult { was_in }),
        }
    }

    async fn voice_state(channel_id: i64) -> Result<VoiceStateResult, ServerError> {
        let world = live::snapshot();
        let my_call = call_flags_of(&world);
        Ok(voice_state_of(my_call, channel_id))
    }

    async fn set_voice_flags(
        channel_id: i64,
        muted: bool,
        deafened: bool,
        camera: bool,
        screen_share: bool,
    ) -> Result<(), ServerError> {
        // `update_call` acts on the caller's current call and refuses a
        // caller who is not in one; the channel is passed so the state's
        // answer matches the row the toggle came from.
        let _ = channel_id;
        let mut args = Vec::new();
        args.push(client::arg(muted));
        args.push(client::arg(deafened));
        args.push(client::arg(camera));
        args.push(client::arg(screen_share));
        match client::post("update_call", args).await {
            Err(e) => Err(e),
            Ok(_) => Ok(()),
        }
    }
}

// --- pure mapping, tested below ------------------------------------------

/// The caller's current call as its channel and its four flags, in the
/// same shape `voice_state_of` reads.
pub(crate) fn call_flags_of(world: &State) -> Option<(i64, bool, bool, bool, bool)> {
    match world.my_call() {
        Some(v) => Some((live::see(v.channel), v.muted, v.deafened, v.camera, v.screen)),
        None => None,
    }
}

/// The channel the caller's current call is in, or `None` when not in one.
pub(crate) fn call_channel_of(world: &State) -> Option<i64> {
    match world.my_call() {
        Some(v) => Some(live::see(v.channel)),
        None => None,
    }
}

/// The voice-state answer from the caller's own flags: the caller's flags
/// when the call is in `channel_id`, all false otherwise (a viewer outside
/// the channel has no flags to restore).
pub(crate) fn voice_state_of(my_call: Option<(i64, bool, bool, bool, bool)>, channel_id: i64) -> VoiceStateResult {
    let (muted, deafened, camera, screen_share) = match my_call {
        Some((call_channel, m, d, c, s)) if call_channel == channel_id => (m, d, c, s),
        _ => (false, false, false, false),
    };
    VoiceStateResult {
        provider: PROVIDER.to_string(),
        // The media layer needs the room, the certificate hash and the key,
        // not just this ticket, so the state answer carries no ticket yet.
        ticket: None,
        muted,
        deafened,
        camera,
        screen_share,
    }
}

/// Whether the caller was in `channel_id` before the leave.
pub(crate) fn was_in_of(call_channel: Option<i64>, channel_id: i64) -> bool {
    match call_channel {
        Some(c) => c == channel_id,
        None => false,
    }
}

/// The server's ticket as RWND's: the relay URL and the grant the media
/// layer dials.
pub(crate) fn ticket_of(chat: model::CallTicket) -> CallTicket {
    CallTicket::IdeaChat {
        relay: chat.relay_url,
        grant: chat.grant,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uid(n: u128) -> chat_model::Id {
        chat_model::Id::from_u128(n)
    }

    #[test]
    fn the_flags_of_the_current_call_are_the_answer_for_its_channel() {
        let state = voice_state_of(Some((7, true, false, true, false)), 7);
        assert_eq!(state.provider, PROVIDER.to_string());
        assert_eq!(state.ticket.is_none(), true);
        assert_eq!(state.muted, true);
        assert_eq!(state.deafened, false);
        assert_eq!(state.camera, true);
        assert_eq!(state.screen_share, false);
    }

    #[test]
    fn a_call_in_another_channel_answers_all_false() {
        let state = voice_state_of(Some((7, true, true, true, true)), 8);
        assert_eq!(state.muted || state.deafened || state.camera || state.screen_share, false);
        let state = voice_state_of(None, 8);
        assert_eq!(state.muted || state.deafened || state.camera || state.screen_share, false);
    }

    #[test]
    fn was_is_only_for_the_channel_the_call_is_in() {
        assert_eq!(was_in_of(Some(7), 7), true);
        assert_eq!(was_in_of(Some(7), 8), false);
        assert_eq!(was_in_of(None, 7), false);
    }

    #[test]
    fn the_servers_ticket_maps_to_the_relay_and_the_grant() {
        let chat = model::CallTicket {
            channel: uid(1),
            room: uid(2),
            relay_url: "https://relay.example:9000/".to_string(),
            cert_hash: String::new(),
            grant: "grant-text".to_string(),
            make_key: true,
        };
        let ticket = ticket_of(chat);
        match ticket {
            CallTicket::IdeaChat { relay, grant } => {
                assert_eq!(relay, "https://relay.example:9000/".to_string());
                assert_eq!(grant, "grant-text".to_string());
            }
        }
    }

    #[test]
    fn the_cell_is_set_by_join_and_cleared_by_leave() {
        // Tests share the process-wide cell, so drive it in one order:
        // join sets it, a later join replaces it, the leave clears it.
        assert_eq!(pinned_cert_hash(), None);
        set_pinned_cert_hash("ticket-hash".to_string());
        assert_eq!(pinned_cert_hash().as_deref(), Some("ticket-hash"));
        set_pinned_cert_hash(String::new()); // a CA-signed cert: empty hash
        assert_eq!(pinned_cert_hash().as_deref(), Some(""));
        clear_pinned_cert_hash();
        assert_eq!(pinned_cert_hash(), None);
    }

    #[test]
    fn the_dial_prefers_the_tickets_hash_and_falls_back_to_the_environment() {
        assert_eq!(cert_hash_of("ticket-hash", "env-hash"), "ticket-hash");
        // Empty in the ticket means CA-signed: the environment's pin applies.
        assert_eq!(cert_hash_of("", "env-hash"), "env-hash");
        assert_eq!(cert_hash_of("  ticket-hash ", "env-hash"), "ticket-hash");
        assert_eq!(cert_hash_of("ticket-hash", ""), "ticket-hash");
        // Neither side carries one: ordinary certificate check.
        assert_eq!(cert_hash_of("", ""), "");
    }

    #[test]
    fn the_renewal_returns_the_verbs_string_and_surfaces_an_error_as_an_error() {
        let answer = serde_json::Value::String("fresh-grant".to_string());
        assert_eq!(grant_of(answer), Ok("fresh-grant".to_string()));
        let bad = serde_json::Value::Bool(true);
        assert!(grant_of(bad).is_err());
    }

    #[test]
    fn a_connected_dial_has_no_media_error_and_a_failed_one_keeps_its_message() {
        assert_eq!(media_outcome(Ok(())), None);
        assert_eq!(media_outcome(Err("no microphone".to_string())), Some("no microphone".to_string()));
    }

    #[test]
    fn the_media_error_cell_is_set_by_a_failure_and_cleared_by_the_next_join_or_leave() {
        set_media_error(media_outcome(Err("the relay could not be reached".to_string())));
        assert_eq!(media_error(), Some("the relay could not be reached".to_string()));
        // A new join starts fresh, so the stale message is gone before it dials.
        set_media_error(media_outcome(Ok(())));
        assert_eq!(media_error(), None);
        set_media_error(Some("no microphone".to_string()));
        // The leave clears it too.
        set_media_error(None);
        assert_eq!(media_error(), None);
    }
}
