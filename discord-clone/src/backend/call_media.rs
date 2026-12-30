//! A call's media. Everything the voice seam does in this tab — connect and
//! disconnect, mute and deafen, screen share, who is speaking, whether
//! playback is blocked — goes through here to the idea-chat calls in
//! `calls.rs`: `call-session` joined with the signed `call-auth` grant the
//! server minted (see docs/idea-chat-wire.md).

use std::cell::RefCell;
use std::collections::HashSet;

use super::*;
use super::calls;

pub(crate) const NOT_CONNECTED: &str = "There is no connection to this call.";

thread_local! {
    /// The channels this tab holds a call for.
    static CHANNELS: RefCell<HashSet<i64>> = RefCell::new(HashSet::new());
}

fn holds(channel_id: i64) -> bool {
    CHANNELS.with(|c| c.borrow().contains(&channel_id))
}

fn remember(channel_id: i64) {
    CHANNELS.with(|c| {
        c.borrow_mut().insert(channel_id);
    });
}

fn forget(channel_id: i64) {
    CHANNELS.with(|c| {
        c.borrow_mut().remove(&channel_id);
    });
}

fn forget_all() {
    for channel in CHANNELS.with(|c| c.take()) {
        crate::backend::video_feeds::drop_channel(channel);
    }
}

/// Point this tab's media at `ticket` for `channel_id`, in place of whatever
/// call it holds.
pub(crate) async fn connect(channel_id: i64, ticket: &CallTicket) -> Result<(), String> {
    forget_all();
    match ticket {
        CallTicket::IdeaChat { relay, grant } => {
            calls::connect(channel_id, relay.clone(), grant.clone()).await?;
            remember(channel_id);
            Ok(())
        }
    }
}

/// The channels this tab holds media for.
pub(crate) fn live_channels() -> Vec<i64> {
    calls::live_channels()
}

/// Drop this tab's media for `channel_id`.
pub(crate) async fn disconnect(channel_id: i64) -> bool {
    forget(channel_id);
    crate::backend::video_feeds::drop_channel(channel_id);
    calls::disconnect(channel_id).await
}

/// Drop the call this tab holds, if any, and how loud it plays whom.
pub(crate) fn end() {
    forget_all();
    calls::hang_up();
    calls::forget_volumes();
}

/// Whether the call in `channel_id` is connected.
pub(crate) fn is_open(channel_id: i64) -> bool {
    holds(channel_id) && calls::is_open()
}

pub(crate) fn mic_state() -> String {
    calls::mic_state()
}

/// Apply this tab's mute (the mic) and deafen (local playback) to the call it
/// holds and to those it joins later.
pub(crate) fn hush(mic_off: bool, deafened: bool) {
    calls::hush(mic_off, deafened);
}

/// LOCAL ONLY (nothing is sent to the room): our volume on one remote's
/// audio, keyed by their RWND user id — the idea-chat relay applies it to
/// every connection that user has and to any they open later, through this
/// tab's own `Call`.
pub(crate) fn set_user_volume(channel_id: i64, user_id: i64, position: f32) -> Result<(), String> {
    if !holds(channel_id) {
        return Err(NOT_CONNECTED.to_string());
    }
    calls::set_user_volume(channel_id, user_id, position);
    Ok(())
}

/// Which shared screens this tab is sent. See `calls::watch_streams`.
pub(crate) fn watch_streams(channel_id: i64, shown: &[i64], heard: &[i64], passed: &[i64]) {
    if holds(channel_id) {
        calls::watch_streams(shown, heard, passed);
    }
}

/// LOCAL ONLY: how loud one remote's screen share is, on top of their volume.
pub(crate) fn set_stream_volume(channel_id: i64, user_id: i64, position: f32) {
    if holds(channel_id) {
        calls::set_stream_volume(user_id, position);
    }
}

pub(crate) fn get_stream_volume(user_id: i64) -> f32 {
    calls::get_stream_volume(user_id)
}

/// LOCAL ONLY: mute or unmute one remote in this tab, keeping their volume
/// (unmuting restores it).
pub(crate) fn set_user_mute(channel_id: i64, user_id: i64, on: bool) -> Result<(), String> {
    if !holds(channel_id) {
        return Err(NOT_CONNECTED.to_string());
    }
    calls::set_user_mute(channel_id, user_id, on);
    Ok(())
}

/// This tab's remembered slider position for `user_id` (1.0 = as sent).
pub(crate) fn get_user_volume(channel_id: i64, user_id: i64) -> f32 {
    calls::get_user_volume(channel_id, user_id)
}

/// Whether this tab has `user_id` locally muted.
pub(crate) fn get_user_muted(channel_id: i64, user_id: i64) -> bool {
    calls::get_user_muted(channel_id, user_id)
}

/// This tab's whole local volume table, for the robot hook.
pub(crate) fn volume_state() -> String {
    calls::volume_state()
}

/// Start or stop sharing this tab's screen (and its sound where the browser can).
pub(crate) async fn set_screen_share(channel_id: i64, on: bool) -> Result<(), String> {
    if holds(channel_id) {
        return calls::set_screen_share(channel_id, on).await;
    }
    // Nothing to stop when not connected; starting needs a call.
    if on { Err(NOT_CONNECTED.to_string()) } else { Ok(()) }
}

/// Turn this tab's camera on or off.
pub(crate) async fn set_camera(channel_id: i64, on: bool) -> Result<(), String> {
    if holds(channel_id) {
        return calls::set_camera(channel_id, on).await;
    }
    if on { Err(NOT_CONNECTED.to_string()) } else { Ok(()) }
}

/// Refresh the videos this tab can show for `channel_id`; true when that changed.
/// idea-chat's call-video produces them per participant.
pub(crate) async fn refresh_videos(channel_id: i64) -> bool {
    let feeds = if holds(channel_id) { calls::videos(channel_id).await } else { Vec::new() };
    crate::backend::video_feeds::update(channel_id, feeds)
}

/// Whether this tab shares its screen in `channel_id`.
pub(crate) fn is_screen_sharing(channel_id: i64) -> bool {
    holds(channel_id) && calls::is_screen_sharing()
}

/// Whether the share in `channel_id` was ended with the browser's own control.
pub(crate) fn screen_share_ended(channel_id: i64) -> bool {
    holds(channel_id) && calls::screen_share_ended()
}

/// Whether this tab's camera is on in `channel_id`.
pub(crate) fn is_camera_on(channel_id: i64) -> bool {
    holds(channel_id) && calls::is_camera_on()
}

/// The user ids speaking in `channel_id` right now.
pub(crate) async fn speaking_ids(channel_id: i64) -> Vec<i64> {
    if holds(channel_id) { calls::speaking_ids(channel_id).await } else { Vec::new() }
}

/// Whether the browser is still holding the call's audio back.
pub(crate) async fn audio_blocked(channel_id: i64) -> bool {
    holds(channel_id) && calls::audio_blocked(channel_id).await
}

/// The call's audio elements as JSON, for the robot hook ("[]" outside a call).
pub(crate) fn audio_state(channel_id: i64) -> String {
    if holds(channel_id) { calls::audio_state(channel_id) } else { "[]".to_string() }
}
