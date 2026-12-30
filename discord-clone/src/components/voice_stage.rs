//! The voice stage: the view of the voice channel this tab is in. It covers the chat, beside the servers and the channels, as
//! Discord's does: the channel's name at the top, a tile for everyone there and one for every screen they share, and the call's
//! buttons at the bottom.
//!
//! A press on a tile makes it large, with the others in a strip under it to go to next; another press goes back to all of them.
//! While it is somebody else's screen that is large, the bottom right corner has how loud it is and, beside the button that fills
//! the whole monitor, one that opens it in a window of its own; and the red button leaves that screen before it leaves the call.
//!
//! Somebody else's screen is only sent to those who watch it. Until then its tile offers to; it is watched from the first press on it
//! until the red button leaves it, and going from one large screen to another leaves the one before.
//!
//! Nothing here is built again while people talk, which moves `rev` several times a second: a video that is built again shows an
//! empty frame first, and a button replaced between a press and its release never sees the release. A tile stays for as long as its
//! person does, in the same layer wherever it stands (see `stage_layout`), and shows by itself what changes about them.

use crate::app::mobile;
use crate::call_button::{CallButton, Control};
use crate::call_people::{people_in, CallPerson, Roster};
use crate::call_video::CallVideo;
use crate::controls::{on_press_key, on_press_or_menu};
use crate::icon_button::{IconButton, IconButtonSize, Press};
use crate::stage_layout::{focused, grid, strip_holds, watched_with, Place};
use crate::style_helpers::{col, pct, px, rounded};
use crate::styles::{LiveBadge, LiveBadgeText, StageGroup, StageRing, StageWatch, StageWatchText, VolumeSlider};
use crate::theme;
use discord_server::voice::VoiceUser;
use icons_lucide::{
    CHEVRON_LEFT, CHEVRON_RIGHT, LAYOUT_GRID, MAXIMIZE, MIC, MIC_OFF, MINIMIZE, PHONE_OFF, SCREEN_SHARE, SQUARE_ARROW_OUT_UP_RIGHT,
    USERS, VIDEO, VIDEO_OFF, VOLUME_2, VOLUME_X, X,
};
use runtime_core::accessibility::Role;
use runtime_core::{
    component, icon, memo, rx, signal, ui, AlignItems, Easing, Element, FlexDirection, FontWeight, JustifyContent,
    Memo, Overflow, PointerEvents, Position, Signal, StyleRules, Transition,
};

/// Whose tile is large, and whether it is their screen rather than themselves.
pub(crate) type Picked = Option<(i64, bool)>;

/// The size of a person's picture on their tile, large and in the strip.
const FACE_PX: f32 = 84.0;
const SMALL_FACE_PX: f32 = 40.0;
/// Tiles on a wide window and on a phone: the narrowest, and how high the strip under a large one is.
const LEAST_PX: f32 = 220.0;
const PHONE_LEAST_PX: f32 = 150.0;
const STRIP_PX: f32 = 112.0;
const PHONE_STRIP_PX: f32 = 72.0;
const HEADER_PX: f32 = 48.0;
const BAR_PX: f32 = 80.0;
/// Below this width the corner's buttons stand over the call's, not beside them.
const NARROW_PX: f32 = 600.0;
/// Two presses on the red button this close together are one.
const DOUBLE_MS: i32 = 700;
/// What is behind the tiles, in every theme: a video looks best on black.
const BEHIND: &str = "#000000";
/// What the page finds the stage by, to fill the monitor with it.
const NAME: &str = "Voice call";

#[cfg(target_arch = "wasm32")]
web_glue::import! {
    // Tell `c` what happens on the page: 1 the pointer moves after a rest, 2 it has rested for a while, 3 something fills the
    // monitor, 4 nothing does any more.
    fn js_stage_watch(c: u32) -> u32 =
        "(c) => { const cb = G.get(c); let t = 0, still = false; \
           const wake = () => { if (still) { still = false; cb(1); } clearTimeout(t); t = setTimeout(() => { still = true; cb(2); }, 2500); }; \
           const full = () => cb(document.fullscreenElement ? 3 : 4); \
           document.addEventListener('pointermove', wake); document.addEventListener('pointerdown', wake); \
           document.addEventListener('fullscreenchange', full); wake(); \
           return G.add({ stop: () => { clearTimeout(t); document.removeEventListener('pointermove', wake); \
             document.removeEventListener('pointerdown', wake); document.removeEventListener('fullscreenchange', full); \
             if (document.fullscreenElement) document.exitFullscreen().catch(() => {}); } }); }";
    fn js_stage_leave(s: u32) = "(s) => G.get(s).stop()";
    // Fill the monitor with the stage alone, or stop to.
    fn js_stage_full() =
        "() => { if (document.fullscreenElement) { document.exitFullscreen().catch(() => {}); return; } \
           const e = document.querySelector('[aria-label=\"Voice call\"]') || document.documentElement; \
           const p = e.requestFullscreen && e.requestFullscreen(); if (p) p.catch(() => {}); }";
    // Open (or reuse) a small window for one share and play the stream `s` in it. The window is same-origin, so it can play
    // the page's own MediaStream directly: nothing more is sent over the network. 1 when it opened, 0 when the browser
    // blocked the popup.
    fn js_pop_out(s: u32, key: u32) -> u32 =
        "(s, key) => { const stream = G.get(s); \
           const w = window.open('', 'share-' + key, 'popup=yes,width=960,height=540'); \
           if (!w) return 0; \
           (window.__shares = window.__shares || {})[key] = w; \
           const d = w.document; \
           if (!d.getElementById('v')) { \
             d.title = 'Screen share'; \
             d.body.style.cssText = 'margin:0;background:#000;height:100vh'; \
             const v = d.createElement('video'); v.id = 'v'; v.autoplay = true; v.muted = true; v.playsInline = true; \
             v.style.cssText = 'width:100%;height:100%;object-fit:contain;background:#000'; \
             v.ondblclick = () => { if (d.fullscreenElement) d.exitFullscreen(); else v.requestFullscreen(); }; \
             d.body.appendChild(v); } \
           const v = d.getElementById('v'); v.srcObject = stream; \
           const p = v.play(); if (p) p.catch(() => {}); \
           for (const t of stream.getVideoTracks()) t.addEventListener('ended', () => { try { w.close(); } catch (_) {} }); \
           w.focus(); return 1; }";
    // Whether that window is still there.
    fn js_popped_out(key: u32) -> u32 = "(k) => { const w = (window.__shares || {})[k]; return w && !w.closed ? 1 : 0; }";
}

/// Show one screen in its own browser window, so it can sit on another monitor or beside other windows. Must be called from a
/// click (browsers block popups otherwise). False when the share has no browser stream here or the popup was blocked.
fn pop_out(channel: i64, user: i64) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        let Some(stream) = crate::backend::video_feed(channel, user, true) else { return false };
        let Some(native) = stream.native_source() else { return false };
        let Some(js) = native.downcast_ref::<web_glue::dom::MediaStream>() else { return false };
        // SAFETY: a live stream handle; the key is a plain number naming the window.
        unsafe { js_pop_out(js.as_js().raw(), user as u32) == 1 }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (channel, user);
        false
    }
}

/// Whether the screen of `user` has a window of its own.
pub(crate) fn popped_out(user: i64) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        // SAFETY: takes and returns plain numbers.
        unsafe { js_popped_out(user as u32) == 1 }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = user;
        false
    }
}

fn toggle_full() {
    // SAFETY: takes no handles.
    #[cfg(target_arch = "wasm32")]
    unsafe {
        js_stage_full()
    };
}

/// Follow the page for as long as the stage is there: whether something fills the monitor, and whether the pointer rests.
fn follow_page(full: Signal<bool>, still: Signal<bool>) {
    #[cfg(target_arch = "wasm32")]
    {
        use web_glue::{Closure, JsValue};
        let hears = Closure::new(move |said: JsValue| match said.as_f64().unwrap_or(0.0) as u32 {
            1 => still.set(false),
            2 => still.set(true),
            3 => full.set(true),
            4 => full.set(false),
            _ => {}
        });
        // SAFETY: a live closure handle, kept until the listeners are gone; the result is a fresh one, owned here.
        let watch = unsafe { JsValue::from_raw(js_stage_watch(hears.as_js().raw())) };
        runtime_core::on_scope_drop(move || {
            // SAFETY: a live handle.
            unsafe { js_stage_leave(watch.raw()) };
            drop(hears);
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (full, still);
}

/// A person's tile colour: the colour of their highest coloured role (the same one their name wears in chat), or a neutral grey when
/// they hold none. Roles are read for the server being viewed; a person it does not know gets the grey.
fn tile_background(username: &str) -> runtime_core::Tokenized<runtime_core::Color> {
    match crate::mentions::name_color(username) {
        Some(hex) if !hex.is_empty() => theme::fixed(&hex),
        _ => col(theme::BUTTON_SECONDARY),
    }
}

/// The channel whose stage is showing: the stage's channel when it is also the one the caller is in.
pub(crate) fn open_channel(stage: Option<i64>, joined: Option<(u32, u32)>) -> Option<i64> {
    match (stage, joined) {
        (Some(c), Some((_, j))) if c == j as i64 => Some(c),
        _ => None,
    }
}

/// Somebody on the stage, or the screen they share.
#[derive(Clone, PartialEq)]
struct Tile {
    user: i64,
    handle: String,
    screen: bool,
}

impl Tile {
    fn key(&self) -> (i64, bool) {
        (self.user, self.screen)
    }
}

/// The tiles for `people`: the screens first, then everybody.
fn tiles_of(people: &[VoiceUser]) -> Vec<Tile> {
    let tile = |p: &VoiceUser, screen| Tile { user: p.user_id, handle: p.username.clone(), screen };
    let screens = people.iter().filter(|p| p.screen_share).map(|p| tile(p, true));
    screens.chain(people.iter().map(|p| tile(p, false))).collect()
}

fn fixed(px: f32) -> Option<runtime_core::Tokenized<f32>> {
    Some(crate::avatar_chip::grow(px))
}

#[component]
pub fn VoiceStage(
    /// The channel whose stage is open (see [`open_channel`]).
    #[prop(required)]
    shown: Memo<Option<i64>>,
    #[prop(static)] on_mute: Press,
    #[prop(static)] on_camera: Press,
    #[prop(static)] on_share: Press,
    #[prop(static)] on_leave: Press,
    rev: Signal<u32>,
    muted: Signal<bool>,
    deafened: Signal<bool>,
    camera: Signal<bool>,
    screen_share: Signal<bool>,
    picked: Signal<Picked>,
    /// Whose screens are watched.
    watching: Signal<Vec<i64>>,
    channels: Signal<Vec<crate::servers::ChannelSummary>>,
    #[prop(static)] roster: Roster,
) -> Element {
    // A layer that is always there, as a percentage has to resolve against it on Android; nothing while no stage is open.
    let wrap = move || {
        let on = shown.get().is_some();
        StyleRules {
            position: Some(Position::Absolute),
            left: Some(px(0.0)),
            top: Some(px(0.0)),
            width: Some(if on { pct(100.0) } else { px(0.0) }),
            height: Some(if on { pct(100.0) } else { px(0.0) }),
            background: Some(theme::fixed(BEHIND)),
            flex_direction: Some(FlexDirection::Column),
            overflow: Some(Overflow::Hidden),
            ..Default::default()
        }
    };
    ui! {
        view(style = wrap, test_id = "voice-stage") {
            match shown.get() {
                None => {},
                Some(channel) => {
                    Stage(
                        channel = *channel,
                        people = people_in(*channel, &roster, rev),
                        rev = rev,
                        picked = picked,
                        watching = watching,
                        channels = channels,
                        muted = rx!(muted.get() || deafened.get()),
                        camera = camera,
                        screen_share = screen_share,
                        on_mute = on_mute.clone(),
                        on_camera = on_camera.clone(),
                        on_share = on_share.clone(),
                        on_leave = on_leave.clone(),
                    )
                }
            }
        }
        .a11y_label(NAME)
    }
}

/// The stage of the call in `channel`.
#[component]
fn Stage(
    #[prop(static)] channel: i64,
    #[prop(required)] people: Memo<Vec<VoiceUser>>,
    #[prop(required)] rev: Signal<u32>,
    #[prop(required)] picked: Signal<Picked>,
    #[prop(required)] watching: Signal<Vec<i64>>,
    #[prop(required)] channels: Signal<Vec<crate::servers::ChannelSummary>>,
    muted: bool,
    #[prop(required)] camera: Signal<bool>,
    #[prop(required)] screen_share: Signal<bool>,
    #[prop(static)] on_mute: Press,
    #[prop(static)] on_camera: Press,
    #[prop(static)] on_share: Press,
    #[prop(static)] on_leave: Press,
) -> Element {
    let (full, still) = (signal(false), signal(false));
    follow_page(full, still);
    // The room for the tiles, how many of the strip's are skipped, and whether it is put away.
    let room = signal((0.0f32, 0.0f32));
    let skip = signal(0usize);
    let alone = signal(false);

    let tiles = memo(move || people.with(|all| tiles_of(all)));
    // The large one, while it is there: a share that ends goes back to everybody.
    let big = memo(move || picked.get().filter(|key| tiles.with(|all| all.iter().any(|t| t.key() == *key))));
    // Filling the monitor with one tile shows nothing else.
    let cinema = memo(move || full.get() && big.get().is_some());
    let strip = memo(move || {
        if alone.get() || cinema.get() {
            0.0
        } else if mobile::is_phone() {
            PHONE_STRIP_PX
        } else {
            STRIP_PX
        }
    });
    let layout = memo(move || {
        let (w, h) = room.get();
        let least = if mobile::is_phone() { PHONE_LEAST_PX } else { LEAST_PX };
        tiles.with(|all| {
            let keys = all.iter().map(Tile::key);
            match big.get().and_then(|key| all.iter().position(|t| t.key() == key)) {
                Some(at) => (keys.zip(focused(all.len(), at, all[at].screen, w, h, strip.get(), skip.get())).collect::<Vec<_>>(), h),
                None => {
                    let (places, tall) = grid(all.len(), w, h, least);
                    (keys.zip(places.into_iter().map(Some)).collect(), tall)
                }
            }
        })
    });
    // How many tiles the strip skips at most, to know when there is something to page to.
    let last = memo(move || {
        let holds = strip_holds(room.get().0, strip.get().max(1.0));
        if big.get().is_none() || strip.get() == 0.0 { 0 } else { tiles.with(|all| all.len().saturating_sub(1)).saturating_sub(holds) }
    });
    let page = move |forward: bool| {
        let by = strip_holds(room.peek().0, strip.peek().max(1.0));
        let now = skip.peek().min(last.peek());
        skip.set(if forward { (now + by).min(last.peek()) } else { now.saturating_sub(by) });
    };

    let name = move || channels.with(|all| all.iter().find(|c| c.id == channel).map(|c| c.name.clone())).unwrap_or_default();
    let header = move || StyleRules {
        flex_direction: Some(FlexDirection::Row),
        align_items: Some(AlignItems::Center),
        gap: Some(px(8.0)),
        height: Some(px(if cinema.get() { 0.0 } else { HEADER_PX })),
        padding_left: Some(px(if mobile::is_phone() { 4.0 } else { 16.0 })),
        padding_right: Some(px(12.0)),
        flex_shrink: fixed(0.0),
        overflow: Some(Overflow::Hidden),
        ..Default::default()
    };
    let body = move || {
        let edge = if cinema.get() { 0.0 } else if mobile::is_phone() { 8.0 } else { 16.0 };
        StyleRules { flex_grow: fixed(1.0), min_height: Some(px(0.0)), padding_left: Some(px(edge)), padding_right: Some(px(edge)), ..Default::default() }
    };
    let layer = move || StyleRules {
        position: Some(Position::Relative),
        width: Some(pct(100.0)),
        height: Some(px(layout.with(|(_, tall)| *tall))),
        flex_shrink: fixed(0.0),
        ..Default::default()
    };
    ui! {
        view(style = StyleRules {
            position: Some(Position::Relative),
            width: Some(pct(100.0)),
            height: Some(pct(100.0)),
            flex_direction: Some(FlexDirection::Column),
            ..Default::default()
        }) {
            view(style = header, test_id = "stage-header") {
                { mobile::back_button("stage-back", || mobile::show(mobile::Pane::List)) }
                icon(VOLUME_2).color(|| theme::live(theme::TEXT_MUTED)).size(20.0)
                text(style = StyleRules {
                    font_size: Some(px(15.0)),
                    font_weight: Some(FontWeight::SemiBold),
                    color: Some(theme::fixed("#f2f3f5")),
                    max_lines: Some(1u32),
                    ..Default::default()
                }) { name }
            }
            view(style = body) {
                view(style = StyleRules {
                    position: Some(Position::Relative),
                    flex_grow: fixed(1.0),
                    min_height: Some(px(0.0)),
                    overflow: Some(Overflow::Hidden),
                    ..Default::default()
                }) {
                    scroll_view(style = StyleRules {
                        position: Some(Position::Absolute),
                        left: Some(px(0.0)),
                        top: Some(px(0.0)),
                        width: Some(pct(100.0)),
                        height: Some(pct(100.0)),
                        ..Default::default()
                    }) {
                        view(style = layer, test_id = "stage-grid") {
                            for tile in tiles, key = format!("{}{}", tile.user, if tile.screen { " screen" } else { "" }) {
                                StageTile(
                                    who = CallPerson::new(channel, tile.user, people, rev),
                                    handle = tile.handle.clone(),
                                    screen = tile.screen,
                                    layout = layout,
                                    picked = picked,
                                    watching = watching,
                                    big = big,
                                )
                            }
                        }
                    }
                    if last.get() > 0 {
                        StripArrow(back = true, on_press = move || page(false), off = rx!(skip.get() == 0), strip = strip)
                        StripArrow(back = false, on_press = move || page(true), off = rx!(skip.get() >= last.get()), strip = strip)
                    }
                }
                .on_mount(move |view| {
                    let sizes = view.on_layout(move |w, h| {
                        if room.peek() != (w, h) {
                            room.set((w, h));
                        }
                    });
                    runtime_core::on_scope_drop(move || drop(sizes));
                })
            }
            StageBar(
                channel = channel,
                big = big,
                picked = picked,
                watching = watching,
                others = rx!(tiles.with(|all| all.len()) > 1),
                alone = alone,
                full = full,
                cinema = cinema,
                still = still,
                room = room,
                muted = muted,
                camera = camera,
                screen_share = screen_share,
                on_mute = on_mute,
                on_camera = on_camera,
                on_share = on_share,
                on_leave = on_leave,
            )
        }
    }
}

/// An arrow over an end of the strip, that pages to the tiles past it; nothing while there are none (`off`).
#[component]
fn StripArrow(#[prop(static)] back: bool, #[prop(static)] on_press: Press, off: bool, #[prop(required)] strip: Memo<f32>) -> Element {
    let place = move || StyleRules {
        position: Some(Position::Absolute),
        left: back.then(|| px(4.0)),
        right: (!back).then(|| px(4.0)),
        bottom: Some(px((strip.get() - 40.0).max(0.0) / 2.0)),
        background: Some(col(theme::OVERLAY)),
        ..rounded(20.0)
    };
    ui! {
        if !off.get() {
            view(style = place) {
                IconButton(
                    test_id = if back { "stage-strip-back" } else { "stage-strip-more" },
                    label = if back { "Back" } else { "More" },
                    glyph = if back { CHEVRON_LEFT } else { CHEVRON_RIGHT },
                    size = IconButtonSize::Touch,
                    round = true,
                    on_press = on_press.clone(),
                )
            }
        }
    }
}

/// How a tile goes from one place to another.
fn glide() -> Option<Transition> {
    Some(Transition::new(180, Easing::EaseOut))
}

/// One tile, at its place in the `layout`: the `screen` somebody shares, or themselves, their camera over their picture on their
/// colour. The name is in a corner; a ring is around somebody who is heard.
#[component]
fn StageTile(
    #[prop(required)] who: CallPerson,
    #[prop(static)] handle: String,
    #[prop(static)] screen: bool,
    #[prop(required)] layout: Memo<(Vec<((i64, bool), Option<Place>)>, f32)>,
    #[prop(required)] picked: Signal<Picked>,
    #[prop(required)] watching: Signal<Vec<i64>>,
    #[prop(required)] big: Memo<Picked>,
) -> Element {
    let key = (who.user, screen);
    let place = memo(move || layout.with(|(all, _)| all.iter().find(|(k, _)| *k == key).and_then(|(_, place)| *place)));
    let is_big = memo(move || big.get() == Some(key));
    let small = memo(move || place.get().is_some_and(|p| p.width < 260.0));
    // Somebody else's screen, which is there only while it is watched.
    let theirs = screen && who.user != crate::auth::CURRENT_USER_ID.load(std::sync::atomic::Ordering::SeqCst);
    let on = memo(move || !theirs || watching.with(|all| all.contains(&who.user)));
    let tile = {
        let handle = handle.clone();
        move || {
            crate::mentions::revision();
            let at = place.get();
            let Place { left, top, width, height } = at.unwrap_or_default();
            StyleRules {
                position: Some(Position::Absolute),
                left: Some(px(left)),
                top: Some(px(top)),
                width: Some(px(width)),
                height: Some(px(height)),
                left_transition: glide(),
                top_transition: glide(),
                width_transition: glide(),
                height_transition: glide(),
                opacity: at.is_none().then(|| crate::avatar_chip::grow(0.0)),
                pointer_events: at.is_none().then_some(PointerEvents::None),
                background: Some(match (screen, is_big.get()) {
                    (true, true) => theme::fixed(BEHIND),
                    (true, false) => theme::fixed("#1e1f22"),
                    _ => tile_background(&handle),
                }),
                align_items: Some(AlignItems::Center),
                justify_content: Some(JustifyContent::Center),
                overflow: Some(Overflow::Hidden),
                cursor: Some(runtime_core::Cursor::Pointer),
                ..rounded(if screen && is_big.get() { 0.0 } else { 8.0 })
            }
        }
    };
    let named = handle.clone();
    let name = move || {
        crate::mentions::people_revision();
        crate::auth::shown_name(&named)
    };
    let label = move || StyleRules {
        position: Some(Position::Absolute),
        left: Some(px(if small.get() { 6.0 } else { 12.0 })),
        bottom: Some(px(if small.get() { 6.0 } else { 12.0 })),
        padding_left: Some(px(8.0)),
        padding_right: Some(px(8.0)),
        padding_top: Some(px(if small.get() { 2.0 } else { 5.0 })),
        padding_bottom: Some(px(if small.get() { 2.0 } else { 5.0 })),
        flex_direction: Some(FlexDirection::Row),
        align_items: Some(AlignItems::Center),
        gap: Some(px(5.0)),
        max_width: Some(pct(90.0)),
        background: Some(col(theme::OVERLAY)),
        pointer_events: Some(PointerEvents::None),
        ..rounded(6.0)
    };
    let (face, small_face, sharer) = (handle.clone(), handle.clone(), handle);
    let press = move || {
        if big.peek() == Some(key) {
            picked.set(None);
            return;
        }
        if theirs {
            let from = big.peek().filter(|(_, screen)| *screen).map(|(user, _)| user);
            watching.set(watched_with(&watching.peek(), from, who.user));
        }
        picked.set(Some(key));
    };
    ui! {
        view(style = tile, test_id = if screen { "stage-screen" } else { "stage-tile" }) {
            if !screen {
                if small.get() {
                    { crate::avatar_chip::avatar_chip(&small_face, theme::ACCENT, SMALL_FACE_PX) }
                } else {
                    { crate::avatar_chip::avatar_chip(&face, theme::ACCENT, FACE_PX) }
                }
            }
            if screen && on.get() {
                text(style = StyleRules { font_size: Some(px(13.0)), color: Some(theme::fixed("#949ba4")), ..Default::default() }) {
                    "Waiting for the video…"
                }
            }
            if on.get() {
                CallVideo(who = who, screen = screen, fill = !screen)
            } else {
                // Whose it is, faintly, under the offer.
                view(style = StyleRules { opacity: fixed(0.3), ..Default::default() }) {
                    { crate::avatar_chip::avatar_chip(&sharer, theme::ACCENT, FACE_PX) }
                }
                view(style = StageWatch(), test_id = "stage-watch") {
                    text(style = StageWatchText()) { "Watch Stream" }
                }
            }
            view(style = label, test_id = "stage-name") {
                if screen {
                    icon(SCREEN_SHARE).color(|| theme::live("#f2f3f5")).size(13.0)
                } else {
                    if who.muted() {
                        icon(MIC_OFF).color(|| theme::live(theme::DANGER)).size(13.0)
                    }
                    if who.deafened() {
                        icon(icons_lucide::HEADPHONE_OFF).color(|| theme::live(theme::DANGER)).size(13.0)
                    }
                }
                text(style = move || StyleRules {
                    font_size: Some(px(if small.get() { 12.0 } else { 14.0 })),
                    color: Some(theme::fixed("#f2f3f5")),
                    max_lines: Some(1u32),
                    ..Default::default()
                }) { name }
            }
            if screen {
                view(style = StyleRules { position: Some(Position::Absolute), top: Some(px(8.0)), right: Some(px(8.0)), ..Default::default() }) {
                    view(style = LiveBadge()) {
                        text(style = LiveBadgeText()) { "LIVE" }
                    }
                }
            }
            if !screen && who.heard() {
                view(style = StageRing(), test_id = "stage-ring") {}
            }
        }
        .a11y_role(Role::Button)
        .focusable(true)
        .on_key_down(on_press_key(press))
        .on_touch(on_press_or_menu(move |_, _| press(), |_, _| {}))
    }
}

/// The bar under the tiles: the call's buttons in the middle, and in the right corner what is about the large tile. Over a tile that
/// fills the monitor it goes away while the pointer rests.
#[component]
fn StageBar(
    #[prop(static)] channel: i64,
    #[prop(required)] big: Memo<Picked>,
    #[prop(required)] picked: Signal<Picked>,
    #[prop(required)] watching: Signal<Vec<i64>>,
    others: bool,
    #[prop(required)] alone: Signal<bool>,
    #[prop(required)] full: Signal<bool>,
    #[prop(required)] cinema: Memo<bool>,
    #[prop(required)] still: Signal<bool>,
    #[prop(required)] room: Signal<(f32, f32)>,
    muted: bool,
    #[prop(required)] camera: Signal<bool>,
    #[prop(required)] screen_share: Signal<bool>,
    #[prop(static)] on_mute: Press,
    #[prop(static)] on_camera: Press,
    #[prop(static)] on_share: Press,
    #[prop(static)] on_leave: Press,
) -> Element {
    let narrow = memo(move || room.get().0 < NARROW_PX);
    // What goes away with the others: they are there, and could be seen.
    let beside = memo(move || big.get().is_some() && others.get() && !cinema.get());
    let me = crate::auth::CURRENT_USER_ID.load(std::sync::atomic::Ordering::SeqCst);
    // Somebody else's screen, large.
    let watched = memo(move || big.get().filter(|(user, screen)| *screen && *user != me).map(|(user, _)| user));
    // Set for a moment after the red button left a stream: the second press of a double one does not leave the call too.
    let just = signal(false);
    let stop_watching = move || {
        just.set(true);
        runtime_core::after_ms_detached(DOUBLE_MS, move || {
            if just.is_alive() {
                just.set(false);
            }
        });
        if full.peek() {
            toggle_full();
        }
        if let Some(user) = watched.peek() {
            watching.set(watching.peek().into_iter().filter(|u| *u != user).collect());
        }
        picked.set(None);
    };
    let leave = Press::from(move || {
        if !just.peek() {
            on_leave.run();
        }
    });
    let bar = move || {
        let over = cinema.get();
        StyleRules {
            position: over.then_some(Position::Absolute),
            left: over.then(|| px(0.0)),
            right: over.then(|| px(0.0)),
            bottom: over.then(|| px(0.0)),
            flex_direction: Some(if narrow.get() { FlexDirection::ColumnReverse } else { FlexDirection::Row }),
            align_items: Some(AlignItems::Center),
            justify_content: Some(JustifyContent::Center),
            gap: Some(px(8.0)),
            min_height: Some(px(BAR_PX)),
            padding_left: Some(px(16.0)),
            padding_right: Some(px(16.0)),
            padding_top: Some(px(8.0)),
            padding_bottom: Some(px(8.0)),
            flex_shrink: fixed(0.0),
            background: over.then(|| col(theme::OVERLAY)),
            opacity: (over && still.get()).then(|| crate::avatar_chip::grow(0.0)),
            opacity_transition: Some(Transition::new(250, Easing::EaseOut)),
            ..Default::default()
        }
    };
    // The two ends share what the middle leaves, so that it stays in the middle.
    let end = move |right: bool| {
        move || StyleRules {
            flex_direction: Some(FlexDirection::Row),
            align_items: Some(AlignItems::Center),
            justify_content: Some(if narrow.get() { JustifyContent::Center } else if right { JustifyContent::FlexEnd } else { JustifyContent::FlexStart }),
            gap: Some(px(4.0)),
            flex_grow: (!narrow.get()).then(|| crate::avatar_chip::grow(1.0)),
            flex_basis: (!narrow.get()).then(|| px(0.0)),
            ..Default::default()
        }
    };
    ui! {
        view(style = bar, test_id = "stage-controls") {
            view(style = end(false)) {}
            view(style = StyleRules {
                flex_direction: Some(FlexDirection::Row),
                align_items: Some(AlignItems::Center),
                gap: Some(px(12.0)),
                flex_shrink: fixed(0.0),
                ..Default::default()
            }) {
                view(style = StageGroup()) {
                    CallButton(
                        test_id = "stage-mic",
                        control = Control::Mute,
                        label = "Mute",
                        on_label = "Unmute",
                        glyph = MIC,
                        on_glyph = MIC_OFF,
                        grouped = true,
                        on = muted,
                        on_press = on_mute,
                    )
                    CallButton(
                        test_id = "stage-camera",
                        control = Control::Send,
                        label = "Turn On Camera",
                        on_label = "Turn Off Camera",
                        glyph = VIDEO_OFF,
                        on_glyph = VIDEO,
                        grouped = true,
                        on = camera,
                        on_press = on_camera,
                    )
                }
                view(style = StageGroup()) {
                    CallButton(
                        test_id = "stage-share",
                        control = Control::Send,
                        label = "Share Screen",
                        on_label = "Stop Sharing",
                        glyph = SCREEN_SHARE,
                        on_glyph = icons_lucide::SCREEN_SHARE_OFF,
                        grouped = true,
                        on = screen_share,
                        on_press = on_share,
                    )
                }
                // The red button leaves what is in front first: the stream, and from everybody the call.
                if watched.get().is_some() {
                    CallButton(test_id = "stage-stop-watching", control = Control::Leave, label = "Stop Watching", glyph = X, on_press = stop_watching)
                } else {
                    CallButton(test_id = "stage-leave", control = Control::Leave, label = "Disconnect", glyph = PHONE_OFF, on_press = leave.clone())
                }
            }
            view(style = end(true), test_id = "stage-corner") {
                match watched.get() {
                    None => {},
                    Some(user) => { StreamVolume(channel = channel, user = *user) }
                }
                if beside.get() {
                    IconButton(
                        test_id = "stage-strip",
                        label = "Hide Others",
                        glyph = USERS,
                        size = IconButtonSize::Touch,
                        active = alone,
                        active_label = Some("Show Others"),
                        active_tint = theme::TEXT_FAINT,
                        on_press = move || alone.update(|on| !on),
                    )
                }
                if beside.get() {
                    IconButton(
                        test_id = "stage-everyone",
                        label = "Show Everyone",
                        glyph = LAYOUT_GRID,
                        size = IconButtonSize::Touch,
                        on_press = move || picked.set(None),
                    )
                }
                match watched.get() {
                    None => {},
                    Some(user) => {{
                        let user = *user;
                        ui! {
                            IconButton(
                                test_id = "stage-popout",
                                label = "Pop Out",
                                glyph = SQUARE_ARROW_OUT_UP_RIGHT,
                                size = IconButtonSize::Touch,
                                on_press = move || {
                                    pop_out(channel, user);
                                },
                            )
                        }
                    }}
                }
                IconButton(
                    test_id = "stage-fullscreen",
                    label = "Full Screen",
                    glyph = MAXIMIZE,
                    size = IconButtonSize::Touch,
                    active = full,
                    active_label = Some("Exit Full Screen"),
                    active_glyph = Some(MINIMIZE),
                    on_press = toggle_full,
                )
            }
        }
    }
}

/// How loud the screen `user` shares is on this device, apart from their voice: a button that silences it and brings it back, and a
/// slider up to twice as loud as it is sent.
#[component]
fn StreamVolume(#[prop(static)] channel: i64, #[prop(static)] user: i64) -> Element {
    let volume = signal(crate::backend::get_stream_volume(user));
    // What to go back to.
    let before = signal(if volume.peek() > 0.0 { volume.peek() } else { 1.0 });
    let turn = move |to: f32| {
        volume.set(to);
        crate::backend::set_stream_volume(channel, user, to);
    };
    ui! {
        IconButton(
            test_id = "stage-stream-mute",
            label = "Mute Stream",
            glyph = VOLUME_2,
            size = IconButtonSize::Touch,
            active = rx!(volume.get() <= 0.0),
            active_label = Some("Unmute Stream"),
            active_glyph = Some(VOLUME_X),
            active_tint = theme::DANGER,
            on_press = move || {
                if volume.peek() > 0.0 {
                    before.set(volume.peek());
                    turn(0.0);
                } else {
                    turn(before.peek());
                }
            },
        )
        slider(value = volume, min = 0.0, max = 2.0, step = 0.05, on_change = turn, style = VolumeSlider(), test_id = "stage-stream-volume") {}
        text(style = StyleRules { font_size: Some(px(12.0)), width: Some(px(38.0)), color: Some(theme::fixed("#b5bac1")), ..Default::default() }) {
            move || format!("{:.0}%", volume.get() * 100.0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(user_id: i64, screen_share: bool) -> VoiceUser {
        VoiceUser { user_id, username: format!("u{user_id}"), avatar_url: None, muted: false, deafened: false, camera: false, screen_share }
    }

    #[test]
    fn everybody_has_a_tile_and_every_shared_screen_one_before_them() {
        let keys: Vec<_> = tiles_of(&[person(1, false), person(2, true), person(3, true)]).iter().map(Tile::key).collect();
        assert_eq!(keys, [(2, true), (3, true), (1, false), (2, false), (3, false)]);
    }

    #[test]
    fn only_the_call_this_tab_is_in_has_a_stage() {
        assert_eq!(open_channel(Some(7), Some((1, 7))), Some(7));
        assert_eq!(open_channel(Some(7), Some((1, 8))), None);
        assert_eq!(open_channel(Some(7), None), None);
    }
}
