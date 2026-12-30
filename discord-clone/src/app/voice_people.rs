//! The people of a voice channel in the channel list: a row for each under the
//! channel's own, and while this tab is in the call the videos they send.
//!
//! The rows are built when somebody comes and stay until they leave. What the
//! call changes meanwhile (who is heard, muted, shares their screen) each row
//! shows by itself, so a menu opened on one stays open and a press on one is
//! not lost while people talk.

use crate::call_people::CallPerson;
use crate::call_video::CallVideo;
use crate::controls::{on_press_key, on_press_or_menu};
use crate::styles::{
    LiveBadge, LiveBadgeText, SpeakingRing, UserVolumeSlider, VoiceFace, VoiceMarks, VoicePeopleList, VoicePersonRow, VoiceTileBox,
    VoiceTileBoxHeard, VoiceTileGrid, VoiceTileLabel, VoiceTilePicture,
};
use crate::theme;
use crate::tooltip::Tooltip;
use super::user_popups::UserPopupCtx;
use super::*;
use discord_server::voice::VoiceUser;
use runtime_core::accessibility::Role;
use runtime_core::{component, rx, IconData, Memo};

/// The size of a person's picture in the list, and on a tile while there is no
/// video yet.
const FACE_PX: f32 = 24.0;
const CAMERA_FACE_PX: f32 = 28.0;

/// Two presses this close together are one double press.
const DOUBLE_MS: i32 = 280;

/// The size of a name in the list, and of the marks after it.
const NAME_PX: f32 = 14.0;
const MARK_PX: f32 = 14.0;

/// The space around the volume menu's parts, between them, and its text's size.
const VOLUME_PAD: f32 = 10.0;
const VOLUME_PX: f32 = 12.0;
const VOLUME_MOST: f32 = 2.0;
const VOLUME_WIDE: f32 = 160.0;
const VOLUME_THUMB: f32 = 16.0;
const VOLUME_SAYS_WIDE: f32 = 48.0;
/// How long after the last move the percentage stays.
const VOLUME_SAID_MS: i32 = 900;

/// The `people` in `channel`, and below them the videos sent into it while
/// this tab is in the call.
#[component]
pub(super) fn VoicePeople(
    #[prop(required)] shell: ShellState,
    #[prop(static)] server: i64,
    #[prop(static)] channel: i64,
    #[prop(required)] people: Memo<Vec<VoiceUser>>,
) -> Element {
    let ShellState { joined_voice, live_voice_rev: rev, .. } = shell;
    let for_tiles = shell.clone();
    let here = memo(move || joined_voice.get().is_some_and(|(_, at)| i64::from(at) == channel));
    let senders = memo(move || {
        let here = here.get();
        people.with(|all| all.iter().filter(|p| here && p.camera).cloned().collect::<Vec<_>>())
    });
    ui! {
        view() {
            view(style = VoicePeopleList()) {
                for person in people, key = person.user_id {
                    VoicePerson(
                        shell = shell.clone(),
                        server = server,
                        who = CallPerson::new(channel, person.user_id, people, rev),
                        handle = person.username.clone(),
                        here = here,
                    )
                }
            }
            view(style = VoiceTileGrid()) {
                for person in senders, key = person.user_id {
                    VoiceTile(
                        shell = for_tiles.clone(),
                        who = CallPerson::new(channel, person.user_id, people, rev),
                        handle = person.username.clone(),
                    )
                }
            }
        }
    }
}

/// Somebody in the channel: their picture, with a ring while they are heard,
/// their name, and marks for what they switched off or on.
///
/// A press opens their card, and a right press their menu. While this tab is in
/// the call with them (`here`), a right press opens their volume instead, and a
/// press on somebody who shares their screen watches it. From outside the call
/// that takes a double press, which joins.
#[component]
fn VoicePerson(
    #[prop(required)] shell: ShellState,
    #[prop(static)] server: i64,
    #[prop(required)] who: CallPerson,
    #[prop(static)] handle: String,
    #[prop(required)] here: Memo<bool>,
) -> Element {
    let menu = shell.voice_row_menu;
    let popup = UserPopupCtx::of(&shell);
    let me = handle.eq_ignore_ascii_case(&crate::auth::current_username());
    let with_them = move || here.get() && !me;
    let hovered = signal(false);
    let anchor: Ref<ViewHandle> = Ref::new();
    let face = crate::avatar_chip::avatar_chip(&handle, theme::ACCENT, FACE_PX);
    let name = {
        let handle = handle.clone();
        move || {
            crate::mentions::people_revision();
            crate::auth::shown_name(&handle)
        }
    };
    let name_style = move || {
        crate::mentions::revision();
        // The colour of their highest coloured role, when they have one.
        let role = crate::mentions::name_color(&handle).filter(|hex| !hex.is_empty());
        StyleRules {
            font_size: Some(px(NAME_PX)),
            color: Some(match role {
                Some(hex) => theme::fixed(&hex),
                None if who.heard() => col(theme::SUCCESS),
                None if hovered.get() => col(TEXT_CHANNEL),
                None => col(TEXT_MUTED),
            }),
            max_lines: Some(1u32),
            min_width: Some(px(0.0)),
            flex_grow: Some(grow(1.0)),
            flex_shrink: Some(grow(1.0)),
            ..Default::default()
        }
    };
    // Whether a press waits to be the first of two.
    let once = signal(false);
    let press = move || {
        let watch = who.sharing() && !me;
        if watch && (here.peek() || once.peek()) {
            once.set(false);
            voice_call::watch(&shell, server, who.channel, who.user);
        } else if watch {
            once.set(true);
            let popup = popup.clone();
            runtime_core::after_ms_detached(DOUBLE_MS, move || {
                if once.is_alive() && once.peek() {
                    once.set(false);
                    popup.open_beside(who.user, anchor);
                }
            });
        } else {
            popup.open_beside(who.user, anchor);
        }
    };
    ui! {
        view(style = VoicePersonRow(), test_id = "voice-user") {
            view(style = VoiceFace()) {
                if who.heard() {
                    view(style = SpeakingRing(), test_id = "voice-user-speaking") {}
                }
                { face }
            }
            text(style = name_style) { name }
            view(style = VoiceMarks()) {
                if who.silenced() {
                    VoiceMark(test_id = "voice-user-silenced", glyph = MIC_OFF, says = "Muted for you", tint = theme::DANGER)
                }
                if who.muted() && !who.silenced() {
                    VoiceMark(test_id = "voice-user-muted", glyph = MIC_OFF, says = "Muted")
                }
                if who.deafened() {
                    VoiceMark(test_id = "voice-user-deafened", glyph = icons_lucide::HEADPHONE_OFF, says = "Deafened")
                }
                if who.on_camera() {
                    VoiceMark(test_id = "voice-user-camera", glyph = VIDEO, says = "Camera on")
                }
                if who.sharing() {
                    view(style = LiveBadge(), test_id = "share-live-badge") {
                        text(style = LiveBadgeText()) { "LIVE" }
                    }
                }
            }
            if menu.get() == Some(who.user) {
                VolumeMenu(who = who, anchor = anchor)
            }
        }
        .bind(anchor)
        .a11y_role(Role::Button)
        .focusable(true)
        .on_key_down(on_press_key(press.clone()))
        .on_hover(move |over| hovered.set(over))
        .on_touch(on_press_or_menu(
            move |_, _| press(),
            move |x, y| {
                if with_them() {
                    menu.set(if menu.get() == Some(who.user) { None } else { Some(who.user) });
                } else {
                    popup.open(who.user, x, y, true);
                }
            },
        ))
    }
}

/// One mark on somebody's row. A tooltip says what it means.
#[component]
fn VoiceMark(
    #[prop(static)] test_id: &'static str,
    #[prop(static, default = MIC_OFF)] glyph: IconData,
    #[prop(static)] says: &'static str,
    #[prop(static, default = theme::TEXT_FAINT)] tint: &'static str,
) -> Element {
    ui! {
        Tooltip(label = says) {
            view(test_id = test_id) {
                icon(glyph).color(move || theme::live(tint)).size(MARK_PX)
            }
        }
    }
}

/// Somebody's camera, small. The ring is on while they are heard. A press opens
/// the stage, and a right press their volume.
#[component]
fn VoiceTile(
    #[prop(required)] shell: ShellState,
    #[prop(required)] who: CallPerson,
    #[prop(static)] handle: String,
) -> Element {
    let menu = shell.voice_tile_menu;
    let anchor: Ref<ViewHandle> = Ref::new();
    let face = crate::avatar_chip::avatar_chip(&handle, theme::ACCENT, CAMERA_FACE_PX);
    let name = move || {
        crate::mentions::people_revision();
        crate::auth::shown_name(&handle)
    };
    // Dim while silenced here, as a muted channel's name is.
    let name_style = move || StyleRules {
        font_size: Some(px(11.0)),
        color: Some(col(if who.silenced() { theme::TEXT_FAINT } else { TEXT_MUTED })),
        max_lines: Some(1u32),
        min_width: Some(px(0.0)),
        flex_shrink: Some(grow(1.0)),
        ..Default::default()
    };
    let volume = move |_, _| menu.set(if menu.get() == Some(who.user) { None } else { Some(who.user) });
    let stage = move |_, _| voice_call::open_stage(&shell, who.channel);
    ui! {
        view(
            style = VoiceTileBox().heard(rx!(if who.heard() { VoiceTileBoxHeard::On } else { VoiceTileBoxHeard::Off })),
            test_id = "voice-tile",
        ) {
            view(style = VoiceTilePicture()) {
                { face }
                CallVideo(who = who, fill = true)
            }
            view(style = VoiceTileLabel(), test_id = "voice-tile-label") {
                if who.silenced() {
                    view(test_id = "voice-tile-muted-icon") {
                        icon(MIC_OFF).color(|| theme::live(theme::TEXT_FAINT)).size(12.0)
                    }
                }
                text(style = name_style) { name }
            }
            if menu.get() == Some(who.user) {
                VolumeMenu(who = who, anchor = anchor, tile = true)
            }
        }
        .on_touch(on_press_or_menu(stage, volume))
        .bind(anchor)
    }
}

/// How loud somebody is on this device: a slider, from silent to twice as loud
/// as they send it. Nobody is told. Somebody silenced elsewhere is at nothing
/// here, and heard again once the slider is moved.
#[component]
fn VolumeMenu(
    #[prop(required)] who: CallPerson,
    #[prop(required)] anchor: Ref<ViewHandle>,
    /// Opened on their tile, not on their row.
    #[prop(static)]
    tile: bool,
) -> Element {
    let volume = signal(if who.silenced() { 0.0 } else { crate::backend::get_user_volume(who.channel, who.user) });
    let moving = signal(false);
    // How often it was moved. Not a signal, which in a handler still says what
    // was before it.
    let moves = Rc::new(std::cell::Cell::new(0u32));
    // Over the thumb, whose middle stays half its width inside the ends.
    let bubble = move || {
        let part = (volume.get() / VOLUME_MOST).clamp(0.0, 1.0);
        StyleRules {
            position: Some(Position::Absolute),
            left: Some(px(VOLUME_THUMB / 2.0 + part * (VOLUME_WIDE - VOLUME_THUMB) - VOLUME_SAYS_WIDE / 2.0)),
            top: Some(px(-38.0)),
            width: Some(px(VOLUME_SAYS_WIDE)),
            align_items: Some(AlignItems::Center),
            padding_top: Some(px(4.0)),
            padding_bottom: Some(px(4.0)),
            pointer_events: Some(runtime_core::PointerEvents::None),
            ..crate::style_helpers::popover_panel()
        }
    };
    let (panel, slide) =
        if tile { ("voice-tile-menu", "voice-tile-volume") } else { ("voice-user-menu", "voice-user-volume") };
    ui! {
        anchored_overlay(
            target = AnchorTarget::from(anchor),
            side = ElementSide::Below,
            align = ElementAlign::Start,
            offset = 4.0,
            backdrop = BackdropMode::None,
        ) {
            view(style = StyleRules {
                padding_left: Some(px(VOLUME_PAD)),
                padding_right: Some(px(VOLUME_PAD)),
                padding_top: Some(px(VOLUME_PAD)),
                padding_bottom: Some(px(VOLUME_PAD)),
                ..crate::style_helpers::popover_panel()
            }, test_id = panel) {
                view(style = StyleRules { position: Some(Position::Relative), ..Default::default() }) {
                    slider(
                        value = volume,
                        min = 0.0,
                        max = VOLUME_MOST,
                        step = 0.05,
                        on_change = move |v: f32| {
                            volume.set(v);
                            crate::backend::set_user_volume(who.channel, who.user, v).ok();
                            if who.silenced() {
                                who.silence(false);
                            }
                            // The slider does not say when it is let go.
                            let (moves, this) = (moves.clone(), moves.get().wrapping_add(1));
                            moves.set(this);
                            moving.set(true);
                            runtime_core::after_ms_detached(VOLUME_SAID_MS, move || {
                                if moves.get() == this && moving.is_alive() {
                                    moving.set(false);
                                }
                            });
                        },
                        style = UserVolumeSlider(),
                        test_id = slide,
                    ) {}
                    .a11y_label("User volume")
                    if moving.get() {
                        view(style = bubble, test_id = "voice-volume-says") {
                            text(style = StyleRules { font_size: Some(px(VOLUME_PX)), color: Some(col(theme::TEXT_STRONG)), ..Default::default() }) {
                                rx!(format!("{:.0}%", volume.get() * 100.0))
                            }
                        }
                    }
                }
            }
        }
    }
}
