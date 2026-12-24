//! The voice stage: Discord's big voice-channel view. Opened by tapping the voice channel you are already in; it covers the main
//! column (the sidebar stays) with one large tile per person: their screen share or camera when they have one, otherwise their
//! avatar centred on a colour, with their name bottom-left and a ring while they speak. A bar at the bottom has the mic, camera
//! and share buttons and the red leave button.
//!
//! Nothing here is built again while people talk, which moves `rev` several times a second: a video that is built again shows an
//! empty frame first, and a button replaced between a press and its release never sees the release. A tile stays for as long as its
//! person does and shows by itself what changes about them; the header and the control bar follow their own signals.

use crate::call_button::{CallButton, Control};
use crate::call_people::{people_in, CallPerson, Roster};
use crate::call_video::CallVideo;
use crate::icon_button::Press;
use crate::style_helpers::{col, pct, px, rounded};
use crate::styles::{StageRing, TileButtonBox, TileButtonText, TileButtons};
use crate::theme;
use discord_server::voice::VoiceUser;
use icons_lucide::{MIC, MIC_OFF, PHONE_OFF, SCREEN_SHARE, VIDEO, VIDEO_OFF, VOLUME_2};
use runtime_core::{
    component, icon, memo, pressable, rx, switch, ui, AlignItems, Element, FlexDirection, FlexWrap, FontWeight, IntoElement,
    JustifyContent, Memo, Overflow, Position, Signal, StyleRules,
};

/// The size of a person's picture on their tile.
const FACE_PX: f32 = 84.0;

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

fn nothing() -> Element {
    ui! { view(style = StyleRules { width: Some(px(0.0)), height: Some(px(0.0)), ..Default::default() }) {} }
}

/// A tile for each of the `people` in `channel`.
#[component]
fn StageGrid(
    #[prop(static)] channel: i64,
    #[prop(required)] people: Memo<Vec<VoiceUser>>,
    #[prop(required)] rev: Signal<u32>,
    #[prop(required)] viewer_open: Signal<bool>,
    #[prop(required)] watch: Signal<Vec<i64>>,
) -> Element {
    let count = memo(move || people.with(|all| all.len()));
    ui! {
        view(style = StyleRules {
            flex_direction: Some(FlexDirection::Row),
            flex_wrap: Some(FlexWrap::Wrap),
            flex_grow: Some(crate::avatar_chip::grow(1.0)),
            width: Some(pct(100.0)),
            padding_left: Some(px(12.0)),
            padding_right: Some(px(12.0)),
            ..Default::default()
        }, test_id = "stage-grid") {
            // Somebody who starts to share gets a new tile: a screen is shown whole, a face fills its tile.
            for person in people, key = format!("{}{}", person.user_id, if person.screen_share { " screen" } else { "" }) {
                StageTile(
                    who = CallPerson::new(channel, person.user_id, people, rev),
                    handle = person.username.clone(),
                    screen = person.screen_share,
                    count = count,
                    viewer_open = viewer_open,
                    watch = watch,
                )
            }
        }
    }
}

/// One of `count` people: their `screen` or camera over the whole tile, or their picture on their colour. Their name is in a
/// corner, and a ring is around the tile while they are heard. Somebody else's screen has buttons that show it large; this tab
/// has no picture of its own.
#[component]
fn StageTile(
    #[prop(required)] who: CallPerson,
    #[prop(static)] handle: String,
    #[prop(static)] screen: bool,
    #[prop(required)] count: Memo<usize>,
    #[prop(required)] viewer_open: Signal<bool>,
    #[prop(required)] watch: Signal<Vec<i64>>,
) -> Element {
    let watchable = screen && !handle.eq_ignore_ascii_case(&crate::auth::current_username());
    let face = crate::avatar_chip::avatar_chip(&handle, theme::ACCENT, FACE_PX);
    let cell_style = move || {
        let cols = crate::share_watch::stage_columns(count.get());
        let rows = crate::share_watch::rows_for(count.get(), cols);
        StyleRules {
            width: Some(pct(100.0 / cols as f32)),
            height: Some(pct(100.0 / rows as f32)),
            padding_left: Some(px(4.0)),
            padding_right: Some(px(4.0)),
            padding_top: Some(px(4.0)),
            padding_bottom: Some(px(4.0)),
            ..Default::default()
        }
    };
    let tile_style = {
        let handle = handle.clone();
        move || {
            crate::mentions::revision();
            StyleRules {
                width: Some(pct(100.0)),
                height: Some(pct(100.0)),
                background: Some(tile_background(&handle)),
                position: Some(Position::Relative),
                align_items: Some(AlignItems::Center),
                justify_content: Some(JustifyContent::Center),
                overflow: Some(Overflow::Hidden),
                ..rounded(10.0)
            }
        }
    };
    let name = move || {
        crate::mentions::people_revision();
        crate::auth::shown_name(&handle)
    };
    ui! {
        view(style = cell_style) {
            view(style = tile_style, test_id = "stage-tile") {
                { face }
                CallVideo(who = who, fill = !screen)
                view(style = StyleRules {
                    position: Some(Position::Absolute),
                    left: Some(px(10.0)),
                    bottom: Some(px(10.0)),
                    padding_left: Some(px(8.0)),
                    padding_right: Some(px(8.0)),
                    padding_top: Some(px(3.0)),
                    padding_bottom: Some(px(3.0)),
                    flex_direction: Some(FlexDirection::Row),
                    align_items: Some(AlignItems::Center),
                    gap: Some(px(4.0)),
                    background: Some(col(theme::OVERLAY)),
                    ..rounded(5.0)
                }, test_id = "stage-name") {
                    if who.muted() {
                        icon(MIC_OFF).color(|| theme::live(theme::DANGER)).size(12.0)
                    }
                    text(style = StyleRules {
                        font_size: Some(px(13.0)),
                        color: Some(col(theme::TEXT_STRONG)),
                        max_lines: Some(1u32),
                        ..Default::default()
                    }) { name }
                }
                if watchable {
                    view(style = TileButtons()) {
                        TileButton(
                            test_id = "stage-watch",
                            label = "Watch",
                            on_press = move || {
                                watch.set(vec![who.user]);
                                viewer_open.set(true);
                            },
                        )
                        TileButton(
                            test_id = "stage-popout",
                            label = "Pop out",
                            on_press = move || {
                                crate::share_viewer::pop_out(who.channel, who.user);
                            },
                        )
                    }
                }
                if who.heard() {
                    view(style = StageRing(), test_id = "stage-ring") {}
                }
            }
        }
    }
}

/// A small button over somebody's screen.
#[component]
fn TileButton(
    #[prop(static)] test_id: &'static str,
    #[prop(static)] label: &'static str,
    #[prop(static)] on_press: Press,
) -> Element {
    pressable(vec![ui! { text(style = TileButtonText()) { label } }], move || on_press.run())
        .with_style(TileButtonBox())
        .test_id(test_id)
        .into_element()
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
    viewer_open: Signal<bool>,
    watch: Signal<Vec<i64>>,
    channels: Signal<Vec<crate::servers::ChannelSummary>>,
    #[prop(static)] roster: Roster,
) -> Element {
    let wrap_style = move || {
        let on = shown.get().is_some();
        StyleRules {
            position: Some(Position::Absolute),
            left: Some(px(0.0)),
            top: Some(px(0.0)),
            width: Some(if on { pct(100.0) } else { px(0.0) }),
            height: Some(if on { pct(100.0) } else { px(0.0) }),
            background: Some(col(theme::BG_FLOATING)),
            flex_direction: Some(FlexDirection::Column),
            overflow: Some(Overflow::Hidden),
            ..Default::default()
        }
    };

    // --- header: the channel's name -------------------------------------------------------------------------------------
    let header = ui! {
        switch(
            move || (shown.get(), channels.get().len()),
            move |state: &(Option<i64>, usize)| {
                let Some(cid) = state.0 else { return nothing() };
                let chan_name = channels.get().iter().find(|c| c.id == cid).map(|c| c.name.clone()).unwrap_or_default();
                ui! {
                    view(style = StyleRules {
                        flex_direction: Some(FlexDirection::Row),
                        align_items: Some(AlignItems::Center),
                        gap: Some(px(8.0)),
                        height: Some(px(48.0)),
                        padding_left: Some(px(16.0)),
                        flex_shrink: Some(crate::avatar_chip::grow(0.0)),
                        ..Default::default()
                    }, test_id = "stage-header") {
                        icon(VOLUME_2).color(|| theme::live(theme::TEXT_MUTED)).size(18.0)
                        text(style = StyleRules {
                            font_size: Some(px(15.0)),
                            font_weight: Some(FontWeight::SemiBold),
                            color: Some(col(theme::TEXT_STRONG)),
                            ..Default::default()
                        }) { chan_name }
                    }
                }
            },
        )
    };

    // --- tiles: one per person ------------------------------------------------------------------------------------------
    let grid = ui! {
        match shown.get() {
            None => {},
            Some(channel) => {
                StageGrid(
                    channel = *channel,
                    people = people_in(*channel, &roster, rev),
                    rev = rev,
                    viewer_open = viewer_open,
                    watch = watch,
                )
            }
        }
    };

    // --- control bar: mic, camera, share, leave -------------------------------------------------------------------------
    let bar = ui! {
        match shown.get() {
            None => {},
            Some(_) => {{
                let (mute, camera_press, share, leave) = (on_mute.clone(), on_camera.clone(), on_share.clone(), on_leave.clone());
                ui! {
                    view(style = StyleRules {
                        flex_direction: Some(FlexDirection::Row),
                        justify_content: Some(JustifyContent::Center),
                        align_items: Some(AlignItems::Center),
                        gap: Some(px(10.0)),
                        height: Some(px(76.0)),
                        flex_shrink: Some(crate::avatar_chip::grow(0.0)),
                        ..Default::default()
                    }, test_id = "stage-controls") {
                        CallButton(
                            test_id = "stage-mic",
                            control = Control::Mute,
                            label = "Mute",
                            on_label = "Unmute",
                            glyph = MIC,
                            on_glyph = MIC_OFF,
                            on = rx!(muted.get() || deafened.get()),
                            on_press = mute,
                        )
                        CallButton(
                            test_id = "stage-camera",
                            control = Control::Send,
                            label = "Turn On Camera",
                            on_label = "Turn Off Camera",
                            glyph = VIDEO_OFF,
                            on_glyph = VIDEO,
                            on = camera,
                            on_press = camera_press,
                        )
                        CallButton(
                            test_id = "stage-share",
                            control = Control::Send,
                            label = "Share Screen",
                            on_label = "Stop Sharing",
                            glyph = SCREEN_SHARE,
                            on_glyph = SCREEN_SHARE,
                            on = screen_share,
                            on_press = share,
                        )
                        CallButton(
                            test_id = "stage-leave",
                            control = Control::Leave,
                            label = "Disconnect",
                            glyph = PHONE_OFF,
                            on_press = leave,
                        )
                    }
                }
            }}
        }
    };

    ui! {
        view(style = wrap_style, test_id = "voice-stage") {
            { header }
            { grid }
            { bar }
        }
    }
}
