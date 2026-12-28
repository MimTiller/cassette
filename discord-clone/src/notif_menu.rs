//! The notification settings dialog for one server or channel: mute it for
//! a while (or until turned back on), and pick what notifies — all
//! messages, only @mentions, nothing, or the default. Opened from the
//! server menu and a channel's menu.

use std::cell::Cell;

use discord_server::notification_settings::{Level, NotificationSetting, Scope, MUTED_UNTIL_TURNED_OFF};
use runtime_core::{component, memo, rx, signal, ui, Element, Signal};

use crate::choice::ChoiceLine;
use crate::dialog::{Dialog, DialogPart, DialogSize};
use crate::pick_row::PickRow;
use crate::styles::{ChoiceLineName, ChoiceLines, DialogAbout, DialogList, DialogRow, OptionList};
use crate::text_button::{ButtonKind, ButtonSize, TextButton};

/// What the dialog is open for: the scope, its id and a display name.
type Target = Option<(Scope, i64, String)>;

thread_local! {
    static OPEN: Cell<Option<Signal<Target>>> = const { Cell::new(None) };
}

/// Set up the dialog's state (once, from `app_shell`).
pub(crate) fn install() {
    OPEN.with(|o| o.set(Some(signal(None))));
}

/// The open/closed signal, for Escape (see `app::popups`).
pub(crate) fn open_signal() -> Signal<Target> {
    OPEN.with(|o| o.get()).expect("notif_menu::install runs in app_shell")
}

/// Open the dialog for a server or channel.
pub(crate) fn open_for(scope: Scope, id: i64, name: String) {
    open_signal().set(Some((scope, id, name)));
}

const MUTES: [(&str, i64, &str); 5] = [
    ("For 15 minutes", 15 * 60_000, "notif-mute-15m"),
    ("For 1 hour", 60 * 60_000, "notif-mute-1h"),
    ("For 8 hours", 8 * 60 * 60_000, "notif-mute-8h"),
    ("For 24 hours", 24 * 60 * 60_000, "notif-mute-24h"),
    ("Until I turn it back on", 0, "notif-mute-forever"),
];

/// "Muted for 37 more minutes" and the like.
fn mute_note(until: i64) -> String {
    if until == MUTED_UNTIL_TURNED_OFF {
        return "Muted until you turn it back on".to_string();
    }
    let mins = ((until - runtime_shared::time::epoch_millis()) / 60_000).max(1);
    if mins < 90 {
        format!("Muted for {mins} more minute{}", if mins == 1 { "" } else { "s" })
    } else {
        format!("Muted for about {} more hours", (mins + 30) / 60)
    }
}

/// The settings of `id`: mute it for a while, and what notifies.
#[component]
fn Choices(#[prop(required)] scope: Scope, #[prop(required)] id: i64) -> Element {
    let current = memo(move || crate::notif_prefs::get(scope, id));
    let muted = memo(move || crate::notif_prefs::muted(scope, id));
    let mute_until = move |until: Option<i64>| {
        crate::notif_prefs::set(NotificationSetting { muted_until: until, ..current.get() });
    };
    let (mute_heading, default_label) = match scope {
        Scope::Server => ("Mute server", "Use my default (User Settings)"),
        Scope::Channel => ("Mute channel", "Use the server's setting"),
    };
    let levels = [
        ("All messages", Some(Level::All), "notif-level-all"),
        ("Only @mentions", Some(Level::Mentions), "notif-level-mentions"),
        ("Nothing", Some(Level::Nothing), "notif-level-nothing"),
        (default_label, None, "notif-level-default"),
    ];
    ui! {
        view(style = DialogList()) {
            DialogPart(label = mute_heading) {
                if muted.get() {
                    view(style = DialogRow()) {
                        text(style = DialogAbout()) {
                            move || mute_note(current.get().muted_until.unwrap_or(MUTED_UNTIL_TURNED_OFF))
                        }
                        TextButton(
                            test_id = "notif-unmute",
                            label = "Unmute",
                            kind = ButtonKind::Secondary,
                            size = ButtonSize::Small,
                            on_press = move || mute_until(None),
                        )
                    }
                } else {
                    view(style = OptionList()) {
                        for mute in MUTES, key = mute.2 {
                            PickRow(
                                test_id = mute.2,
                                on_press = move || mute_until(Some(if mute.1 == 0 {
                                    MUTED_UNTIL_TURNED_OFF
                                } else {
                                    runtime_shared::time::epoch_millis() + mute.1
                                })),
                            ) {
                                text(style = ChoiceLineName()) { mute.0 }
                            }
                        }
                    }
                }
            }
            DialogPart(label = "Notify me about") {
                view(style = ChoiceLines()) {
                    for level in levels, key = level.2 {
                        ChoiceLine(
                            test_id = level.2,
                            label = level.0,
                            chosen = rx!(current.get().level == level.1),
                            on_press = move || crate::notif_prefs::set(NotificationSetting { level: level.1, ..current.get() }),
                        )
                    }
                }
            }
        }
    }
}

/// The dialog, in the page while it is open for a server or a channel.
pub(crate) fn dialog() -> Element {
    let open = open_signal();
    ui! {
        match open.get() {
            None => {},
            Some((scope, id, name)) => {{
                let (scope, id) = (*scope, *id);
                let place = match scope {
                    Scope::Server => name.clone(),
                    Scope::Channel => format!("#{name}"),
                };
                ui! {
                    Dialog(
                        test_id = "notif-menu",
                        title = "Notification Settings",
                        about = place,
                        size = DialogSize::Narrow,
                        on_close = move || open.set(None),
                    ) {
                        Choices(scope = scope, id = id)
                    }
                }
            }},
        }
    }
}
