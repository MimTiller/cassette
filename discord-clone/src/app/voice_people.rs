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
    LiveBadge, LiveBadgeText, SpeakingRing, VoiceFace, VoiceMarks, VoicePeopleList, VoicePersonRow, VoiceTileBox,
    VoiceTileBoxHeard, VoiceTileBoxShape, VoiceTileGrid, VoiceTileLabel, VoiceTilePicture, VoiceTileWatch, VoiceTileWatchText,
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
const SCREEN_FACE_PX: f32 = 40.0;

/// The size of a name in the list, and of the marks after it.
const NAME_PX: f32 = 14.0;
const MARK_PX: f32 = 14.0;

/// The space around the volume menu's parts, between them, and its text's size.
const VOLUME_PAD: f32 = 10.0;
const VOLUME_GAP: f32 = 6.0;
const VOLUME_PX: f32 = 12.0;

/// The `people` in `channel`, and below them the videos sent into it while
/// this tab is in the call.
#[component]
pub(super) fn VoicePeople(
    #[prop(required)] shell: ShellState,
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
                        who = CallPerson::new(channel, person.user_id, people, rev),
                        handle = person.username.clone(),
                        here = here,
                    )
                }
            }
            view(style = VoiceTileGrid()) {
                // Somebody who starts to share gets a new tile: a screen has another shape than a face.
                for person in senders, key = format!("{}{}", person.user_id, if person.screen_share { " screen" } else { "" }) {
                    VoiceTile(
                        shell = for_tiles.clone(),
                        who = CallPerson::new(channel, person.user_id, people, rev),
                        handle = person.username.clone(),
                        screen = person.screen_share,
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
/// press on somebody who shares opens the large view on their screen.
#[component]
fn VoicePerson(
    #[prop(required)] shell: ShellState,
    #[prop(required)] who: CallPerson,
    #[prop(static)] handle: String,
    #[prop(required)] here: Memo<bool>,
) -> Element {
    let ShellState { voice_row_menu: menu, share_viewer_open, share_watch, .. } = shell;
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
    let press = move || {
        if with_them() && who.sharing() {
            share_watch.set(vec![who.user]);
            share_viewer_open.set(true);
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
        .on_key_down(on_press_key(press))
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

/// The video somebody sends, small: their camera, or in a wider box their
/// whole `screen`. The ring is on while they are heard. A press opens or closes
/// the stage, and a right press their volume.
#[component]
fn VoiceTile(
    #[prop(required)] shell: ShellState,
    #[prop(required)] who: CallPerson,
    #[prop(static)] handle: String,
    #[prop(static)] screen: bool,
) -> Element {
    let ShellState { voice_tile_menu: menu, share_viewer_open, share_watch, voice_stage, .. } = shell;
    let anchor: Ref<ViewHandle> = Ref::new();
    let shape = if screen { VoiceTileBoxShape::Screen } else { VoiceTileBoxShape::Camera };
    let face = crate::avatar_chip::avatar_chip(&handle, theme::ACCENT, if screen { SCREEN_FACE_PX } else { CAMERA_FACE_PX });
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
    let watch = move |_, _| {
        share_watch.set(vec![who.user]);
        share_viewer_open.set(true);
    };
    let stage = move |_, _| {
        voice_stage.set(if voice_stage.get() == Some(who.channel) { None } else { Some(who.channel) });
    };
    ui! {
        view(
            style = VoiceTileBox().shape(shape).heard(rx!(if who.heard() { VoiceTileBoxHeard::On } else { VoiceTileBoxHeard::Off })),
            test_id = "voice-tile",
        ) {
            view(style = VoiceTilePicture()) {
                { face }
                CallVideo(who = who, fill = !screen)
            }
            view(style = VoiceTileLabel(), test_id = "voice-tile-label") {
                if who.silenced() {
                    view(test_id = "voice-tile-muted-icon") {
                        icon(MIC_OFF).color(|| theme::live(theme::TEXT_FAINT)).size(12.0)
                    }
                }
                text(style = name_style) { name }
                // A screen is too small to read here.
                if screen {
                    view(style = VoiceTileWatch(), test_id = "share-open-viewer") {
                        text(style = VoiceTileWatchText()) { "Watch" }
                    }
                    .on_touch(on_press_or_menu(watch, volume))
                }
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
/// as they send it, and a switch that silences them. Nobody is told. Silencing
/// leaves the slider where it is, so that switching back restores it.
#[component]
fn VolumeMenu(
    #[prop(required)] who: CallPerson,
    #[prop(required)] anchor: Ref<ViewHandle>,
    /// Opened on their tile, not on their row.
    #[prop(static)]
    tile: bool,
) -> Element {
    let volume = signal(crate::backend::get_user_volume(who.channel, who.user));
    let silenced = signal(who.silenced());
    let (panel, slide, switch_off) = if tile {
        ("voice-tile-menu", "voice-tile-volume", "voice-tile-mute")
    } else {
        ("voice-user-menu", "voice-user-volume", "voice-user-mute")
    };
    ui! {
        anchored_overlay(
            target = AnchorTarget::from(anchor),
            side = ElementSide::Below,
            align = ElementAlign::Start,
            offset = 4.0,
            backdrop = BackdropMode::None,
        ) {
            view(style = StyleRules {
                gap: Some(px(VOLUME_GAP)),
                padding_left: Some(px(VOLUME_PAD)),
                padding_right: Some(px(VOLUME_PAD)),
                padding_top: Some(px(VOLUME_PAD)),
                padding_bottom: Some(px(VOLUME_PAD)),
                ..crate::style_helpers::popover_panel()
            }, test_id = panel) {
                text(style = section_label()) { "User volume" }
                slider(
                    value = volume,
                    min = 0.0,
                    max = 2.0,
                    step = 0.05,
                    on_change = move |v: f32| {
                        volume.set(v);
                        crate::backend::set_user_volume(who.channel, who.user, v).ok();
                    },
                    test_id = slide,
                ) {}
                view(style = StyleRules {
                    flex_direction: Some(FlexDirection::Row),
                    align_items: Some(AlignItems::Center),
                    gap: Some(px(VOLUME_GAP)),
                    ..Default::default()
                }) {
                    toggle(
                        value = silenced,
                        on_change = move |on: bool| {
                            silenced.set(on);
                            who.silence(on);
                        },
                        test_id = switch_off,
                    ) {}
                    text(style = StyleRules { font_size: Some(px(VOLUME_PX)), color: Some(col(TEXT_MUTED)), ..Default::default() }) {
                        rx!(if silenced.get() { "Muted for you".to_string() } else { format!("{:.0}%", volume.get() * 100.0) })
                    }
                }
            }
        }
    }
}
