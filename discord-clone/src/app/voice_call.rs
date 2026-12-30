//! Getting into a voice channel's call and out of it again, following how the
//! call does meanwhile, and what this tab sends into it.
//!
//! The server lets this account into a call at once, and everybody sees it
//! there. The sound takes a moment more: the browser asks for the microphone,
//! and the call's own server is dialled. Either can fail while the server goes
//! on counting this account in. So there are three things to show: the channel
//! being joined, the one joined, and what is wrong with its call.
//!
//! Every button that turns the microphone, the sound, the camera or the screen
//! on or off does it here. What is turned off stops at once. What is turned on
//! waits for the person, whom the browser asks before it starts a camera or a
//! screen, and for the server, which may not allow it.

use std::cell::Cell;
use std::future::Future;

use super::*;
use crate::backend::VoiceFlags;
use crate::icon_button::Press;
use discord_server::voice::VoiceUser;

/// A voice channel this tab is on its way into.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Joining {
    pub(super) server: i64,
    pub(super) channel: i64,
    /// Tells two tries at the same channel apart.
    attempt: u32,
}

/// How long a join may take before it is tried again, but not while the browser
/// asks for the microphone, and how often it is.
const JOIN_MS: i32 = 12_000;
const JOINS: u32 = 3;
/// How long after a call was lost it is dialled again, time after time; and how
/// long one has to stand before that starts over.
const DIAL_AGAIN_MS: [i32; 3] = [1_200, 4_000, 10_000];
const STANDS_ASKS: u32 = 75;
/// How soon after joining the server may only have meant the connection that
/// this tab had before, as when the page was loaded again.
const JUST_JOINED_ASKS: u32 = 25;

/// How often the call is asked who is speaking.
const ASK_MS: i32 = 400;

thread_local! {
    static ATTEMPTS: Cell<u32> = const { Cell::new(0) };
    /// Moves when another call is followed, which ends the asking for the one before.
    static FOLLOWED: Cell<u32> = const { Cell::new(0) };
    /// Moves with everything the server is told about what this tab sends.
    /// Only the answer to the last of it counts.
    static TOLD: Cell<u32> = const { Cell::new(0) };
    /// How often in a row the call was dialled again by itself, and how often
    /// it was asked since it last was joined.
    static AGAIN: Cell<u32> = const { Cell::new(0) };
    static ASKED: Cell<u32> = const { Cell::new(0) };
}

fn next(count: &Cell<u32>) -> u32 {
    count.set(count.get().wrapping_add(1));
    count.get()
}

/// The server and the voice channel this tab is on its way into, or else in.
pub(super) fn current(joining: Option<Joining>, joined: Option<(u32, u32)>) -> Option<(i64, i64)> {
    joining.map(|on| (on.server, on.channel)).or(joined.map(|(server, at)| (server.into(), at.into())))
}

/// Join the call in `channel`, in place of the one this tab is in. For the
/// channel it is in already, dial that call again.
pub(super) fn join(s: &ShellState, server: i64, channel: i64) {
    crate::backend::wake_sound();
    AGAIN.with(|n| n.set(0));
    dial(s, server, channel, 1);
}

/// The `nth` time in a row.
fn dial(s: &ShellState, server: i64, channel: i64, nth: u32) {
    let s = s.clone();
    let ShellState { joining, joined_voice, call_trouble, voice_error, voice_stage, stage_picked, stage_watching, .. } = s.clone();
    let on = Joining { server, channel, attempt: ATTEMPTS.with(next) };
    let again = joined_voice.peek().is_some_and(|(_, at)| i64::from(at) == channel);
    joining.set(Some(on));
    voice_error.set(None);
    // Its stage opens when the call is there.
    if !again {
        voice_stage.set(Some(channel));
        stage_picked.set(None);
        stage_watching.set(Vec::new());
    }
    TOLD.with(next);
    crate::backend::hush(shown(&s));
    give_up_waiting(&s, on, nth);
    runtime_core::spawn_then_in(&crate::app::shell_alive(), crate::backend::join_voice(channel), move |answer| {
        // Left again meanwhile, or another channel was pressed.
        if joining.peek() != Some(on) {
            return;
        }
        joining.set(None);
        if let Err(why) = answer {
            voice_error.set(Some((channel, why)));
            return;
        }
        joined_voice.set(Some((server as u32, channel as u32)));
        ASKED.with(|n| n.set(0));
        if !again && voice_stage.peek() == Some(channel) {
            mobile::show(mobile::Pane::Chat);
        }
        call_trouble.set(crate::backend::call_trouble(channel));
        // Nobody has asked for a camera or a screen in this call yet.
        let flags = VoiceFlags { camera: false, screen_share: false, ..shown(&s) };
        // To the server somebody new has an open microphone, and somebody who dials again sends what they sent before.
        if again || flags != VoiceFlags::default() {
            tell(&s, channel, flags, flags);
        } else {
            show(&s, flags);
        }
    });
}

/// Nothing on the way into a call says that it will not answer: after a while
/// try again, and in the end say so.
fn give_up_waiting(s: &ShellState, on: Joining, nth: u32) {
    let s = s.clone();
    runtime_core::after_ms_detached(JOIN_MS, move || {
        if !s.joining.is_alive() || s.joining.peek() != Some(on) {
            return;
        }
        if crate::backend::asking_for_mic() {
            give_up_waiting(&s, on, nth);
        } else if nth < JOINS {
            dial(&s, on.server, on.channel, nth + 1);
        } else {
            leave(&s);
            crate::toast::failed("The call did not connect. Check your connection and try again.");
        }
    });
}

/// Dial a call that was lost again by itself, unless that did not help before
/// or only the person can help: `why` is about their microphone.
fn dial_again(s: &ShellState, why: &str) {
    let nth = AGAIN.with(Cell::get);
    let Some(wait) = DIAL_AGAIN_MS.get(nth as usize) else { return };
    if why.contains("microphone") {
        return;
    }
    AGAIN.with(|n| n.set(nth + 1));
    let (s, joined) = (s.clone(), s.joined_voice.peek());
    runtime_core::after_ms_detached(*wait, move || {
        if !s.joined_voice.is_alive() || s.joining.peek().is_some() || s.joined_voice.peek() != joined || s.call_trouble.peek().is_none() {
            return;
        }
        if let Some((server, channel)) = joined {
            dial(&s, server.into(), channel.into(), 1);
        }
    });
}

/// Show the stage of the call in `channel`.
pub(super) fn open_stage(s: &ShellState, channel: i64) {
    s.voice_stage.set(Some(channel));
    mobile::show(mobile::Pane::Chat);
}

/// Watch the screen that `user` shares in `channel`, joining the call there if
/// this tab is in another or in none.
pub(super) fn watch(s: &ShellState, server: i64, channel: i64, user: i64) {
    if current(s.joining.peek(), s.joined_voice.peek()).is_some_and(|(_, at)| at == channel) {
        open_stage(s, channel);
    } else {
        join(s, server, channel);
    }
    let from = s.stage_picked.peek().filter(|(_, screen)| *screen).map(|(user, _)| user);
    s.stage_watching.set(crate::stage_layout::watched_with(&s.stage_watching.peek(), from, user));
    s.stage_picked.set(Some((user, true)));
}

/// Have the call send this tab the screens it watches and no other. While the
/// stage is away and they have no window of their own, only their sound.
fn tell_watched(s: &ShellState) {
    let Some((_, channel)) = s.joined_voice.peek() else { return };
    let channel = i64::from(channel);
    let me = crate::auth::CURRENT_USER_ID.load(std::sync::atomic::Ordering::SeqCst);
    let sharers: Vec<i64> = match s.live_voice_roster.borrow().get(&channel) {
        Some(people) => people.iter().filter(|p| p.screen_share && p.user_id != me).map(|p| p.user_id).collect(),
        None => return,
    };
    let watching = s.stage_watching.peek();
    // Whoever stopped sharing is watched again only when asked for again.
    let heard: Vec<i64> = watching.iter().copied().filter(|u| sharers.contains(u)).collect();
    if heard.len() != watching.len() {
        s.stage_watching.set(heard.clone());
    }
    let open = s.stage_shown.peek() == Some(channel);
    let shown: Vec<i64> = heard.iter().copied().filter(|&u| open || crate::voice_stage::popped_out(u)).collect();
    let passed: Vec<i64> = sharers.into_iter().filter(|u| !shown.contains(u)).collect();
    crate::backend::watch_streams(channel, &shown, &heard, &passed);
}

/// Leave the call, or give up joining one.
pub(super) fn leave(s: &ShellState) {
    let ShellState { joining, joined_voice, voice_stage, .. } = s.clone();
    let mut left: Vec<i64> = joining.peek().map(|on| on.channel).into_iter().collect();
    left.extend(joined_voice.peek().map(|(_, at)| i64::from(at)).filter(|at| !left.contains(at)));
    joining.set(None);
    joined_voice.set(None);
    voice_stage.set(None);
    for channel in left {
        runtime_core::spawn_then_in(&crate::app::shell_alive(), crate::backend::leave_voice(channel), |answer| {
            if let Err(why) = answer {
                crate::toast::failed(why);
            }
        });
    }
}

/// Leave the call, or give up joining one, whose channel is gone. No roster
/// says so.
pub(super) fn leave_gone(s: &ShellState) {
    let Some((server, channel)) = current(s.joining.peek(), s.joined_voice.peek()) else { return };
    if !crate::backend::channel_gone(channel) {
        return;
    }
    leave(s);
    // When the whole server is gone, `start::told_servers` says that.
    if crate::backend::in_server(server) {
        crate::toast::failed("The voice channel is gone, so you left the call.");
    }
}

/// Take over what the server says of who is in which call. It can take this
/// account out of the one it is in here, as when the connection to it was
/// lost. Answers whether it did.
pub(super) fn heard_rosters(s: &ShellState, take_over: impl FnOnce(&mut HashMap<i64, Vec<VoiceUser>>)) -> bool {
    let me = crate::auth::CURRENT_USER_ID.load(std::sync::atomic::Ordering::SeqCst);
    let here = s.joined_voice.peek().map(|(_, at)| i64::from(at));
    let in_it = |all: &HashMap<i64, Vec<VoiceUser>>| {
        here.and_then(|at| all.get(&at)).is_some_and(|people| people.iter().any(|p| p.user_id == me))
    };
    let mut all = s.live_voice_roster.borrow_mut();
    // Just joined, this account may not be on the list yet.
    let was_in = in_it(&all);
    take_over(&mut all);
    let taken_out = was_in && !in_it(&all);
    // Somebody who left takes their open volume menu with them.
    for menu in [s.voice_row_menu, s.voice_tile_menu] {
        if menu.peek().is_some_and(|id| !all.values().flatten().any(|p| p.user_id == id)) {
            menu.set(None);
        }
    }
    drop(all);
    s.live_voice_rev.update(|r| r.wrapping_add(1));
    if taken_out && s.joining.peek().is_some() {
        // On the way into another channel.
        s.joined_voice.set(None);
    } else if taken_out && ASKED.with(Cell::get) < JUST_JOINED_ASKS && AGAIN.with(Cell::get) == 0 {
        AGAIN.with(|n| n.set(1));
        if let Some((server, channel)) = s.joined_voice.peek() {
            dial(s, server.into(), channel.into(), 1);
        }
    } else if taken_out {
        leave(s);
    }
    taken_out
}

/// While this tab is in a call, ask it who is speaking, which videos there are
/// and whether it still holds. The shell calls this once, and the call ends with
/// it.
pub(super) fn follow(s: &ShellState) {
    runtime_core::on_scope_drop(crate::backend::end_calls);
    let s = s.clone();
    {
        // At once when something else is watched; for who starts or stops to share, see `ask`.
        let s = s.clone();
        runtime_core::effect!({
            let _ = (s.stage_watching.get(), s.stage_shown.get());
            runtime_core::untrack(|| tell_watched(&s));
        });
    }
    runtime_core::effect!({
        let joined = s.joined_voice.get();
        runtime_core::untrack(|| {
            let turn = FOLLOWED.with(next);
            match joined {
                Some((_, at)) => ask(&s, at.into(), turn),
                None => {
                    TOLD.with(next);
                    s.camera.set(false);
                    s.screen_share.set(false);
                    s.call_trouble.set(None);
                    if crate::backend::clear_speaking() {
                        s.live_voice_rev.update(|r| r.wrapping_add(1));
                    }
                }
            }
        });
    });
}

/// What is said while the browser holds the sound back.
pub(super) const BLOCKED: &str = "Tap anywhere to turn the sound on.";

/// Ask the call in `channel` now and then, until `turn` is over.
fn ask(s: &ShellState, channel: i64, turn: u32) {
    let s = s.clone();
    runtime_core::after_ms_detached(ASK_MS, move || {
        if FOLLOWED.with(Cell::get) != turn || !s.joined_voice.is_alive() {
            return;
        }
        runtime_core::spawn_then_in(
            &crate::app::shell_alive(),
            async move {
                let speaking = crate::backend::refresh_speaking(channel).await;
                let videos = crate::backend::refresh_video_feeds(channel).await;
                let blocked = crate::backend::call_audio_blocked(channel).await;
                (speaking || videos, blocked)
            },
            move |(changed, blocked)| {
                if changed {
                    s.live_voice_rev.update(|r| r.wrapping_add(1));
                }
                tell_watched(&s);
                // Asked for what it learns of the microphone on the way.
                let _ = crate::backend::mic_level();
                let err = s.voice_error;
                let showing = matches!(err.get(), Some((c, ref m)) if c == channel && m == BLOCKED);
                if blocked && !showing {
                    err.set(Some((channel, BLOCKED.to_string())));
                } else if !blocked && showing {
                    err.set(None);
                }
                // While the call is dialled again, the old one's end is no news.
                if s.joining.peek().is_none() {
                    let trouble = crate::backend::call_trouble(channel);
                    // Without a connection the camera would watch for nobody. A share ends also by the browser's own button.
                    let now = shown(&s);
                    let sends = trouble.is_none();
                    let kept = (now.camera && sends, now.screen_share && sends && !crate::backend::screen_share_ended(channel));
                    if kept != (now.camera, now.screen_share) {
                        change(&s, |flags| (flags.camera, flags.screen_share) = kept);
                    }
                    let asked = ASKED.with(next);
                    match &trouble {
                        Some(why) if s.call_trouble.peek().is_none() || asked == 1 => dial_again(&s, why),
                        None if asked == STANDS_ASKS => AGAIN.with(|n| n.set(0)),
                        _ => {}
                    }
                    s.call_trouble.set(trouble);
                }
                ask(&s, channel, turn);
            },
        );
    });
}

/// The press of a button that does `what`.
pub(super) fn press(s: &ShellState, what: fn(&ShellState)) -> Press {
    let s = s.clone();
    Press::from(move || what(&s))
}

/// What this tab sends, as its buttons show it.
fn shown(s: &ShellState) -> VoiceFlags {
    VoiceFlags {
        muted: s.muted.peek(),
        deafened: s.deafened.peek(),
        camera: s.camera.peek(),
        screen_share: s.screen_share.peek(),
    }
}

fn show(s: &ShellState, flags: VoiceFlags) {
    s.muted.set(flags.muted);
    s.deafened.set(flags.deafened);
    s.camera.set(flags.camera);
    s.screen_share.set(flags.screen_share);
}

/// Change what this tab sends. Outside a call there is nobody to tell.
fn change(s: &ShellState, how: impl FnOnce(&mut VoiceFlags)) {
    let now = shown(s);
    let mut to = now;
    how(&mut to);
    match s.joined_voice.peek() {
        Some((_, channel)) => tell(s, channel.into(), now, to),
        None => {
            show(s, to);
            crate::backend::hush(to);
        }
    }
}

/// Go from `now` to `to`, and tell the others in the call. A camera or a
/// screen that is on in `to` runs already.
fn tell(s: &ShellState, channel: i64, now: VoiceFlags, to: VoiceFlags) {
    let turn = TOLD.with(next);
    let least = now.least(to);
    let meanwhile = VoiceFlags { muted: least.muted, deafened: least.deafened, ..to };
    show(s, meanwhile);
    crate::backend::hush(meanwhile);
    let s = s.clone();
    runtime_core::spawn_then_in(
        &crate::app::shell_alive(),
        async move {
            crate::backend::stop_captures(channel, to).await;
            let answer = crate::backend::set_voice_flags(channel, to).await;
            if answer.is_err() {
                crate::backend::stop_captures(channel, least).await;
            }
            answer
        },
        move |answer| {
            if TOLD.with(Cell::get) != turn {
                return;
            }
            let then = if answer.is_ok() { to } else { least };
            show(&s, then);
            crate::backend::hush(then);
            if let Err(why) = answer {
                crate::toast::failed(why);
            }
        },
    );
}

/// Run `capture`, for which the browser may ask the person first, and then
/// tell the others of it. It answers false when nothing came of it.
fn start<F>(s: &ShellState, capture: fn(i64) -> F, how: fn(&mut VoiceFlags))
where
    F: Future<Output = Result<bool, String>> + 'static,
{
    let Some((_, channel)) = s.joined_voice.peek() else { return };
    let s = s.clone();
    runtime_core::spawn_then_in(&crate::app::shell_alive(), capture(channel.into()), move |started| match started {
        Ok(true) => change(&s, how),
        Ok(false) => {}
        Err(why) => crate::toast::failed(why),
    });
}

/// Turn the microphone off, or on again. It is off as well while this tab is
/// deafened, so turning it on then brings back the sound too.
pub(super) fn toggle_mute(s: &ShellState) {
    change(s, |flags| {
        if flags.muted || flags.deafened {
            (flags.muted, flags.deafened) = (false, false);
        } else {
            flags.muted = true;
        }
    });
}

/// Turn everybody's sound off, or on again.
pub(super) fn toggle_deafen(s: &ShellState) {
    change(s, |flags| flags.deafened = !flags.deafened);
}

pub(super) fn toggle_camera(s: &ShellState) {
    if s.camera.peek() {
        change(s, |flags| flags.camera = false);
    } else {
        start(s, crate::backend::start_camera, |flags| flags.camera = true);
    }
}

/// Stop sharing the screen, or ask at which size and rate to share it.
pub(super) fn toggle_share(s: &ShellState) {
    if s.screen_share.peek() {
        change(s, |flags| flags.screen_share = false);
    } else {
        s.share_dialog_open.set(true);
    }
}

/// Share the screen, now that the dialog has its answers.
pub(super) fn share_screen(s: &ShellState) {
    start(s, crate::backend::start_screen_share, |flags| flags.screen_share = true);
}

#[cfg(test)]
mod tests {
    use super::{current, Joining, VoiceFlags};

    #[test]
    fn the_channel_being_joined_comes_before_the_one_joined() {
        let joining = Joining { server: 1, channel: 7, attempt: 1 };
        assert_eq!(current(Some(joining), Some((2, 8))), Some((1, 7)));
        assert_eq!(current(None, Some((2, 8))), Some((2, 8)));
        assert_eq!(current(None, None), None);
    }

    #[test]
    fn what_is_turned_off_does_not_wait_and_what_is_turned_on_does() {
        let open = VoiceFlags::default();
        let muted = VoiceFlags { muted: true, ..open };
        assert_eq!(open.least(muted), muted);
        assert_eq!(muted.least(open), muted);
        let filming = VoiceFlags { camera: true, ..open };
        assert_eq!(filming.least(open), open);
        assert_eq!(open.least(filming), open);
    }
}
