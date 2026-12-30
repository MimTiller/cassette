//! idea-chat calls: the quic-call relay session this tab drives for a voice
//! channel — the provider half `call_media` reaches through a
//! `CallTicket::IdeaChat`. Join dials the relay through Nicho's
//! `call-session` with the signed grant the server minted, pinning the
//! relay's certificate hash from the join ticket (`impl_voice`'s cell),
//! falling back to the run's environment when the ticket carries none,
//! mute is our mic, deafen is LOCAL ONLY (playback
//! gain 0 here, nothing sent), speaking comes from the session's own
//! detection and the relay's announcements, and the video tiles read the
//! session's per-participant streams. Grants renew through the idea-chat
//! server's `renew_grant` verb so a caller the server voided stops getting
//! them.
//!
//! Web-only like the media under it: a native build keeps no session, so
//! every entry point answers there with a plain no-op.

#[cfg(any(target_arch = "wasm32", target_os = "android"))]
use std::future::Future;
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
use std::pin::Pin;

#[cfg(any(target_arch = "wasm32", target_os = "android"))]
use call_session::{Access, Call, Fetch, Renew, Settings, log, set_muted, sync_screen_audio};
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
use call_audio::{ModelSettings, Processing, Sibilants, Suppression, VoiceStages, taper};
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
use runtime_core::after_ms_detached;
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
use runtime_shared::app_env::app_env;
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
use runtime_shared::time::epoch_millis;

#[cfg(any(target_arch = "wasm32", target_os = "android"))]
use crate::backend::idea_chat::{client, impl_voice};

#[cfg(any(target_arch = "wasm32", target_os = "android"))]
use std::cell::Cell;
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
use std::cell::RefCell;
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
use std::collections::BTreeMap;
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
use std::collections::{HashMap, HashSet};
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
use std::rc::Rc;

#[cfg(any(target_arch = "wasm32", target_os = "android"))]
use crate::backend::call_media::NOT_CONNECTED;
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
use crate::backend::video_feeds::VideoFeed;
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
use crate::errors::friendly;

/// The audio track a remote's datagram rides: main is the microphone.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
const TRACK_MAIN: u8 = 0;
/// A screen share's tracks (its video, and its audio where the browser gave
/// one) ride here.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
const TRACK_SCREEN: u8 = 1;
/// How long past its last live read a remote still counts as playing: the
/// room's announcements hold a word's gaps, and our own marks refresh every
/// quarter-second, so a second past either is a stream that stopped.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
const LIVE_WINDOW_MS: i64 = 1_500;
/// How often the live marks are refreshed between hook reads.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
const WATCH_MS: i32 = 250;

#[cfg(any(target_arch = "wasm32", target_os = "android"))]
thread_local! {
    /// The one live call. Dropping the `Call` hangs up: it closes the link,
    /// releases the mic, and stops every playback output.
    static LIVE: Rc<RefCell<Option<Call>>> = Rc::default();
    /// Moves with every hang-up. A dial that finds it moved was given up
    /// before the relay answered, and does not become the live call.
    static DIAL: Cell<u32> = const { Cell::new(0) };
    /// The channel the live call belongs to, and 0 for none.
    static CHANNEL: RefCell<i64> = RefCell::new(0);
    /// The user our own grant speaks for (the grant's user field): our mic
    /// line's identity in the robot hook.
    static OWN_USER: RefCell<String> = RefCell::new(String::new());
    /// When the live call joined, on `epoch_millis`: the audio elements'
    /// playing position (their clock is wall-clock while they play).
    static JOINED_AT: RefCell<i64> = RefCell::new(0);
    /// Whether our microphone sends silence. The person's own choice, like
    /// [`DEAFENED`]: both hold from one call to the next.
    static MIC_OFF: Cell<bool> = const { Cell::new(false) };
    /// Whether our playback is muted for everyone — LOCAL deafen: gain 0
    /// here, nothing is sent to the room.
    static DEAFENED: Cell<bool> = const { Cell::new(false) };
    /// When each relay number's audio last looked live (their announcement,
    /// or a level the receive loop just updated), on `epoch_millis`.
    static HEARD: RefCell<HashMap<u32, i64>> = RefCell::new(HashMap::new());
    /// Each remote's volume as THIS tab has it: slider position (0.0 silent,
    /// 1.0 as sent, 2.0 double), keyed by RWND user id. LOCAL ONLY:
    /// the gain rides this tab's own `Call`, nothing is sent to the room.
    static VOLUMES: RefCell<HashMap<i64, f32>> = RefCell::new(HashMap::new());
    /// How loud each one's screen share is beside their voice, on the same
    /// scale. LOCAL ONLY.
    static SHARE_VOLUMES: RefCell<HashMap<i64, f32>> = RefCell::new(HashMap::new());
    /// Moves with every camera or screen this tab starts, to tell its own
    /// pictures of them apart.
    static OWN_VIDEO: Cell<u32> = const { Cell::new(0) };
    /// The microphone while its owner listens to it, and which try at that
    /// this is: one given up while the microphone was opening does not start.
    static MIC_TEST: RefCell<Option<call_audio::MicTest>> = const { RefCell::new(None) };
    static MIC_TEST_TURN: Cell<u32> = const { Cell::new(0) };
    /// The microphone the call was opened with, as `voice_prefs` has it.
    static CALL_MIC: RefCell<String> = const { RefCell::new(String::new()) };
    /// Whether the call's microphone was off already, by the server's word.
    static MIC_HELD: Cell<bool> = const { Cell::new(false) };
    /// Which remotes this tab has locally muted (mute keeps the volume:
    /// unmuting restores the position above). LOCAL ONLY.
    static MUTED: RefCell<HashMap<i64, bool>> = RefCell::new(HashMap::new());
}

/// `user_id` as the relay names them: by the UUID that is in their grant.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
fn relay_name(user_id: i64) -> String {
    crate::backend::idea_chat::live::wire_of(user_id).simple().to_string()
}

/// What this tab plays `user_id` at: nothing while it is deafened or has them
/// muted, else their slider's position, through `taper`.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
fn gain_of(user_id: i64) -> f32 {
    if DEAFENED.with(Cell::get) || MUTED.with(|m| m.borrow().get(&user_id).copied().unwrap_or(false)) {
        return 0.0;
    }
    taper(VOLUMES.with(|v| v.borrow().get(&user_id).copied().unwrap_or(1.0)))
}

/// The gains of everybody whose volume was changed, or who was muted, in this
/// tab, by their relay name. The call's gain for everybody else leaves them out.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
fn own_gains() -> HashMap<String, f32> {
    let mut users: HashSet<i64> = VOLUMES.with(|v| v.borrow().keys().copied().collect());
    MUTED.with(|m| users.extend(m.borrow().keys()));
    users.into_iter().map(|user| (relay_name(user), gain_of(user))).collect()
}

/// The gain for everybody [`own_gains`] leaves out.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
fn default_gain() -> f32 {
    if DEAFENED.with(Cell::get) { 0.0 } else { 1.0 }
}

/// Play the live call at the volumes this tab has now.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
fn apply_gains() {
    with_call(|c| {
        c.set_default_volume(default_gain());
        for (user, gain) in own_gains() {
            c.set_user_volume(&user, gain);
        }
    });
}

/// A handle to the live call for the `call-session` functions that take one
/// by reference: a fresh `Rc` of the same cell, so a borrow never crosses a
/// thread_local boundary.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
fn live() -> Rc<RefCell<Option<Call>>> {
    LIVE.with(|l| l.clone())
}

/// Run `f` on the live call, if there is one. The borrow ends inside, so
/// nothing held across an `.await` can keep the call's cell borrowed.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
fn with_call<T>(f: impl FnOnce(&Call) -> T) -> Option<T> {
    LIVE.with(|l| l.borrow().as_ref().map(f))
}

/// The room to dial the relay with, read straight off the grant
/// (`g1.<room>.<user>.<send>.…`): the relay refuses a grant whose room is
/// not the room it is admitted to, so the grant — not a re-derivation —
/// names the room.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) fn room_of(grant: &str) -> String {
    grant.split('.').nth(1).unwrap_or("").to_string()
}

/// The user the grant speaks for (a RWND user id as text): our own mic
/// line's identity, and the other end of the roster's relay-number mapping.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) fn user_of(grant: &str) -> String {
    grant.split('.').nth(2).unwrap_or("").to_string()
}

/// Whether the grant lets us send audio: its send code carries `a`. A caller
/// without Speak gets a grant that sends nothing, and starts with the mic
/// off — the `can_publish` the ticket carries.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) fn can_publish(grant: &str) -> bool {
    grant.split('.').nth(3).unwrap_or("").contains('a')
}

/// The relay's pinned certificate hash for this dial: the join ticket's when
/// it carries one (`impl_voice`'s cell), otherwise the run's environment
/// (empty: a CA-issued certificate, which the browser checks the ordinary
/// way). The run's environment is the browser's own: the server never sees it.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) fn relay_cert_hash() -> String {
    impl_voice::cert_hash_of(
        &impl_voice::pinned_cert_hash().unwrap_or_default(),
        &app_env("IDEA_CHAT_RELAY_CERT_HASH").unwrap_or_default(),
    )
}

/// The microphones and speakers the browser lists, as (id, label, is_microphone).
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) async fn audio_devices() -> Vec<(String, String, bool)> {
    call_audio::list_devices().await.into_iter().map(|d| (d.id, d.label, d.input)).collect()
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) async fn audio_devices() -> Vec<(String, String, bool)> {
    Vec::new()
}

/// Hand the chosen microphone and speaker to the audio layer: the speaker takes effect at once (even mid-call), the microphone
/// from the next capture (the next join).
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) fn apply_audio_devices() {
    let input = crate::voice_prefs::input_device();
    let output = crate::voice_prefs::output_device();
    call_audio::set_preferred_input((!input.is_empty()).then_some(input));
    call_audio::set_preferred_output((!output.is_empty()).then_some(output));
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn apply_audio_devices() {}

/// DeepFilterNet 3's weights: from the page's own origin in a browser, from rwnd.chat in a native app (which has no page).
#[cfg(target_arch = "wasm32")]
const MODEL_PATH: &str = "/assets/DeepFilterNet3_onnx.tar.gz";
#[cfg(not(target_arch = "wasm32"))]
const MODEL_PATH: &str = "https://rwnd.chat/assets/DeepFilterNet3_onnx.tar.gz";

/// What is done to the voice after suppression: the stages' defaults, and what
/// this device's owner chose of them.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
fn voice_stages() -> VoiceStages {
    VoiceStages {
        level: crate::voice_prefs::even_volume(),
        gate_db: crate::voice_prefs::gate(),
        start_gain_db: crate::voice_prefs::mic_gain(),
        echo_guard: crate::voice_prefs::echo_removal(),
        sibilants: match crate::voice_prefs::sibilants() {
            0 => Sibilants::AsTheyAre,
            2 => Sibilants::Softest,
            _ => Sibilants::Softer,
        },
        ..VoiceStages::default()
    }
}

/// Take over what is saved of those choices, in the call and in a test that is
/// running.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) fn apply_voice() {
    call_session::set_voice_processing(&live(), voice_stages());
    MIC_TEST.with(|t| {
        if let Some(test) = t.borrow().as_ref() {
            test.set_voice(VoiceStages { echo_guard: false, ..voice_stages() });
        }
    });
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn apply_voice() {}

/// How this device cleans the microphone.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
fn chosen_suppression() -> Suppression {
    match crate::voice_prefs::load() {
        crate::voice_prefs::OFF => Suppression::Off,
        crate::voice_prefs::BROWSER => Suppression::Browser,
        _ => Suppression::Neural,
    }
}

/// Open the call's microphone again the way it is chosen now.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) async fn reopen_mic() {
    // It starts from the gain it had.
    apply_voice();
    let processing = session_settings(chosen_suppression()).processing;
    if let Err(e) = call_session::reprocess(&live(), processing).await {
        log(&format!("[voice] the microphone stays as it was: {e}"));
    }
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) async fn reopen_mic() {}

/// Play the microphone back to its owner, as a call would send it. A call
/// hears nothing of it: its microphone is off meanwhile.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) async fn start_mic_test() -> Result<(), String> {
    stop_mic_test();
    let turn = MIC_TEST_TURN.with(Cell::get);
    apply_audio_devices();
    let settings = |suppression| {
        let Settings { processing, voice, model, model_path, .. } = session_settings(suppression);
        // Its owner is who is heard in it, not an echo.
        call_audio::SendSettings { processing, voice: VoiceStages { echo_guard: false, ..voice }, model, model_path }
    };
    let mut suppression = chosen_suppression();
    if suppression == Suppression::Neural {
        if let Err(e) = call_audio::prepare_neural(MODEL_PATH).await {
            log(&format!("[voice] noise suppression model unavailable ({e}); testing with the built-in suppressor"));
            suppression = Suppression::Browser;
        }
    }
    let test = call_audio::MicTest::open(settings(suppression)).await?;
    if MIC_TEST_TURN.with(Cell::get) != turn {
        return Ok(());
    }
    // Set again: it may have moved while the microphone opened.
    test.set_voice(VoiceStages { echo_guard: false, ..voice_stages() });
    MIC_TEST.with(|t| t.replace(Some(test)));
    if let Some(off) = with_call(|c| c.muted()) {
        MIC_HELD.with(|h| h.set(off && !MIC_OFF.with(Cell::get)));
        set_muted(&live(), true);
    }
    Ok(())
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) async fn start_mic_test() -> Result<(), String> {
    Err("there is no microphone here".to_string())
}

/// End it, or the opening of it, and give the call its microphone back.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) fn stop_mic_test() {
    MIC_TEST_TURN.with(|t| t.set(t.get().wrapping_add(1)));
    if MIC_TEST.with(|t| t.take()).is_some() {
        let off = MIC_OFF.with(Cell::get) || MIC_HELD.with(|h| h.replace(false));
        if with_call(|c| c.muted()).is_some_and(|now| now != off) {
            set_muted(&live(), off);
        }
    }
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn stop_mic_test() {}

#[cfg(any(target_arch = "wasm32", target_os = "android"))]
fn testing_mic() -> bool {
    MIC_TEST.with(|t| t.borrow().is_some())
}

/// Remember where the leveller settled on the microphone, for the next call.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
fn keep_gain(settled: Option<f32>) {
    if let Some(db) = settled.map(|db| db.round() as i8) {
        // Within a word's difference of what is saved it is the same.
        if (db - crate::voice_prefs::mic_gain()).abs() >= 2 {
            crate::voice_prefs::save_mic_gain(db);
        }
    }
}

/// How the cleaned microphone does: in the test, or else in the call.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) fn mic_level() -> Option<crate::backend::MicLevel> {
    let of = |s: call_audio::Stats, learn: bool| {
        keep_gain(s.settled_gain_db.filter(|_| learn));
        crate::backend::MicLevel { level: s.level, gated: s.gated, distorted: s.distorted }
    };
    let tested = MIC_TEST.with(|t| t.borrow().as_ref().map(|test| of(test.stats(), true)));
    // Another microphone picked in a call is there from the next one on, and
    // is not to get what this one learned.
    let own = CALL_MIC.with(|m| *m.borrow() == crate::voice_prefs::input_device());
    tested.or_else(|| with_call(|c| of(*c.stats.borrow(), own)))
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn mic_level() -> Option<crate::backend::MicLevel> {
    None
}

/// The session's voice settings: the browser's own suppressor on the track,
/// its defaults elsewhere, and our deafen as the starting gain so the first
/// words anyone says are already at the level this device keeps for them.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) fn session_settings(suppression: Suppression) -> Settings {
    Settings {
        processing: Processing {
            echo_cancellation: crate::voice_prefs::echo_removal(),
            suppression,
            auto_gain_control: false,
        },
        voice: voice_stages(),
        model: ModelSettings::default(),
        // DeepFilterNet 3's weights (8 MB), fetched at the first join that wants them; the deploy puts them here.
        model_path: MODEL_PATH,
        // What this tab remembers of people survives a hang-up: the first
        // words a muted or dialed remote says after a rejoin are already at
        // their level.
        gains: own_gains(),
        default_gain: default_gain(),
    }
}

/// Ask the idea-chat server for a fresh grant for the caller's current call:
/// the `call-session` renews halfway through the current one's life through
/// this callback rather than a URL, so the server re-checks permissions on
/// every renewal and a caller it voided simply stops getting them (the
/// session then says through the control channel, and `on_control` hangs up).
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) fn renewal_fetch(_channel_id: i64) -> Fetch {
    Rc::new(move || -> Pin<Box<dyn Future<Output = Result<String, String>>>> {
        Box::pin(async move {
            match client::post("renew_grant", vec![]).await {
                Err(e) => Err(friendly(&e)),
                Ok(answer) => impl_voice::grant_of(answer),
            }
        })
    })
}

/// Dial the relay and hold the call. The ticket carries the relay URL and
/// the signed grant; a refused grant or an unreachable relay answers with
/// `call-session`'s own sentence. A dial that was hung up meanwhile fails too,
/// and lets go of the microphone.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) async fn connect(channel_id: i64, relay: String, grant: String) -> Result<(), String> {
    hang_up();
    let dial = DIAL.with(Cell::get);
    let hear = move |text: String| on_control(dial, text);
    apply_audio_devices();
    CALL_MIC.with(|m| m.replace(crate::voice_prefs::input_device()));
    let access = || Access {
        room: room_of(&grant),
        grant: Some(grant.clone()),
        renew: Some(Renew::With(renewal_fetch(channel_id))),
        key: None,
    };
    // The microphone is cleaned the way this device chose (DeepFilterNet 3 unless changed in Settings > Voice & Video). If the
    // neural model cannot be loaded (offline, file missing) the call still happens, with the browser's own suppressor.
    let suppression = chosen_suppression();
    let joined = call_session::join(&relay, &relay_cert_hash(), access(), session_settings(suppression), hear).await;
    let call = match joined {
        Err(e) if impl_voice::is_about_the_model(&e) && is_latest(dial) => {
            log(&format!("[voice] noise suppression model unavailable ({e}); joining with the built-in suppressor"));
            call_session::join(&relay, &relay_cert_hash(), access(), session_settings(Suppression::Browser), hear).await?
        }
        other => other?,
    };
    if !is_latest(dial) {
        return Err("hung up before the relay answered".to_string());
    }
    let publish = can_publish(&grant);
    LIVE.with(|l| *l.borrow_mut() = Some(call));
    CHANNEL.with(|c| c.replace(channel_id));
    OWN_USER.with(|u| u.replace(user_of(&grant)));
    JOINED_AT.with(|j| j.replace(epoch_millis()));
    HEARD.with(|h| h.borrow_mut().clear());
    if !publish || MIC_OFF.with(Cell::get) || testing_mic() {
        set_muted(&live(), true);
    }
    // The settings are from before the dial, which takes a moment.
    apply_gains();
    for (user, position) in SHARE_VOLUMES.with(|v| v.borrow().clone()) {
        with_call(|c| c.set_share_volume(&relay_name(user), taper(position)));
    }
    // No stream is watched yet.
    watch_streams(&[], &[], &[]);
    watch_audio(channel_id);
    Ok(())
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) async fn connect(_channel_id: i64, _relay: String, _grant: String) -> Result<(), String> {
    Ok(())
}

/// Whether `dial` is still the one that counts.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
fn is_latest(dial: u32) -> bool {
    DIAL.with(Cell::get) == dial
}

/// The session's control channel, for what took the call out of ours: the
/// relay says `revoked` before closing a link the server kicked the caller
/// out of (or `refused …` after a renewal the backend denied); anything
/// else closing it is an ordinary loss, which [`is_open`] tells of. On the
/// first two we hang up: the server no longer lets this caller in, and the
/// call's own state must not keep pretending they are in it. The last words of
/// an earlier `dial` say nothing about the call of now.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) fn on_control(dial: u32, text: String) {
    if is_latest(dial) && (text == "revoked" || text.starts_with("refused")) {
        log("call dropped: the relay took it out");
        hang_up();
    }
}

/// Hang up: dropping the live `Call` closes the link, releases the mic and
/// stops every playback output. Answers whether a call was live.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) fn hang_up() -> bool {
    DIAL.with(|d| d.set(d.get().wrapping_add(1)));
    JOINED_AT.with(|j| j.replace(0));
    OWN_USER.with(|u| u.borrow_mut().clear());
    CHANNEL.with(|c| c.replace(0));
    HEARD.with(|h| h.borrow_mut().clear());
    LIVE.with(|l| l.borrow_mut().take()).is_some()
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn hang_up() -> bool {
    false
}

/// Whether there is a live call and its link to the relay stands.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) fn is_open() -> bool {
    with_call(|c| c.is_open()).unwrap_or(false)
}

/// Where calls have no media there is no link to lose.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn is_open() -> bool {
    true
}

/// Leave the call (the seam's disconnect and channel-switch use this).
pub(crate) async fn disconnect(_channel_id: i64) -> bool {
    hang_up()
}

/// The local per-person volume state is this tab's preference, kept across
/// hangs-up; the gains re-apply at the next join from `session_settings`.

/// The channels this tab holds media for: the one live idea-chat call, if
/// any (the seam's leave and channel-switch use this to pick what to drop).
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) fn live_channels() -> Vec<i64> {
    let ch = CHANNEL.with(|c| *c.borrow());
    if ch != 0 && LIVE.with(|l| l.borrow().is_some()) {
        vec![ch]
    } else {
        Vec::new()
    }
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn live_channels() -> Vec<i64> {
    Vec::new()
}

/// Mute our mic (announced to the room), and deafen
/// LOCAL ONLY: our playback gain goes to 0 for everyone, arriving audio
/// still comes through the link, we simply hear none of it. The live call
/// takes both at once, and the next one starts with them.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) fn hush(mic_off: bool, deafened: bool) {
    MIC_OFF.with(|m| m.set(mic_off));
    // While its owner tests the microphone, the call does without it.
    let off = mic_off || testing_mic();
    if with_call(|c| c.muted()).is_some_and(|now| now != off) {
        set_muted(&live(), off);
    }
    DEAFENED.with(|d| d.set(deafened));
    apply_gains();
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn hush(_mic_off: bool, _deafened: bool) {}

/// What this tab's live call is doing with its microphone: "muted" (it sends silence), "live", or "no call".
/// The browser tests read it to prove a mute button really mutes the call and does not only tell the server.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) fn mic_state() -> String {
    match with_call(|c| c.muted()) {
        Some(true) => "muted".to_string(),
        Some(false) => "live".to_string(),
        None => "no call".to_string(),
    }
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn mic_state() -> String {
    "no call".to_string()
}

/// LOCAL ONLY: our volume on one remote's audio. `position` is
/// the slider's own scale — 1.0 is exactly as sent — and rides through
/// `voice_dsp::taper` into `set_user_volume`, which applies it to every
/// relay number that user holds and to any they open later. The position is
/// remembered across hangs-up so the next join starts at it (see
/// `session_settings`). Nothing is sent to the room: the gain lives in this
/// tab's own `Call`.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) fn set_user_volume(_channel_id: i64, user_id: i64, position: f32) {
    VOLUMES.with(|v| v.borrow_mut().insert(user_id, position));
    with_call(|c| c.set_user_volume(&relay_name(user_id), gain_of(user_id)));
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn set_user_volume(_channel_id: i64, _user_id: i64, _position: f32) {}

/// Be sent the pictures of only those `shown`, and the sound of only those
/// `heard`; `passed` are the others who share a screen. The relay is told only
/// when that changes.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) fn watch_streams(shown: &[i64], heard: &[i64], passed: &[i64]) {
    let names = |users: &[i64]| users.iter().map(|&u| relay_name(u)).collect::<Vec<_>>();
    with_call(|c| c.watch(names(shown), names(heard), names(passed)));
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn watch_streams(_shown: &[i64], _heard: &[i64], _passed: &[i64]) {}

/// LOCAL ONLY: how loud the sound of one remote's screen share is here, on
/// top of their own volume. Remembered like it.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) fn set_stream_volume(user_id: i64, position: f32) {
    SHARE_VOLUMES.with(|v| v.borrow_mut().insert(user_id, position));
    with_call(|c| c.set_share_volume(&relay_name(user_id), taper(position)));
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn set_stream_volume(_user_id: i64, _position: f32) {}

#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) fn get_stream_volume(user_id: i64) -> f32 {
    SHARE_VOLUMES.with(|v| v.borrow().get(&user_id).copied().unwrap_or(1.0))
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn get_stream_volume(_user_id: i64) -> f32 {
    1.0
}

/// LOCAL ONLY: mute or unmute one remote in this tab. Mute keeps the volume
/// above, so unmuting restores it.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) fn set_user_mute(_channel_id: i64, user_id: i64, on: bool) {
    MUTED.with(|m| m.borrow_mut().insert(user_id, on));
    with_call(|c| c.set_user_volume(&relay_name(user_id), gain_of(user_id)));
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn set_user_mute(_channel_id: i64, _user_id: i64, _on: bool) {}

/// Forget everybody's volume and mute.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) fn forget_volumes() {
    VOLUMES.with(|v| v.borrow_mut().clear());
    SHARE_VOLUMES.with(|v| v.borrow_mut().clear());
    MUTED.with(|m| m.borrow_mut().clear());
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn forget_volumes() {}

/// This tab's remembered slider position for `user_id` (1.0 = as sent).
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) fn get_user_volume(_channel_id: i64, user_id: i64) -> f32 {
    VOLUMES.with(|v| v.borrow().get(&user_id).copied().unwrap_or(1.0))
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn get_user_volume(_channel_id: i64, _user_id: i64) -> f32 {
    1.0
}

/// Whether this tab has `user_id` locally muted.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) fn get_user_muted(_channel_id: i64, user_id: i64) -> bool {
    MUTED.with(|m| m.borrow().get(&user_id).copied().unwrap_or(false))
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn get_user_muted(_channel_id: i64, _user_id: i64) -> bool {
    false
}

/// This tab's whole local volume table, as one line per user for the robot
/// hook: `<user id>=<position>,<muted>` ("''" position defaults 1.0).
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) fn volume_state() -> String {
    let mutes: HashMap<i64, bool> = MUTED.with(|m| m.borrow().clone());
    VOLUMES.with(|v| {
        v.borrow()
            .iter()
            .map(move |(u, p)| format!(r"{}:{},{}", u, p, mutes.get(u).map(|b| *b).unwrap_or(false)))
            .collect::<Vec<String>>()
    })
    .join("\n")
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn volume_state() -> String {
    String::new()
}

/// Start or stop sharing this tab's screen (and its sound where the browser
/// can): the session's own video path asks the browser and encodes the
/// share; its audio rides along once `sync_screen_audio` sees the share.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) async fn set_screen_share(_channel_id: i64, on: bool) -> Result<(), String> {
    let Some(video) = with_call(|c| c.video.clone()) else {
        return if on { Err(NOT_CONNECTED.to_string()) } else { Ok(()) };
    };
    OWN_VIDEO.with(|n| n.set(n.get().wrapping_add(1)));
    if on {
        let (height, fps, smooth) = screen_options();
        video.set_screen_options(height, fps);
        video.set_screen_smooth(smooth);
    }
    video.set_screen(on).await?;
    if on {
        sync_screen_audio(&live()).await;
    }
    Ok(())
}

thread_local! {
    /// What the next screen share is sent at: picture height (720 or 1080), frames per second (15, 30 or 60), and whether it
    /// goes for smoothness over quality, as the "Share your screen" dialog chose.
    static SCREEN_OPTIONS: std::cell::Cell<(u32, u32, bool)> = const { std::cell::Cell::new((720, 30, true)) };
}

pub(crate) fn screen_options() -> (u32, u32, bool) {
    SCREEN_OPTIONS.with(|o| o.get())
}

pub(crate) fn set_screen_options(height: u32, fps: u32, smooth: bool) {
    let height = if height >= 1080 { 1080 } else { 720 };
    let fps = if fps >= 60 { 60 } else if fps >= 30 { 30 } else { 15 };
    SCREEN_OPTIONS.with(|o| o.set((height, fps, smooth)));
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) async fn set_screen_share(_channel_id: i64, on: bool) -> Result<(), String> {
    if on { Err("no call is in progress".to_string()) } else { Ok(()) }
}

/// Turn this tab's camera on or off (the same video path; the voice tile
/// shows it through `videos`).
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) async fn set_camera(_channel_id: i64, on: bool) -> Result<(), String> {
    let Some(video) = with_call(|c| c.video.clone()) else {
        return if on { Err(NOT_CONNECTED.to_string()) } else { Ok(()) };
    };
    OWN_VIDEO.with(|n| n.set(n.get().wrapping_add(1)));
    video.set_camera(on).await
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) async fn set_camera(_channel_id: i64, on: bool) -> Result<(), String> {
    if on { Err("no call is in progress".to_string()) } else { Ok(()) }
}

/// Whether the live call sends this tab's screen (the video handle answers from its own senders).
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) fn is_screen_sharing() -> bool {
    with_call(|c| c.video.screen_on()).unwrap_or(false)
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn is_screen_sharing() -> bool {
    false
}

/// Whether the screen share was ended with the browser's own control. The
/// call goes on sending its last picture until [`set_screen_share`] stops it.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) fn screen_share_ended() -> bool {
    with_call(|c| c.video.screen_ended()).unwrap_or(false)
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn screen_share_ended() -> bool {
    false
}

/// Whether this browser has a dialog to pick a screen in. Those on phones have none.
#[cfg(target_arch = "wasm32")]
pub(crate) fn has_screen_dialog() -> bool {
    let mut at = js_sys::global().into();
    for name in ["navigator", "mediaDevices", "getDisplayMedia"] {
        match js_sys::Reflect::get(&at, &name.into()) {
            Ok(next) => at = next,
            Err(_) => return false,
        }
    }
    at.is_function()
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn has_screen_dialog() -> bool {
    false
}

/// Whether the live call sends this tab's camera.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) fn is_camera_on() -> bool {
    with_call(|c| c.video.camera_on()).unwrap_or(false)
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn is_camera_on() -> bool {
    false
}

/// The app's own number for the person a grant or roster line names. idea-chat puts the person's UUID (32 hex digits) in the grant;
/// the app numbers people through its id table, so the UUID is looked up there. A plain number (an older server) is kept as it is,
/// and anything else is 0, which nothing matches.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) fn user_number(user: &str) -> i64 {
    if let Ok(n) = user.parse::<i64>() {
        return n;
    }
    match chat_model::Id::parse_str(user) {
        Ok(id) => crate::backend::idea_chat::live::see(id),
        Err(_) => 0,
    }
}

/// The videos this tab can show: every remote's camera and screen share, as
/// framework `MediaStream`s (`VideoFeed`s), with each relay number's user id
/// read off the roster (the grant's user field, which the relay announces
/// back as `#<id> is <user>`). The seam hands these to the voice tiles.
// Remote video exists only in the browser for now (the native call has no video yet).
#[cfg(target_arch = "wasm32")]
pub(crate) async fn videos(_channel_id: i64) -> Vec<VideoFeed> {
    let Some((video, roster)) = with_call(|c| (c.video.clone(), c.roster.clone())) else {
        return Vec::new();
    };
    let mut feeds: Vec<VideoFeed> = Vec::new();
    for (id, track) in video.remotes() {
        let Some(stream) = video.remote(id, track) else { continue };
        let user = roster.borrow().names.get(&id).cloned().unwrap_or_default();
        if user.is_empty() {
            continue;
        }
        feeds.push(VideoFeed {
            user_id: user_number(&user),
            screen: track == TRACK_SCREEN,
            track: format!("{id}t{track}"),
            stream,
            keep_alive: None,
        });
    }
    // What this tab sends, for its own tiles.
    let me = OWN_USER.with(|u| user_number(&u.borrow()));
    for (track, on) in [(TRACK_MAIN, video.camera_on()), (TRACK_SCREEN, video.screen_on())] {
        let Some(stream) = video.local(track).filter(|_| on && me != 0) else { continue };
        feeds.push(VideoFeed {
            user_id: me,
            screen: track == TRACK_SCREEN,
            track: format!("own{}t{track}", OWN_VIDEO.with(Cell::get)),
            stream,
            keep_alive: None,
        });
    }
    feeds
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn videos(_channel_id: i64) -> Vec<crate::backend::video_feeds::VideoFeed> {
    Vec::new()
}

/// The user ids speaking right now: the room's announcements (each client
/// says of itself, held over a word's gaps) plus our own detection — mapped
/// through the roster to RWND user ids.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) async fn speaking_ids(channel_id: i64) -> Vec<i64> {
    if CHANNEL.with(|c| *c.borrow()) != channel_id {
        return Vec::new();
    }
    touch_live();
    let Some((roster, talking)) = with_call(|c| (c.roster.clone(), c.speaking())) else {
        return Vec::new();
    };
    let announced: Vec<u32> = roster.borrow().speaking.iter().copied().collect();
    let mut out: Vec<i64> = Vec::new();
    for id in announced {
        let uid = roster.borrow().names.get(&id).map(|u| user_number(u)).unwrap_or(0);
        if uid != 0 && !out.contains(&uid) {
            out.push(uid);
        }
    }
    if talking {
        let own = OWN_USER.with(|u| user_number(&u.borrow()));
        if own != 0 && !out.contains(&own) {
            out.push(own);
        }
    }
    out.sort_unstable();
    out
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) async fn speaking_ids(_channel_id: i64) -> Vec<i64> {
    Vec::new()
}

/// Whether the browser holds the call's sound back, both ways, until something
/// is pressed.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) async fn audio_blocked(_channel_id: i64) -> bool {
    call_audio::blocked()
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) async fn audio_blocked(_channel_id: i64) -> bool {
    false
}

/// Let sound start, in a press (Safari allows it nowhere else).
pub(crate) fn wake_sound() {
    #[cfg(any(target_arch = "wasm32", target_os = "android"))]
    call_audio::wake();
}

/// Whether the browser is asking for the microphone.
pub(crate) fn asking_for_mic() -> bool {
    #[cfg(any(target_arch = "wasm32", target_os = "android"))]
    return call_audio::asking();
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    false
}

/// Refresh the per-person "this stream is live now" marks: the room's
/// announcements plus the levels the receive loop updates each time audio of
/// theirs arrives in this tab. Detached fire-and-forget, and it stops by
/// itself once the live call is gone (our poll checks the channel).
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
fn touch_live() {
    let Some((roster, people)) = with_call(|c| (c.roster.clone(), c.people.clone())) else {
        return;
    };
    let now = epoch_millis();
    let speaking = roster.borrow().speaking.clone();
    let ids: Vec<u32> = people.borrow().keys().copied().collect();
    HEARD.with(|h| {
        let mut h = h.borrow_mut();
        for id in ids {
            let announced = speaking.contains(&id);
            let arriving = people.borrow().get(&id).copied().unwrap_or(0.0) > 0.0;
            if announced || arriving {
                h.insert(id, now);
            }
        }
    });
}

/// Keep the live marks fresh between hook reads: every quarter-second while
/// this call is the live one, re-mark what is speaking and what is arriving.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) fn watch_audio(channel_id: i64) {
    after_ms_detached(WATCH_MS, move || {
        if CHANNEL.with(|c| *c.borrow()) != channel_id {
            return;
        }
        touch_live();
        watch_audio(channel_id);
    });
}


/// The call's audio as JSON, for the robot hook: one line per person OUR
/// browser hears (and one for our own mic), with what our playback does with
/// it — who, microphone, paused (their stream stopped coming), muted (our
/// LOCAL deafen), readyState (have we heard any of their audio yet), and a
/// playing position that advances while they play. "[]" when no live call.
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) fn audio_state(channel_id: i64) -> String {
    if CHANNEL.with(|c| *c.borrow()) != channel_id {
        return "[]".to_string();
    }
    let Some((roster, sending)) = with_call(|c| (c.roster.clone(), !c.muted())) else {
        return "[]".to_string();
    };
    touch_live();
    let now = epoch_millis();
    let deafened = DEAFENED.with(|d| d.get());
    let joined = JOINED_AT.with(|j| *j.borrow());
    let snapshot: BTreeMap<u32, i64> = HEARD.with(|h| h.borrow().iter().map(|(id, t)| (*id, *t)).collect());
    let mut lines: Vec<String> = Vec::new();
    for (id, heard_at) in snapshot {
        let user = roster.borrow().names.get(&id).cloned().unwrap_or_default();
        if user.is_empty() {
            continue;
        }
        let paused = !(heard_at > 0 && now - heard_at < LIVE_WINDOW_MS);
        let ready = if heard_at > 0 { 2 } else { 0 };
        let position = if paused { 0.0 } else { (now - joined) as f64 / 1000.0 };
        lines.push(format!(
            "{{\"identity\":\"{user}\",\"source\":\"microphone\",\"paused\":{paused},\"muted\":{deafened},\"readyState\":{ready},\"currentTime\":{position}}}"
        ));
    }
    let own = OWN_USER.with(|u| u.borrow().clone());
    if !own.is_empty() {
        let paused = !sending;
        let ready = if sending { 2 } else { 0 };
        let position = if paused { 0.0 } else { (now - joined) as f64 / 1000.0 };
        lines.push(format!(
            "{{\"identity\":\"{own}\",\"source\":\"microphone\",\"paused\":{paused},\"muted\":false,\"readyState\":{ready},\"currentTime\":{position}}}"
        ));
    }
    format!("[{}]", lines.join(","))
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn audio_state(_channel_id: i64) -> String {
    "[]".to_string()
}

