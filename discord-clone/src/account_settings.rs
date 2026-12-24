//! The page "My Account" of the settings: who is signed in, their username and
//! password, the people they blocked, and their sessions on other devices.

use runtime_core::{component, memo, signal, switch, ui, untrack, Element, Signal};

use crate::avatar_chip::avatar_chip;
use crate::blocks::BlockedUser;
use crate::confirm::Question;
use crate::dialog::DialogField;
use crate::form::{Form, FormFoot};
use crate::icon_button::Press;
use crate::mentions::my_username;
use crate::settings_suite::{open_section, settings_card, SECTION_PROFILE};
use crate::styles::{
    AccountCard, AccountHandle, AccountName, AccountNames, BlockedLine, BlockedName, DialogText, FormFootBox,
    FormNote, SettingsPage,
};
use crate::text_button::{ButtonKind, ButtonSize, TextButton};
use crate::theme;

const FACE_PX: f32 = 72.0;
const BLOCKED_FACE_PX: f32 = 32.0;

/// `section` is the page of the settings that shows, and `on_logout` leads to
/// the login page.
#[component]
pub(crate) fn AccountSettings(
    #[prop(required)] section: Signal<usize>,
    #[prop(required)] blocked: Signal<Vec<BlockedUser>>,
    #[prop(required)] live_rev: Signal<u32>,
    #[prop(static)] on_logout: Press,
) -> Element {
    ui! {
        view(style = SettingsPage()) {
            SignedIn(section = section)
            UsernameForm()
            PasswordForm()
            BlockedPeople(blocked = blocked, live_rev = live_rev)
            Sessions(on_logout = on_logout)
        }
    }
}

/// Who is signed in, and the way to what others see of them.
#[component]
fn SignedIn(#[prop(required)] section: Signal<usize>) -> Element {
    let face = switch(my_username, |username| avatar_chip(username, theme::ACCENT, FACE_PX));
    ui! {
        view(style = AccountCard(), test_id = "account-profile-card") {
            face
            view(style = AccountNames()) {
                text(style = AccountName()) { || crate::auth::shown_name(&my_username()) }
                text(style = AccountHandle()) { || format!("@{}", my_username()) }
            }
            TextButton(
                test_id = "account-edit-profile",
                label = "Edit Profile",
                on_press = move || open_section(section, SECTION_PROFILE),
            )
        }
    }
}

#[component]
fn UsernameForm() -> Element {
    let form = Form::new();
    let username = signal(untrack(my_username));
    let changed = memo(move || username.with(|typed| !typed.trim().is_empty() && typed.trim() != my_username()));
    let save = Press::from(move || {
        if changed.get() {
            let typed = username.get();
            let wanted = typed.trim().to_string();
            let sent = async move { crate::auth::rename_handle(&wanted).await };
            form.send(sent, "Username changed", move |stored| {
                // What was typed since then is the next change.
                if username.get() == typed {
                    username.set(stored);
                }
            });
        }
    });
    let field = ui! {
        DialogField(
            test_id = "settings-name-input",
            label = "Username",
            value = username,
            placeholder = "Username",
            takes_caret = false,
            on_submit = save.clone(),
        )
    };
    let foot = ui! {
        FormFoot(
            test_id = "settings-name-save",
            form = form,
            hint = "2 to 32 letters, numbers, dots and underscores.",
            label = "Save Username",
            ready = changed,
            on_press = save,
        )
    };
    settings_card(String::new(), vec![field, foot])
}

#[component]
fn PasswordForm() -> Element {
    let form = Form::new();
    let (current, new, again) = (signal(String::new()), signal(String::new()), signal(String::new()));
    let all = [current, new, again];
    let ready = memo(move || all.iter().all(|typed| typed.with(|typed| !typed.is_empty())));
    let save = Press::from(move || {
        if !ready.get() {
            return;
        }
        let (current, new) = (current.get(), new.get());
        if new != again.get() {
            form.error.set("The new passwords don't match.".to_string());
            return;
        }
        let sent = async move { crate::identity::apply_password_change(&current, &new).await };
        form.send(sent, "Password changed", move |_| all.iter().for_each(|typed| typed.set(String::new())));
    });
    let field = |test_id: &'static str, label: &'static str, value: Signal<String>| {
        let save = save.clone();
        ui! {
            DialogField(
                test_id = test_id,
                label = label,
                value = value,
                secure = true,
                takes_caret = false,
                on_submit = save,
            )
        }
    };
    let fields = [
        field("settings-pw-current", "Current password", current),
        field("settings-pw-new", "New password", new),
        field("settings-pw-again", "New password again", again),
    ];
    let foot = ui! {
        FormFoot(
            test_id = "settings-pw-save",
            form = form,
            hint = "A new password logs you out on your other devices.",
            label = "Update Password",
            ready = ready,
            on_press = save,
        )
    };
    settings_card(String::new(), fields.into_iter().chain([foot]).collect())
}

#[component]
fn BlockedPeople(#[prop(required)] blocked: Signal<Vec<BlockedUser>>, #[prop(required)] live_rev: Signal<u32>) -> Element {
    let nobody = memo(move || blocked.with(|people| people.is_empty()));
    let list = ui! {
        if nobody.get() {
            text(style = DialogText()) { "You haven't blocked anyone." }
        } else {
            view {
                for person in blocked, key = person.user_id {{
                    let BlockedUser { user_id, username, .. } = person;
                    let face = avatar_chip(&username, theme::ACCENT, BLOCKED_FACE_PX);
                    ui! {
                        view(style = BlockedLine()) {
                            face
                            text(style = BlockedName()) {
                                move || {
                                    crate::mentions::people_revision();
                                    crate::auth::shown_name(&username)
                                }
                            }
                            TextButton(
                                test_id = "account-unblock",
                                label = "Unblock",
                                kind = ButtonKind::Secondary,
                                size = ButtonSize::Small,
                                on_press = move || crate::blocks::set_blocked(user_id, false, blocked, live_rev, || {}),
                            )
                        }
                    }
                }}
            }
        }
    };
    settings_card("Blocked users".to_string(), vec![list])
}

#[component]
fn Sessions(#[prop(static)] on_logout: Press) -> Element {
    let ask = move || {
        let on_logout = on_logout.clone();
        let sure = "This logs you out everywhere, on this device too.".to_string();
        let title = "Log Out of All Devices";
        let question = Question::new(title, "Logging out…", sure, crate::identity::sign_out_everywhere);
        crate::confirm::ask(question.then(move || on_logout.run()));
    };
    let foot = ui! {
        view(style = FormFootBox()) {
            text(style = FormNote()) { "Lost a device, or logged in somewhere you shouldn't have?" }
            TextButton(
                test_id = "logout-everywhere",
                label = "Log Out of All Devices",
                kind = ButtonKind::DestructiveConfirm,
                on_press = ask,
            )
        }
    };
    settings_card("Sessions".to_string(), vec![foot])
}
