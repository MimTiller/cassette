//! Keyboard shortcuts: those that work anywhere in the app, and the page of the
//! settings that lists them with the keys of a message box.

use runtime_core::{component, AppKeyEvent, KeyPhase};

use super::*;
use crate::settings_suite::settings_card;
use crate::styles::{KeyAbout, KeyCap, KeyCapText, KeyCaps, KeyRow, SettingsPage};

/// A shortcut for the whole app: `key` with Ctrl, or a Mac's Command, and with
/// Shift if `shift`.
struct Shortcut {
    about: &'static str,
    shift: bool,
    key: &'static str,
    run: fn(&ShellState),
}

const SHORTCUTS: [Shortcut; 3] = [
    Shortcut { about: "Mute or unmute your microphone", shift: true, key: "M", run: voice_call::toggle_mute },
    Shortcut { about: "Deafen or undeafen yourself", shift: true, key: "D", run: voice_call::toggle_deafen },
    Shortcut { about: "Open User Settings", shift: false, key: ",", run: open_settings },
];

/// What a key does in a message box.
const WRITING: [(&str, &[&str]); 4] = [
    ("Send the message", &["Enter"]),
    ("Start a new line", &["Shift", "Enter"]),
    ("Move through the suggestions", &["\u{2191}", "\u{2193}"]),
    ("Take the marked suggestion", &["Tab"]),
];

/// What a key does while a message is changed.
const CHANGING: [(&str, &[&str]); 2] = [
    ("Save the change", &["Enter"]),
    ("Leave the message as it was", &["Esc"]),
];

impl Shortcut {
    fn is(&self, e: &AppKeyEvent) -> bool {
        e.phase == KeyPhase::Down
            && (e.ctrl || e.meta)
            && !e.alt
            && e.shift == self.shift
            && e.key.eq_ignore_ascii_case(self.key)
    }

    fn keys(&self) -> Vec<&'static str> {
        ["Ctrl"].into_iter().chain(self.shift.then_some("Shift")).chain([self.key]).collect()
    }
}

/// The user's settings, unless a dialog or another page is in front.
fn open_settings(s: &ShellState) {
    if popups::make_way(s) {
        s.open_user_settings();
    }
}

/// Listen for the shortcuts for as long as the app is signed in.
pub(super) fn install(s: &ShellState) {
    let s = s.clone();
    runtime_core::on_key(move |e| {
        let Some(shortcut) = SHORTCUTS.iter().find(|shortcut| shortcut.is(e)) else {
            return KeyOutcome::Default;
        };
        // A held key repeats. That must not press again, nor reach the browser,
        // which has shortcuts of its own.
        if !e.repeat {
            (shortcut.run)(&s);
        }
        KeyOutcome::PreventDefault
    });
}

/// The page "Keybinds" of the user's settings.
#[component]
pub(crate) fn KeybindsPage() -> Element {
    let anywhere = SHORTCUTS
        .iter()
        .map(|shortcut| (shortcut.about, shortcut.keys()))
        .chain([("Close what is in front: a menu, a dialog, the settings", vec!["Esc"])])
        .map(|(about, keys)| ui! { KeyLine(about = about, keys = keys) })
        .collect();
    let lines = |keys: &[(&'static str, &[&'static str])]| {
        keys.iter().map(|(about, keys)| ui! { KeyLine(about = *about, keys = keys.to_vec()) }).collect()
    };
    ui! {
        view(style = SettingsPage()) {
            { settings_card("Anywhere".to_string(), anywhere) }
            { settings_card("In a message box".to_string(), lines(&WRITING)) }
            { settings_card("While you change a message".to_string(), lines(&CHANGING)) }
        }
    }
}

/// What one shortcut does, and its keys.
#[component]
fn KeyLine(#[prop(static)] about: &'static str, #[prop(static)] keys: Vec<&'static str>) -> Element {
    ui! {
        view(style = KeyRow(), test_id = "keybind") {
            text(style = KeyAbout()) { about }
            view(style = KeyCaps()) {
                for key in keys {
                    view(style = KeyCap()) {
                        text(style = KeyCapText()) { key }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{AppKeyEvent, KeyPhase, Shortcut, SHORTCUTS};

    fn hit(e: AppKeyEvent) -> Option<&'static str> {
        SHORTCUTS.iter().find(|shortcut: &&Shortcut| shortcut.is(&e)).map(|shortcut| shortcut.key)
    }

    #[test]
    fn a_shortcut_needs_its_modifiers_and_no_other() {
        let m = AppKeyEvent { ctrl: true, shift: true, ..AppKeyEvent::down("M", "KeyM") };
        assert_eq!(hit(m.clone()), Some("M"));
        assert_eq!(hit(AppKeyEvent { ctrl: false, meta: true, ..m.clone() }), Some("M"));
        assert_eq!(hit(AppKeyEvent { shift: false, ..m.clone() }), None);
        assert_eq!(hit(AppKeyEvent { ctrl: false, ..m.clone() }), None);
        // AltGr is Ctrl and Alt on Windows, and types a letter.
        assert_eq!(hit(AppKeyEvent { alt: true, ..m.clone() }), None);
        // Caps Lock turns the letter around.
        assert_eq!(hit(AppKeyEvent { key: "m".to_string(), ..m }), Some("M"));
    }

    #[test]
    fn letting_go_of_a_shortcut_does_nothing() {
        let d = AppKeyEvent { ctrl: true, shift: true, ..AppKeyEvent::down("D", "KeyD") };
        assert_eq!(hit(d.clone()), Some("D"));
        assert_eq!(hit(AppKeyEvent { phase: KeyPhase::Up, ..d }), None);
    }
}
