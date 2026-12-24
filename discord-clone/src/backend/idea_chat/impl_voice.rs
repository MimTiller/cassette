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
/// answer is the truth — so the message sits here, for `call_trouble`, until
/// the next join or the leave clears it.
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
        Err(msg) => Some(for_the_caller(&msg).map(str::to_string).unwrap_or(msg)),
    }
}

/// The dial's words are for whoever runs the relay ("is its UDP port reachable
/// from here?"). For the common failures, what the person in the call can do.
fn for_the_caller(why: &str) -> Option<&'static str> {
    if why.contains("permission was refused") {
        Some("The microphone is blocked. Allow it, then try again.")
    } else if why.contains("no audio device") {
        Some("No microphone was found. Connect one, then try again.")
    } else if why.starts_with("microphone: ") {
        Some("The microphone could not be opened. Another app may be using it.")
    } else if ["did not answer", "did not let us in", "did not open"].iter().any(|said| why.contains(said)) {
        Some("The call's server could not be reached.")
    } else {
        None
    }
}

/// Whether a dial failed on the noise suppression model. Everything else fails
/// the same way without it, and takes as long to.
#[cfg(any(target_arch = "wasm32", target_os = "android", test))]
pub(crate) fn is_about_the_model(why: &str) -> bool {
    ["DeepFilterNet", "the model at", "noise suppression"].iter().any(|said| why.contains(said))
}

/// Why the camera did not start, for the person who pressed its button.
pub(crate) fn camera_trouble(why: &str) -> String {
    if why.contains("permission denied") {
        "The camera is blocked. Allow it, then try again.".to_string()
    } else if why.contains("no camera device") {
        "No camera was found. Connect one, then try again.".to_string()
    } else if why.starts_with("camera: ") {
        "The camera could not be opened. Another app may be using it.".to_string()
    } else {
        video_trouble(why)
    }
}

/// Why the screen is not shared, for the person who wanted to share it, and
/// nothing when they closed the browser's dialog themselves. A browser without
/// that dialog gives the same answer.
pub(crate) fn screen_trouble(why: &str, has_dialog: bool) -> Option<String> {
    if why.contains("not shared") {
        return (!has_dialog).then(|| "This browser can't share a screen.".to_string());
    }
    Some(video_trouble(why))
}

/// The native apps' calls carry no video.
fn video_trouble(why: &str) -> String {
    if why.contains("not available in this app") {
        "This app can't send video yet.".to_string()
    } else {
        why.to_string()
    }
}

/// The number of this tab's latest join, and whether its call is still wanted.
/// A press on Disconnect, or on another channel, can come before the server
/// has answered the join.
static LATEST_JOIN: std::sync::Mutex<(u32, bool)> = std::sync::Mutex::new((0, false));

fn latest_join() -> (u32, bool) {
    *LATEST_JOIN.lock().unwrap()
}

fn begin_join() -> u32 {
    let mut latest = LATEST_JOIN.lock().unwrap();
    *latest = (latest.0.wrapping_add(1), true);
    latest.0
}

fn give_up_join() {
    LATEST_JOIN.lock().unwrap().1 = false;
}

/// Forget the call this tab is in, or on its way into.
pub(crate) fn let_go() {
    give_up_join();
    clear_pinned_cert_hash();
    set_media_error(None);
}

/// What became of a join while it waited for an answer.
#[derive(Debug, PartialEq)]
enum Standing {
    Wanted,
    /// Its call was left again.
    GivenUp,
    /// Another channel was joined.
    Replaced,
}

fn standing(join: u32, (latest, wanted): (u32, bool)) -> Standing {
    if join != latest {
        Standing::Replaced
    } else if wanted {
        Standing::Wanted
    } else {
        Standing::GivenUp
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
        let join = begin_join();
        match client::call_as::<model::CallTicket>("join_call", args).await {
            Err(e) => Err(e),
            Ok(chat) => {
                match standing(join, latest_join()) {
                    Standing::Wanted => {}
                    // The leave may have reached the server before the join.
                    Standing::GivenUp => {
                        client::post("leave_call", Vec::new()).await?;
                        return Err(ServerError::failed("You left the call before it was joined.".to_string()));
                    }
                    // The newer join takes the caller out of this call.
                    Standing::Replaced => {
                        return Err(ServerError::failed("Another call was joined instead.".to_string()));
                    }
                }
                // The server's own grant for this caller's call is what the
                // media layer dials with: keep the ticket's certificate hash
                // for `relay_cert_hash`, then point this tab's room at the
                // relay. The server put the caller in the call already, so the
                // join answers Ok whatever the dial does; a failed dial only
                // leaves its message in the media-error cell for the UI.
                set_media_error(None);
                set_pinned_cert_hash(chat.cert_hash.clone());
                let ticket = ticket_of(chat);
                let dialled = crate::backend::call_media::connect(channel_id, &ticket).await;
                if standing(join, latest_join()) == Standing::Wanted {
                    set_media_error(media_outcome(dialled));
                }
                Ok(ticket)
            }
        }
    }

    async fn leave_voice(channel_id: i64) -> Result<LeaveVoiceResult, ServerError> {
        // `was_in` is read from the state BEFORE the post, so the answer
        // says whether this caller was actually in that channel; a caller
        // already out posts nothing. Of a channel that is gone the state has
        // forgotten the call, but the server may count the caller in.
        let world = live::snapshot();
        let call = call_channel_of(&world);
        let was_in = was_in_of(call, channel_id);
        let forgotten = call.is_none() && live::is_gone(&world, live::wire_of(channel_id));
        let_go();
        // The microphone goes off with the press, not when the relay has
        // heard of it, which it never does once the link is lost.
        crate::backend::call_media::disconnect(channel_id).await;
        if !was_in && !forgotten {
            return Ok(LeaveVoiceResult { was_in });
        }
        match client::post("leave_call", Vec::new()).await {
            Err(e) => Err(e),
            Ok(_) => Ok(LeaveVoiceResult { was_in }),
        }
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

/// The channel the caller's current call is in, or `None` when not in one.
pub(crate) fn call_channel_of(world: &State) -> Option<i64> {
    match world.my_call() {
        Some(v) => Some(live::see(v.channel)),
        None => None,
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
    fn a_failed_dial_says_what_the_person_in_the_call_can_do() {
        let said = |why: &str| media_outcome(Err(why.to_string())).unwrap();
        assert_eq!(said("microphone: microphone permission was refused"), "The microphone is blocked. Allow it, then try again.");
        assert_eq!(said("microphone: no audio device"), "No microphone was found. Connect one, then try again.");
        assert_eq!(
            said("microphone: NotReadableError: Could not start audio source"),
            "The microphone could not be opened. Another app may be using it."
        );
        for why in [
            "https://relay.example:9000/ did not answer within 5000 ms — is the relay running, and is its UDP port reachable from here?",
            "https://relay.example:9000/ did not let us in: closed — is the grant for this room, and still valid?",
            "https://relay.example:9000/ did not open: closed",
        ] {
            assert_eq!(said(why), "The call's server could not be reached.");
        }
    }

    #[test]
    fn only_a_model_that_is_missing_is_worth_a_second_dial() {
        for why in [
            "could not fetch the DeepFilterNet model: offline",
            "the model at /assets/DeepFilterNet3_onnx.tar.gz is only 2530 bytes — run tools/fetch-model.sh and rebuild",
            "noise suppression is not loaded yet",
        ] {
            assert!(is_about_the_model(why), "{why}");
        }
        for why in ["microphone: no audio device", "https://relay.example:9000/ did not answer within 5000 ms — is the relay running?"] {
            assert!(!is_about_the_model(why), "{why}");
        }
    }

    #[test]
    fn a_camera_that_does_not_start_says_what_to_do() {
        assert_eq!(camera_trouble("camera: camera permission denied"), "The camera is blocked. Allow it, then try again.");
        assert_eq!(camera_trouble("camera: no camera device available"), "No camera was found. Connect one, then try again.");
        assert_eq!(
            camera_trouble("camera: camera backend error: NotReadableError"),
            "The camera could not be opened. Another app may be using it."
        );
        assert_eq!(camera_trouble("video is not available in this app yet (voice is)"), "This app can't send video yet.");
    }

    #[test]
    fn a_closed_screen_dialog_is_no_trouble() {
        let closed = "screen share: not shared (refused, or this browser cannot)";
        assert_eq!(screen_trouble(closed, true), None);
        assert_eq!(screen_trouble(closed, false).as_deref(), Some("This browser can't share a screen."));
        assert_eq!(screen_trouble("video encoder: none", true).as_deref(), Some("video encoder: none"));
    }

    #[test]
    fn a_join_counts_until_it_is_left_or_another_begins() {
        assert_eq!(standing(3, (3, true)), Standing::Wanted);
        assert_eq!(standing(3, (3, false)), Standing::GivenUp);
        assert_eq!(standing(3, (4, true)), Standing::Replaced);
        assert_eq!(standing(3, (4, false)), Standing::Replaced, "whoever left, left the newer one");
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
