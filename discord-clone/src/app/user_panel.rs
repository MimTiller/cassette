//! The bottom-left user panel.
//! Split out of `app.rs`; `use super::*` keeps app.rs's imports and shared
//! colors/helpers in scope.

use crate::icon_button::{IconButton, IconButtonSize};
use crate::menu::MenuItem;
use crate::presence_dot::PresenceDot;
use crate::styles::{UserTag, UserTagOpen, UserTagSlot};
use crate::theme;
use crate::tooltip::Tooltip;
use super::voice_strip::VoiceStrip;
use super::*;
use runtime_core::{pressable, rx, IntoElement};

/// The space around the panel and between its two rows.
const PANEL_PAD: f32 = 6.0;

/// The bottom-left user profile section, as Discord has it: a single row —
/// avatar (with status dot) and name/status on the left, and the mic-mute,
/// deafen, and settings-gear icon buttons on the right. Identity comes from
/// the signed-in account (`crate::mentions::my_username`); the live presence
/// status comes from the
/// `user_status` signal, so the strip can show Idle / DND without touching
/// the data.
///
/// Clicking the avatar or the name opens the status menu (`status_menu`):
/// Online, Idle, Do Not Disturb, Invisible, and Edit Profile, which flips
/// `profile_mode` to show User Settings at its Profile section. Log Out and
/// the keyboard shortcuts are not repeated here: both are rows in the User
/// Settings sidebar the gear opens.
///
/// While the user is in a voice channel, a strip above the row says so (see
/// `voice_strip`).
pub(super) fn user_panel(s: &ShellState) -> Element {
    let ShellState { user_status, profile_mode, muted, deafened, status_menu, gateway, .. } = s.clone();
    let panel_style = StyleRules {
        // The status menu floats above the panel.
        position: Some(Position::Relative),
        padding_top: Some(px(PANEL_PAD)),
        padding_bottom: Some(px(PANEL_PAD)),
        padding_left: Some(px(PANEL_PAD)),
        padding_right: Some(px(PANEL_PAD)),
        gap: Some(px(PANEL_PAD)),
        flex_direction: Some(FlexDirection::Column),
        background: Some(col(USER_BAR)),
        ..Default::default()
    };
    let row_style = StyleRules {
        // One row (avatar, name and status, then the buttons); when the sidebar is too narrow for all of it (a dragged-in
        // desktop sidebar, a tablet or a phone) the buttons wrap onto a second line instead of squeezing the name.
        flex_direction: Some(FlexDirection::Row),
        flex_wrap: Some(FlexWrap::Wrap),
        align_items: Some(AlignItems::Center),
        ..Default::default()
    };
    let tag_hovered = signal(false);
    let dot = ui! {
        PresenceDot(
            role = rx!(user_status.get().color()),
            ring = rx!(if tag_hovered.get() || status_menu.get() { theme::BG_SELECTED } else { USER_BAR }),
        )
    };
    let text_stack = StyleRules {
        flex_direction: Some(FlexDirection::Column),
        flex_grow: Some(grow(1.0)),
        min_width: Some(px(0.0)),
        overflow: Some(Overflow::Hidden),
        ..Default::default()
    };
    // `max_lines` clamps the label to one line and lets it shrink below
    // its natural width; its tooltip has the whole name.
    let name_style = StyleRules {
        font_size: Some(px(14.0)),
        font_weight: Some(FontWeight::SemiBold),
        color: Some(col(TEXT)),
        max_lines: Some(1u32),
        ..Default::default()
    };
    // The name/status pair always shows the presence status; a call gets its own strip above this row.
    let status_style = StyleRules {
        font_size: Some(px(12.0)),
        color: Some(col(TEXT_MUTED)),
        ..Default::default()
    };

    // The avatar and the name are one button; it opens the status menu.
    let shown_name = || crate::auth::shown_name(&crate::mentions::my_username());
    let full_name = rx!(if status_menu.get() { String::new() } else { shown_name() });
    let face = switch(crate::mentions::my_username, |username| {
        crate::avatar_chip::avatar_chip(username, theme::ACCENT, 32.0)
    });
    let tag = pressable(
        vec![
            ui! {
                view(style = StyleRules {
                    width: Some(px(32.0)),
                    height: Some(px(32.0)),
                    position: Some(Position::Relative),
                    flex_shrink: Some(grow(0.0)),
                    ..rounded(16.0)
                }) {
                    face
                    dot
                }
            },
            ui! {
                view(style = text_stack) {
                    text(style = name_style) { move || shown_name() }
                    text(style = status_style) { move || user_status.get().name().to_string() }
                }
            },
        ],
        move || status_menu.set(!status_menu.get()),
    )
    .on_hover(move |over| tag_hovered.set(over))
    .with_style(UserTag().open(rx!(if status_menu.get() { UserTagOpen::On } else { UserTagOpen::Off })))
    .test_id("user-panel-avatar")
    .a11y_label("Set status")
    .into_element();
    // A phone's sidebar is the whole window, so the buttons grow to a tap size there.
    let button_size = memo(move || if crate::app::mobile::is_phone() { IconButtonSize::Touch } else { IconButtonSize::Medium });
    // Outside a call they say how the next one starts.
    let mic_btn = ui! {
        IconButton(
            test_id = "user-mic",
            label = "Mute",
            glyph = MIC,
            active = rx!(muted.get() || deafened.get()),
            active_label = Some("Unmute"),
            active_glyph = Some(MIC_OFF),
            active_tint = theme::DANGER,
            size = button_size,
            on_press = voice_call::press(s, voice_call::toggle_mute),
        )
    };
    let deafen_btn = ui! {
        IconButton(
            test_id = "user-deafen",
            label = "Deafen",
            glyph = HEADPHONES,
            active = deafened,
            active_label = Some("Undeafen"),
            active_glyph = Some(icons_lucide::HEADPHONE_OFF),
            active_tint = theme::DANGER,
            size = button_size,
            on_press = voice_call::press(s, voice_call::toggle_deafen),
        )
    };
    // Settings gear: opens the full-screen User Settings overlay. Log Out
    // and the Keybinds section live in that screen's sidebar.
    let settings_btn = ui! {
        IconButton(
            test_id = "user-settings",
            label = "User Settings",
            glyph = SETTINGS,
            size = button_size,
            on_press = {
                let s = s.clone();
                move || s.open_user_settings()
            },
        )
    };
    let menu = status_menu_view(status_menu, user_status, profile_mode, gateway.clone());
    let shell = s.clone();
    ui! {
        view(style = panel_style) {
            menu
            VoiceStrip(shell = shell, button_size = button_size)
            view(style = row_style) {
                view(style = UserTagSlot()) {
                    Tooltip(label = full_name) { tag }
                }
                // The buttons stay together: they sit at the right of the row, or wrap as a group onto a second line.
                view(style = StyleRules {
                    flex_direction: Some(FlexDirection::Row),
                    align_items: Some(AlignItems::Center),
                    justify_content: Some(JustifyContent::FlexEnd),
                    flex_shrink: Some(grow(0.0)),
                    ..Default::default()
                }) {
                    mic_btn
                    deafen_btn
                    settings_btn
                }
            }
        }
    }
}

/// Show `st` as the user's status; Do Not Disturb also silences
/// notifications.
pub(super) fn set_status(user_status: Signal<Status>, st: Status) {
    crate::notify::set_do_not_disturb(st == Status::Dnd);
    user_status.set(st);
}

/// The status menu the avatar opens (Discord's status popout): the four
/// statuses, each with its dot, then Edit Profile. It floats above the user
/// panel at the popup level, so the click-outside layer closes it.
fn status_menu_view(
    open: Signal<bool>,
    user_status: Signal<Status>,
    profile_mode: Signal<bool>,
    gateway: crate::backend::Gateway,
) -> Element {
    ui! {
        if open.get() {{
            let current = user_status.peek();
            let row = |st: Status| {
                let gateway = gateway.clone();
                let test_id: &'static str = match st {
                    Status::Online => "status-row-online",
                    Status::Idle => "status-row-idle",
                    Status::Dnd => "status-row-dnd",
                    Status::Invisible => "status-row-invisible",
                };
                ui! {
                    MenuItem(
                        test_id = test_id,
                        label = st.name(),
                        hint = st.hint(),
                        selected = st == current,
                        on_press = move || {
                            open.set(false);
                            set_status(user_status, st);
                            gateway.set_status(st.wire().to_string());
                        },
                    ) {
                        view(style = StyleRules {
                            width: Some(px(10.0)),
                            height: Some(px(10.0)),
                            flex_shrink: Some(grow(0.0)),
                            background: Some(col(st.color())),
                            ..rounded(5.0)
                        }) {}
                    }
                }
            };
            ui! {
                view(style = StyleRules {
                    position: Some(Position::Absolute),
                    left: Some(px(8.0)),
                    right: Some(px(8.0)),
                    bottom: Some(px(56.0)),
                    z_index: Some(super::popups::POPUP_Z),
                    ..crate::style_helpers::menu_panel()
                }, test_id = "status-menu") {
                    { row(Status::Online) }
                    { row(Status::Idle) }
                    { row(Status::Dnd) }
                    { row(Status::Invisible) }
                    view(style = crate::styles::MenuDivider()) {}
                    MenuItem(
                        test_id = "status-row-edit-profile",
                        label = "Edit Profile",
                        glyph = Some(icons_lucide::PENCIL),
                        on_press = move || {
                            open.set(false);
                            profile_mode.set(true);
                        },
                    )
                }
            }
        }}
    }
}

