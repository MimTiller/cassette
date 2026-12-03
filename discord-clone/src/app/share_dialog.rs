//! The "Share your screen" dialog: asked before a share starts, what resolution (720p / 1080p) and what frame rate
//! (15 / 30 / 60). Go Live starts the share with those; the browser then shows its own screen picker. Opened by the user
//! panel's share button and the voice stage's.

use super::user_panel::watch_screen_share;
use super::*;

/// One choice chip: lit in the accent when it is the chosen one.
fn chip(label: String, id: &'static str, chosen: impl Fn() -> bool + Copy + 'static, pick: impl Fn() + 'static) -> Element {
    let label_style = move || StyleRules {
        font_size: Some(px(13.0)),
        font_weight: Some(FontWeight::SemiBold),
        color: Some(col(if chosen() { theme::TEXT_ON_ACCENT } else { theme::TEXT_STRONG })),
        ..Default::default()
    };
    ui! {
        view(style = move || StyleRules {
            height: Some(px(34.0)),
            padding_left: Some(px(14.0)),
            padding_right: Some(px(14.0)),
            background: Some(col(if chosen() { theme::ACCENT } else { theme::BG_SECONDARY })),
            align_items: Some(AlignItems::Center),
            justify_content: Some(JustifyContent::Center),
            ..rounded(6.0)
        }, test_id = id) {
            text(style = label_style) { label }
        }
        .on_touch(move |ev| {
            if ev.phase == TouchPhase::Ended {
                pick();
            }
            TouchResponse::CONSUMED
        })
    }
}

pub(super) fn share_dialog(
    open: Signal<bool>,
    joined: Signal<Option<(u32, u32)>>,
    muted: Signal<bool>,
    deafened: Signal<bool>,
    camera: Signal<bool>,
    screen_share: Signal<bool>,
    err: Signal<Option<(i64, String)>>,
) -> Element {
    let (h0, f0) = crate::voice_prefs::share_options();
    let height: Signal<u32> = signal(h0);
    let fps: Signal<u32> = signal(f0);

    let heading = |text_: &str| {
        let t = text_.to_string();
        ui! { text(style = StyleRules { font_size: Some(px(12.0)), font_weight: Some(FontWeight::Bold), color: Some(col(theme::TEXT_MUTED)), margin_top: Some(px(14.0)), margin_bottom: Some(px(6.0)), ..Default::default() }) { t } }
    };
    let row_style = || StyleRules { flex_direction: Some(FlexDirection::Row), gap: Some(px(8.0)), ..Default::default() };

    let res_row = ui! {
        view(style = row_style()) {
            { chip("720p".to_string(), "share-res-720", move || height.get() == 720, move || height.set(720)) }
            { chip("1080p".to_string(), "share-res-1080", move || height.get() == 1080, move || height.set(1080)) }
        }
    };
    let fps_row = ui! {
        view(style = row_style()) {
            { chip("15 fps".to_string(), "share-fps-15", move || fps.get() == 15, move || fps.set(15)) }
            { chip("30 fps".to_string(), "share-fps-30", move || fps.get() == 30, move || fps.set(30)) }
            { chip("60 fps".to_string(), "share-fps-60", move || fps.get() == 60, move || fps.set(60)) }
        }
    };

    let cancel = ui! {
        view(style = StyleRules {
            height: Some(px(34.0)), padding_left: Some(px(14.0)), padding_right: Some(px(14.0)),
            align_items: Some(AlignItems::Center), justify_content: Some(JustifyContent::Center), ..rounded(6.0)
        }, test_id = "share-cancel") {
            text(style = StyleRules { font_size: Some(px(13.0)), color: Some(col(theme::TEXT_STRONG)), ..Default::default() }) { "Cancel".to_string() }
        }
        .on_touch(move |ev| {
            if ev.phase == TouchPhase::Ended {
                open.set(false);
            }
            TouchResponse::CONSUMED
        })
    };
    let go = ui! {
        view(style = StyleRules {
            height: Some(px(34.0)), padding_left: Some(px(16.0)), padding_right: Some(px(16.0)),
            background: Some(col(theme::ACCENT)),
            align_items: Some(AlignItems::Center), justify_content: Some(JustifyContent::Center), ..rounded(6.0)
        }, test_id = "share-go-live") {
            text(style = StyleRules { font_size: Some(px(13.0)), font_weight: Some(FontWeight::Bold), color: Some(col(theme::TEXT_ON_ACCENT)), ..Default::default() }) { "Go Live".to_string() }
        }
        .on_touch(move |ev| {
            if ev.phase == TouchPhase::Ended {
                open.set(false);
                let Some((_, ch)) = joined.get() else { return TouchResponse::CONSUMED };
                let cid = ch as i64;
                crate::backend::set_screen_options(height.get(), fps.get());
                runtime_core::spawn_then_in(
                    &crate::app::shell_alive(),
                    crate::backend::set_voice_flags(cid, muted.get(), deafened.get(), camera.get(), true),
                    move |result| match result {
                        Ok(_) => {
                            screen_share.set(true);
                            err.set(None);
                            watch_screen_share(cid, screen_share, muted, deafened, camera);
                        }
                        Err(msg) => err.set(Some((cid, msg))),
                    },
                );
            }
            TouchResponse::CONSUMED
        })
    };

    let open_chk = open;
    let wrap_style = move || StyleRules {
        position: Some(Position::Absolute),
        left: Some(px(0.0)),
        top: Some(px(0.0)),
        width: Some(if open_chk.get() { pct(100.0) } else { px(0.0) }),
        height: Some(if open_chk.get() { pct(100.0) } else { px(0.0) }),
        background: Some(col(theme::OVERLAY)),
        align_items: Some(AlignItems::Center),
        justify_content: Some(JustifyContent::Center),
        overflow: Some(Overflow::Hidden),
        ..Default::default()
    };
    ui! {
        view(style = wrap_style, test_id = "share-dialog") {
            view(style = StyleRules {
                padding_top: Some(px(18.0)), padding_bottom: Some(px(18.0)), padding_left: Some(px(18.0)), padding_right: Some(px(18.0)),
                ..crate::style_helpers::modal_card(340.0)
            }) {
                text(style = StyleRules { font_size: Some(px(18.0)), font_weight: Some(FontWeight::Bold), color: Some(col(theme::TEXT_STRONG)), ..Default::default() }) { "Share your screen".to_string() }
                { heading("RESOLUTION") }
                { res_row }
                { heading("FRAME RATE") }
                { fps_row }
                view(style = StyleRules {
                    flex_direction: Some(FlexDirection::Row), justify_content: Some(JustifyContent::FlexEnd),
                    gap: Some(px(8.0)), margin_top: Some(px(18.0)), ..Default::default()
                }) {
                    { cancel }
                    { go }
                }
            }
        }
    }
}
