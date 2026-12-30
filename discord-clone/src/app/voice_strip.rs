//! The strip above the user panel while this tab is in a call, or on its way
//! into one: how the call does, where it is, the button that leaves it, and
//! those that send the camera and the screen.

use crate::call_button::{CallButton, Control};
use crate::icon_button::{IconButton, IconButtonSize};
use crate::styles::{
    VoiceStripBox, VoiceStripLine, VoiceStripPlace, VoiceStripSend, VoiceStripSends, VoiceStripText, VoiceStripWhy,
};
use crate::text_button::{ButtonKind, ButtonSize, TextButton};
use crate::theme;
use super::voice_call::{current, press};
use super::*;
use runtime_core::accessibility::Role;
use runtime_core::{component, Memo};

const SIGNAL_PX: f32 = 18.0;
const TITLE_PX: f32 = 13.0;
/// How long joining may take before the stage says why it might.
const SLOW_MS: i32 = 5_000;

/// The channel and its server, by name. Another server than the one of the
/// call can be open, so the channel is looked up by itself; `channels` only
/// tells when to look again.
fn place(
    server: i64,
    channel: i64,
    channels: Signal<Vec<crate::servers::ChannelSummary>>,
    servers: Signal<Vec<crate::servers::ServerSummary>>,
) -> String {
    channels.with(|_| ());
    let channel = crate::backend::channel_name(channel).unwrap_or_else(|| "Voice".to_string());
    match servers.with(|all| all.iter().find(|s| s.id == server).map(|s| s.name.clone())) {
        Some(server) => format!("{channel} / {server}"),
        None => channel,
    }
}

/// How the call does.
#[derive(Clone, Copy, PartialEq)]
enum Line {
    Joining,
    Up,
    /// The server counts this account in, but no sound goes through.
    Down,
}

impl Line {
    fn title(self) -> &'static str {
        match self {
            Line::Joining => "Connecting…",
            Line::Up => "Voice Connected",
            Line::Down => "No Connection",
        }
    }

    fn tint(self) -> &'static str {
        match self {
            Line::Joining => theme::WARNING,
            Line::Up => theme::SUCCESS,
            Line::Down => theme::DANGER,
        }
    }
}

/// Shows nothing while this tab is in no call.
#[component]
pub(super) fn VoiceStrip(#[prop(required)] shell: ShellState, #[prop(required)] button_size: Memo<IconButtonSize>) -> Element {
    let ShellState { joining, joined_voice, call_trouble, camera, screen_share, live_channels, live_servers, .. } = shell.clone();
    let call = memo(move || current(joining.get(), joined_voice.get()));
    let why = memo(move || call_trouble.get().filter(|_| joining.get().is_none()));
    let line = memo(move || {
        if joining.get().is_some() {
            Line::Joining
        } else if why.with(|why| why.is_some()) {
            Line::Down
        } else {
            Line::Up
        }
    });
    let title = move || StyleRules {
        font_size: Some(px(TITLE_PX)),
        font_weight: Some(FontWeight::SemiBold),
        color: Some(col(line.get().tint())),
        ..Default::default()
    };
    let retry = press(&shell, |s| {
        if let Some((server, channel)) = s.joined_voice.peek() {
            voice_call::join(s, server.into(), channel.into());
        }
    });
    let leave = press(&shell, voice_call::leave);
    let film = press(&shell, voice_call::toggle_camera);
    let share = press(&shell, voice_call::toggle_share);
    ui! {
        match call.get() {
            None => {},
            Some((server, channel)) => {{
                let (server, channel) = (*server, *channel);
                let (retry, leave, film, share) = (retry.clone(), leave.clone(), film.clone(), share.clone());
                ui! {
                    view(style = VoiceStripBox(), test_id = "voice-strip") {
                        view(style = VoiceStripLine()) {
                            icon(icons_lucide::SIGNAL).color(move || theme::live(line.get().tint())).size(SIGNAL_PX)
                            view(style = VoiceStripText()) {
                                text(style = title) { move || line.get().title().to_string() }
                                text(style = VoiceStripPlace()) { move || place(server, channel, live_channels, live_servers) }
                            }
                            .a11y_role(Role::Status)
                            IconButton(
                                test_id = "voice-disconnect",
                                label = "Disconnect",
                                glyph = icons_lucide::PHONE_OFF,
                                size = button_size,
                                on_press = leave,
                            )
                        }
                        match why.get() {
                            None => {},
                            Some(why) => {
                                text(style = VoiceStripWhy(), test_id = "voice-trouble") { why.clone() }
                                TextButton(
                                    test_id = "voice-retry",
                                    label = "Try Again",
                                    kind = ButtonKind::Secondary,
                                    size = ButtonSize::Small,
                                    on_press = retry.clone(),
                                )
                            }
                        }
                        if line.get() == Line::Up {
                            view(style = VoiceStripSends()) {
                                view(style = VoiceStripSend()) {
                                    CallButton(
                                        test_id = "user-camera",
                                        control = Control::Send,
                                        label = "Turn On Camera",
                                        on_label = "Turn Off Camera",
                                        glyph = VIDEO,
                                        on_glyph = VIDEO,
                                        flat = true,
                                        on = camera,
                                        on_press = film.clone(),
                                    )
                                }
                                view(style = VoiceStripSend()) {
                                    CallButton(
                                        test_id = "user-share",
                                        control = Control::Send,
                                        label = "Share Screen",
                                        on_label = "Stop Sharing",
                                        glyph = SCREEN_SHARE,
                                        on_glyph = icons_lucide::SCREEN_SHARE_OFF,
                                        flat = true,
                                        on = screen_share,
                                        on_press = share.clone(),
                                    )
                                }
                            }
                        }
                    }
                }
            }}
        }
    }
}

/// Over the stage, while there is something to say of its call: on a phone the
/// strip is on another page.
#[component]
pub(super) fn StageStatus(#[prop(required)] shell: ShellState) -> Element {
    let ShellState { joining, joined_voice, call_trouble, voice_error, stage_shown, .. } = shell.clone();
    // Long on the way, it says what may be in the way.
    let slow = signal(false);
    runtime_core::effect!({
        let on = joining.get();
        slow.set(false);
        if on.is_some() {
            runtime_core::after_ms_detached(SLOW_MS, move || {
                if slow.is_alive() && joining.peek() == on {
                    slow.set(true);
                }
            });
        }
    });
    // The line, what is said under it, and whether it can be tried again.
    let says = memo(move || {
        let (_, channel) = current(joining.get(), joined_voice.get())?;
        if stage_shown.get() != Some(channel) {
            return None;
        }
        if joining.get().is_some() {
            let why = if slow.get() { "If your browser asks for the microphone, allow it." } else { "" };
            return Some((Line::Joining.title(), Line::Joining.tint(), why.to_string(), false));
        }
        if let Some(why) = call_trouble.get() {
            return Some((Line::Down.title(), Line::Down.tint(), why, true));
        }
        let held = voice_error.get().is_some_and(|(at, why)| at == channel && why == voice_call::BLOCKED);
        held.then(|| ("Sound is off", theme::WARNING, voice_call::BLOCKED.to_string(), false))
    });
    let retry = press(&shell, |s| {
        if let Some((server, channel)) = s.joined_voice.peek() {
            voice_call::join(s, server.into(), channel.into());
        }
    });
    ui! {
        match says.get() {
            None => {},
            Some((title, tint, why, again)) => {{
                let (title, tint, why, again, retry) = (*title, *tint, (!why.is_empty()).then(|| why.clone()), *again, retry.clone());
                ui! {
                    view(style = StyleRules {
                        position: Some(Position::Absolute),
                        top: Some(px(56.0)),
                        left: Some(px(16.0)),
                        right: Some(px(16.0)),
                        align_items: Some(AlignItems::Center),
                        ..Default::default()
                    }, test_id = "stage-status") {
                        view(style = StyleRules {
                            align_items: Some(AlignItems::Center),
                            gap: Some(px(6.0)),
                            padding_top: Some(px(10.0)),
                            padding_bottom: Some(px(10.0)),
                            padding_left: Some(px(16.0)),
                            padding_right: Some(px(16.0)),
                            ..crate::style_helpers::popover_panel()
                        }) {
                            text(style = StyleRules { font_size: Some(px(TITLE_PX)), font_weight: Some(FontWeight::SemiBold), color: Some(col(tint)), ..Default::default() }) { title.to_string() }
                            if let Some(why) = &why {
                                text(style = VoiceStripWhy()) { why.clone() }
                            }
                            if again {
                                TextButton(
                                    test_id = "stage-retry",
                                    label = "Try Again",
                                    kind = ButtonKind::Secondary,
                                    size = ButtonSize::Small,
                                    on_press = retry.clone(),
                                )
                            }
                        }
                        .a11y_role(Role::Status)
                    }
                }
            }}
        }
    }
}
