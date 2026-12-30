//! `MicCheck`: how loud the microphone has to be to be sent, and a test in which its owner hears it as the others would.
//!
//! The meter shows the microphone after its noise is taken out, which is what the threshold is held against, and the threshold's
//! slider lies right under it on the same scale. Both work on the sound as it is: a move of the slider is heard at once in the test,
//! and by the others in a call.

use std::rc::Rc;

use runtime_core::{
    component, effect, memo, rx, signal, ui, AlignItems, Easing, Element, FlexDirection, FontWeight, JustifyContent, Overflow, Position, Signal,
    StyleRules, Transition,
};

use crate::backend::MicLevel;
use crate::choice::ChoiceList;
use crate::settings_suite::settings_card;
use crate::style_helpers::{col, pct, px, rounded};
use crate::styles::ThresholdSlider;
use crate::switch_row::SwitchRow;
use crate::text_button::{ButtonKind, TextButton};
use crate::theme;
use crate::voice_prefs::{echo_removal, even_volume, gate, gate_db, save_echo_removal, save_even_volume, save_gate, save_sibilants, sibilants, GATE_LEAST, GATE_MOST};

/// How often the meter moves.
const METER_MS: i32 = 50;
/// The slider's thumb stands this far inside its ends, and so does the meter.
const THUMB_PX: f32 = 8.0;

/// What the test is doing.
#[derive(Clone, PartialEq)]
enum Test {
    Off,
    /// The microphone, or the model that cleans it, is on its way.
    Starting,
    On,
    Failed(String),
}

/// A level from 0 to 1 in dB below full scale.
fn in_db(level: f32) -> f32 {
    20.0 * level.max(1.0e-6).log10()
}

/// Where `db` stands on the meter, in percent.
fn place(db: f32) -> f32 {
    let (least, most) = (f32::from(GATE_LEAST), f32::from(GATE_MOST));
    ((db - least) / (most - least)).clamp(0.0, 1.0) * 100.0
}

/// Start the test over, or for the first time. `state` tells how it goes.
fn start(state: Signal<Test>) {
    state.set(Test::Starting);
    let page = runtime_core::ScopeAlive::current();
    runtime_core::spawn_then_in(&page, crate::backend::start_mic_test(), move |answer| {
        // Stopped meanwhile.
        if state.peek() != Test::Starting {
            return;
        }
        state.set(match answer {
            Ok(()) => Test::On,
            Err(why) => Test::Failed(why),
        });
    });
}

fn stop(state: Signal<Test>) {
    crate::backend::stop_mic_test();
    state.set(Test::Off);
}

/// Look at the microphone's level for as long as the page is there.
fn follow(level: Signal<Option<MicLevel>>) {
    runtime_core::after_ms_detached(METER_MS, move || {
        if !level.is_alive() {
            return;
        }
        let now = crate::backend::mic_level();
        if level.peek() != now {
            level.set(now);
        }
        follow(level);
    });
}

/// The card on the Voice & Video page. A test goes on with another way to take out noise (`suppressor`) or another device
/// (`picks`) as soon as one is picked.
#[component]
pub fn MicCheck(#[prop(required)] suppressor: Signal<u32>, #[prop(required)] picks: Signal<u32>) -> Element {
    let state = signal(Test::Off);
    let by_hand = signal(gate().is_some());
    let line = signal(f32::from(gate_db()));
    let level: Signal<Option<MicLevel>> = signal(None);
    follow(level);
    runtime_core::on_scope_drop(crate::backend::stop_mic_test);
    effect!({
        let _ = (suppressor.get(), picks.get());
        runtime_core::untrack(|| {
            if matches!(state.peek(), Test::On | Test::Starting) {
                start(state);
            }
        });
    });

    let set = move |hand: bool, db: f32| {
        by_hand.set(hand);
        line.set(db);
        save_gate(hand, db.round() as i8);
        crate::backend::apply_voice();
    };
    let even = signal(even_volume());
    let echo = signal(echo_removal());
    let toggle_even = move || {
        // Not `peek` after a change: in a press it still says what was.
        let on = !even.peek();
        even.set(on);
        save_even_volume(on);
        crate::backend::apply_voice();
    };
    let sibilant = signal(sibilants());
    let pick_sibilant: Rc<dyn Fn(u32)> = Rc::new(move |how| {
        save_sibilants(how);
        sibilant.set(how);
        crate::backend::apply_voice();
    });
    let toggle_echo = move || {
        let on = !echo.peek();
        echo.set(on);
        save_echo_removal(on);
        if matches!(state.peek(), Test::On | Test::Starting) {
            start(state);
        }
        // Done also when this page is closed meanwhile.
        runtime_core::spawn_then_in(&crate::app::shell_alive(), crate::backend::reopen_mic(), |()| {});
    };
    let busy = memo(move || matches!(state.get(), Test::Starting | Test::On));
    let heard = memo(move || level.get().is_some_and(|mic| !mic.gated));
    let distorted = memo(move || level.get().is_some_and(|mic| mic.distorted));
    let says = move || match state.get() {
        Test::Starting => "Starting your microphone…".to_string(),
        Test::Failed(why) => format!("The test did not start: {why}"),
        Test::On if echo.get() => "Say something: you hear yourself as the others would, but cut up: echo removal takes your own voice for an echo here. With headphones on, turn it off below."
            .to_string(),
        Test::On => "Say something: you hear yourself as the others would. Nobody else does, in a call too. Headphones keep it from echoing."
            .to_string(),
        Test::Off => "Hear your microphone as the others would, and find the right place for the line below.".to_string(),
    };
    let fill = move || StyleRules {
        position: Some(Position::Absolute),
        left: Some(px(0.0)),
        top: Some(px(0.0)),
        height: Some(pct(100.0)),
        width: Some(pct(level.get().map_or(0.0, |mic| place(in_db(mic.level))))),
        background: Some(col(if heard.get() { theme::SUCCESS } else { theme::WARNING })),
        width_transition: Some(Transition::new(METER_MS as u32, Easing::Linear)),
        ..rounded(5.0)
    };
    let mark = move || StyleRules {
        position: Some(Position::Absolute),
        left: Some(pct(place(line.get()))),
        top: Some(px(0.0)),
        width: Some(px(2.0)),
        height: Some(pct(100.0)),
        margin_left: Some(px(-1.0)),
        background: Some(col(theme::TEXT_STRONG)),
        ..Default::default()
    };
    let note = || StyleRules { font_size: Some(px(12.0)), color: Some(col(theme::TEXT_MUTED)), ..Default::default() };
    let card = ui! {
        view(style = StyleRules { flex_direction: Some(FlexDirection::Column), gap: Some(px(16.0)), ..Default::default() }) {
            view(style = StyleRules { flex_direction: Some(FlexDirection::Row), align_items: Some(AlignItems::Center), gap: Some(px(16.0)), ..Default::default() }) {
                TextButton(
                    test_id = "mic-test",
                    label = rx!(if busy.get() { "Stop Testing" } else { "Let's Check" }.to_string()),
                    kind = ButtonKind::Primary,
                    on_press = move || if busy.peek() { stop(state) } else { start(state) },
                )
                text(style = StyleRules { flex_shrink: Some(crate::avatar_chip::grow(1.0)), ..note() }, test_id = "mic-test-says") { says }
            }
            view(style = StyleRules { flex_direction: Some(FlexDirection::Column), gap: Some(px(8.0)), ..Default::default() }) {
                view(style = StyleRules {
                    position: Some(Position::Relative),
                    height: Some(px(10.0)),
                    margin_left: Some(px(THUMB_PX)),
                    margin_right: Some(px(THUMB_PX)),
                    overflow: Some(Overflow::Hidden),
                    background: Some(theme::well()),
                    ..rounded(5.0)
                }, test_id = "mic-meter") {
                    view(style = fill) {}
                    if by_hand.get() {
                        view(style = mark) {}
                    }
                }
                if distorted.get() {
                    text(style = StyleRules { font_size: Some(px(13.0)), color: Some(col(theme::WARNING)), ..Default::default() }, test_id = "mic-distorted") {
                        "Your microphone is too loud and distorts. Turn it down in your computer's sound settings: here it can only be made quieter, not clearer."
                    }
                }
                if by_hand.get() {
                    slider(
                        value = line,
                        min = f32::from(GATE_LEAST),
                        max = f32::from(GATE_MOST),
                        step = 1.0,
                        on_change = move |db: f32| set(true, db),
                        style = ThresholdSlider(),
                        test_id = "mic-threshold",
                    ) {}
                    view(style = StyleRules { flex_direction: Some(FlexDirection::Row), justify_content: Some(JustifyContent::SpaceBetween), ..Default::default() }) {
                        text(style = note()) { "Anything left of the line is not sent." }
                        text(style = note(), test_id = "mic-threshold-db") { move || format!("{:.0} dB", line.get()) }
                    }
                }
            }
            SwitchRow(
                test_id = "mic-auto",
                label = "Automatically determine input sensitivity",
                about = "Turn this off to set yourself how loud your microphone has to be before others hear it.",
                on = rx!(!by_hand.get()),
                on_press = move || set(!by_hand.peek(), line.peek()),
            )
            SwitchRow(
                test_id = "mic-echo",
                label = "Remove echo",
                about = "Keep this on with speakers, or others hear themselves. Turn it off with headphones: your voice gets through whole, also in the test above and with two accounts on one computer.",
                on = echo,
                on_press = toggle_echo,
            )
            SwitchRow(
                test_id = "mic-even",
                label = "Even out my volume",
                about = "Slowly turns a quiet microphone up and a loud one down, so that everybody is about as loud.",
                on = even,
                on_press = toggle_even,
            )
            view(style = StyleRules { flex_direction: Some(FlexDirection::Column), gap: Some(px(8.0)), ..Default::default() }, test_id = "mic-sibilants") {
                text(style = StyleRules { font_size: Some(px(15.0)), font_weight: Some(FontWeight::SemiBold), color: Some(col(theme::TEXT_STRONG)), ..Default::default() }) {
                    "Sharp S and T sounds"
                }
                ChoiceList(options = vec![("Leave as they are", 0), ("Softer (recommended)", 1), ("Softest", 2)], picked = sibilant, on_pick = pick_sibilant)
            }
        }
    };
    settings_card("Input sensitivity and microphone test".to_string(), vec![card])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_meter_and_the_slider_have_one_scale() {
        assert_eq!((place(-80.0), place(-40.0), place(0.0)), (0.0, 50.0, 100.0));
        assert_eq!((place(-200.0), place(6.0)), (0.0, 100.0));
        assert!((in_db(1.0)).abs() < 1.0e-6);
        assert!((in_db(0.1) + 20.0).abs() < 1.0e-4);
        assert!(in_db(0.0) < -80.0, "silence is off the meter");
    }
}
