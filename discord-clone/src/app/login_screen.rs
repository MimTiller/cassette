//! The sign-in / sign-up screen.
//! `use super::*` keeps app.rs's imports and shared colors/helpers in scope.

use crate::theme;
use super::*;

/// Which form the login card shows.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    LogIn,
    SignUp,
    /// Opened from a password reset link (`/?reset=<token>`), or from the
    /// Forgot screen once a code has been emailed.
    Reset,
    /// The emailed-code step, idea-chat only: after a sign-up or an
    /// unverified sign-in the server sent a code, so the form asks for it.
    VerifyEmail,
    /// "Forgot your password?": asks for the address and emails it a
    /// reset code, then moves to the reset form.
    Forgot,
}

/// A rough "looks like an email address" check for the reset form: exactly
/// one '@' with text on both sides, and a dot inside a domain that has
/// characters on both sides of it. No whitespace anywhere. It only guards
/// the call — the server is the real judge of what it will mail.
fn looks_like_email(value: &str) -> bool {
    if value.is_empty() || value.chars().any(char::is_whitespace) {
        return false;
    }
    let parts: Vec<&str> = value.split('@').collect();
    if parts.len() != 2 {
        return false;
    }
    let (local, domain) = (parts[0], parts[1]);
    if local.is_empty() || domain.is_empty() {
        return false;
    }
    match domain.find('.') {
        // A dot with text on both sides of it: "a@b.c" passes, "a@b." and
        // "a@.c" and "a@bc" (no dot) do not.
        Some(dot) => dot > 0 && dot + 1 < domain.len(),
        None => false,
    }
}

/// Decoration for the login canvas: a cassette-motif outline (a rounded
/// shell with two reel circles) drawn from theme roles only, absolutely
/// positioned at an offset from the canvas centre.
fn cassette_motif(x: f32, y: f32) -> Element {
    ui! {
        view(style = StyleRules {
            position: Some(Position::Absolute),
            left: Some(pct(50.0)),
            top: Some(pct(50.0)),
            margin_left: Some(px(x)),
            margin_top: Some(px(y)),
            opacity: Some(Tokenized::Literal(0.5)),
            border_top_width: Some(border_width(2.0)),
            border_right_width: Some(border_width(2.0)),
            border_bottom_width: Some(border_width(2.0)),
            border_left_width: Some(border_width(2.0)),
            border_top_color: Some(col(theme::DIVIDER)),
            border_right_color: Some(col(theme::DIVIDER)),
            border_bottom_color: Some(col(theme::DIVIDER)),
            border_left_color: Some(col(theme::DIVIDER)),
            flex_direction: Some(FlexDirection::Row),
            align_items: Some(AlignItems::Center),
            justify_content: Some(JustifyContent::Center),
            gap: Some(px(34.0)),
            padding_left: Some(px(18.0)),
            padding_right: Some(px(18.0)),
            ..rounded(14.0)
        }) {
            view(style = StyleRules {
                width: Some(px(44.0)),
                height: Some(px(44.0)),
                border_top_width: Some(border_width(2.0)),
                border_right_width: Some(border_width(2.0)),
                border_bottom_width: Some(border_width(2.0)),
                border_left_width: Some(border_width(2.0)),
                border_top_color: Some(col(theme::DIVIDER)),
                border_right_color: Some(col(theme::DIVIDER)),
                border_bottom_color: Some(col(theme::DIVIDER)),
                border_left_color: Some(col(theme::DIVIDER)),
                ..rounded(22.0)
            }) {}
            view(style = StyleRules {
                width: Some(px(44.0)),
                height: Some(px(44.0)),
                border_top_width: Some(border_width(2.0)),
                border_right_width: Some(border_width(2.0)),
                border_bottom_width: Some(border_width(2.0)),
                border_left_width: Some(border_width(2.0)),
                border_top_color: Some(col(theme::DIVIDER)),
                border_right_color: Some(col(theme::DIVIDER)),
                border_bottom_color: Some(col(theme::DIVIDER)),
                border_left_color: Some(col(theme::DIVIDER)),
                ..rounded(22.0)
            }) {}
        }
    }
}

/// The login card's brand lockup: the cassette mark from `icons/` beside the
/// RWND wordmark.
fn login_lockup() -> Element {
    ui! {
        view(style = StyleRules {
            flex_direction: Some(FlexDirection::Row),
            align_items: Some(AlignItems::Center),
            gap: Some(px(10.0)),
            justify_content: Some(JustifyContent::Center),
            ..Default::default()
        }) {
            image(
                src = crate::app_icon::AppIcon::Sunset.data_url(),
                alt = "RWND logo: a cassette tape with an orange label",
                style = StyleRules {
                    width: Some(px(44.0)),
                    height: Some(px(44.0)),
                    object_fit: Some(ObjectFit::Contain),
                    ..Default::default()
                },
            )
            text(style = StyleRules {
                font_size: Some(px(26.0)),
                font_weight: Some(FontWeight::Bold),
                letter_spacing: Some(Tokenized::Literal(2.0)),
                color: Some(col(TEXT)),
                ..Default::default()
            }) { "RWND".to_string() }
        }
    }
}

/// The login screen, shown while `authed` is false. One card with two tabs,
/// "Log In" and "Sign Up". Sign-up has its own heading, a confirm-password
/// field, a username hint and a green submit button, so the two forms don't
/// look alike. A reset link shows a third form, without tabs, for choosing a
/// new password. On success `authed` flips and this screen unmounts; its
/// state is local and dies with it.
pub(super) fn login_screen(authed: Signal<bool>, busy: Signal<bool>) -> Element {
    let username: Signal<String> = signal(String::new());
    let password: Signal<String> = signal(String::new());
    let confirm: Signal<String> = signal(String::new());
    let error: Signal<String> = signal(String::new());
    // A green message above the form, e.g. after a password reset.
    let notice: Signal<String> = signal(String::new());
    let reset_token: Signal<String> = signal(crate::auth::reset_token_in_url().unwrap_or_default());
    // The emailed link the page was opened from: `/verify?email=…&code=…`
    // seeds the code step and `/reset?email=…&code=…` seeds the reset form.
    // Read once, here in the body (which runs when the screen mounts): the
    // address bar is cleared right after, so nothing can pick the link up
    // twice and a reload lands on the normal screen.
    let email_link = crate::auth::email_link_in_url();
    // Whether the reset form works with an emailed CODE (shows and submits a
    // code field) rather than the legacy `?reset=<token>` opaque token. True
    // when the page opened from a `/reset?email=…&code=…` link, and set when
    // the Forgot screen emails a code and moves here.
    let reset_is_code = signal(matches!(email_link, Some(crate::auth::EmailLink::Reset { .. })));
    // Idea-chat accounts are keyed by an email; the email the current
    // flow's code was sent to, kept while on the VerifyEmail screen. A
    // seeded link fills both fields.
    let (email, code): (Signal<String>, Signal<String>) = match &email_link {
        Some(crate::auth::EmailLink::Verify { email, code }) | Some(crate::auth::EmailLink::Reset { email, code }) => (
            signal(email.clone()),
            signal(code.clone()),
        ),
        None => (signal(String::new()), signal(String::new())),
    };
    let screen: Signal<Screen> = signal(match &email_link {
        Some(crate::auth::EmailLink::Verify { .. }) => Screen::VerifyEmail,
        Some(crate::auth::EmailLink::Reset { .. }) => Screen::Reset,
        None if !reset_token.get().is_empty() => Screen::Reset,
        None => Screen::LogIn,
    });
    // Consume the link: the address goes back to `/` so a reload shows the
    // normal screen. Nothing is submitted — an email scanner opening the link
    // must not spend the code, so the person taps Verify or Reset.
    if email_link.is_some() {
        crate::auth::clear_email_link_from_url();
    }
    // A persisted session that was just dropped as stale leaves a one-shot
    // note; show it instead of a blank form.
    if let Some(note) = SESSION_NOTE
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .take()
    {
        error.set(note);
    }

    let card_style = StyleRules {
        width: Some(px(crate::app::mobile::fit_width(480.0))),
        padding_top: Some(px(32.0)),
        padding_bottom: Some(px(36.0)),
        padding_left: Some(px(36.0)),
        padding_right: Some(px(36.0)),
        background: Some(col(theme::BG_SECONDARY)),
        border_top_width: Some(border_width(1.0)),
        border_right_width: Some(border_width(1.0)),
        border_bottom_width: Some(border_width(1.0)),
        border_left_width: Some(border_width(1.0)),
        border_top_color: Some(col(BORDER)),
        border_right_color: Some(col(BORDER)),
        border_bottom_color: Some(col(BORDER)),
        border_left_color: Some(col(BORDER)),
        shadow: Some(runtime_core::Shadow { x: 0.0, y: 8.0, blur: 16.0, color: col(theme::SHADOW) }),
        flex_direction: Some(FlexDirection::Column),
        align_items: Some(AlignItems::Center),
        ..rounded(12.0)
    };
    let heading_style = StyleRules {
        margin_top: Some(px(24.0)),
        font_size: Some(px(22.0)),
        font_weight: Some(FontWeight::Bold),
        color: Some(col(TEXT)),
        text_align: Some(TextAlign::Center),
        ..Default::default()
    };
    let sub_style = StyleRules {
        margin_top: Some(px(4.0)),
        margin_bottom: Some(px(12.0)),
        font_size: Some(px(14.0)),
        color: Some(col(TEXT_MUTED)),
        text_align: Some(TextAlign::Center),
        ..Default::default()
    };
    let label_style = StyleRules {
        align_self: Some(AlignSelf::Stretch),
        margin_top: Some(px(12.0)),
        margin_bottom: Some(px(6.0)),
        font_size: Some(px(11.0)),
        font_weight: Some(FontWeight::SemiBold),
        color: Some(col(TEXT_MUTED)),
        text_transform: Some(TextTransform::Uppercase),
        ..Default::default()
    };
    let hint_style = StyleRules {
        margin_top: Some(px(6.0)),
        font_size: Some(px(12.0)),
        color: Some(col(theme::TEXT_FAINT)),
        ..Default::default()
    };
    let field_style = StyleRules {
        align_self: Some(AlignSelf::Stretch),
        ..crate::style_helpers::text_field_style()
    };
    let submit_style = StyleRules {
        align_self: Some(AlignSelf::Stretch),
        margin_top: Some(px(20.0)),
        ..Default::default()
    };

    // Server calls finish in callbacks anchored to this screen, so a reply
    // that lands after it unmounted is dropped instead of writing freed
    // signals. (The handlers' own `busy` write rebuilds the form, so the
    // handler's node is the wrong anchor.)
    let alive = runtime_core::ScopeAlive::current();

    // Log in: validate, call the server, and flip `authed` on success. The
    // session id and token are recorded by `crate::auth`.
    let do_login = {
        // `authed` and `busy` live at the app root, and flipping `authed`
        // unmounts this screen, dropping its own scope: anchor the call to
        // the root so the callback (and its `busy` reset) still runs.
        let root = crate::app::root_alive();
        let authed = authed.clone();
        let busy = busy.clone();
        let screen = screen.clone();
        let email = email.clone();
        let code = code.clone();
        move || {
            let pw = password.get();
            let who = email.get();
            if who.trim().is_empty() || pw.trim().is_empty() {
                error.set("Email and password are required.".to_string());
                return;
            }
            // Enter can submit while a request is in flight; the button can't.
            if busy.get() {
                return;
            }
            error.set(String::new());
            notice.set(String::new());
            busy.set(true);
            runtime_core::spawn_then_in(&root, async move { crate::identity::sign_in_email(&who, &pw).await }, move |result| {
                match result {
                    // The server's "unverified" refusal sent a fresh
                    // code: move the form to the code step for it.
                    Ok(false) => {
                        screen.set(Screen::VerifyEmail);
                        password.set(String::new());
                        confirm.set(String::new());
                        code.set(String::new());
                        notice.set("We sent a new code to your email. Enter it to finish signing in.".to_string());
                    }
                    Ok(true) => authed.set(true),
                    Err(message) => error.set(message),
                }
                busy.set(false);
            });
        }
    };
    // Sign up: the same checks plus a matching confirmation, then
    // `auth::signup`, which creates the account and logs it in.
    let do_signup = {
        let root = crate::app::root_alive();
        let busy = busy.clone();
        let screen = screen.clone();
        let email = email.clone();
        let code = code.clone();
        move || {
            let name = username.get();
            let pw = password.get();
            let who = email.get();
            if who.trim().is_empty() || pw.trim().is_empty() {
                error.set("Pick an email and a password.".to_string());
                return;
            }
            if pw != confirm.get() {
                error.set("The passwords don't match.".to_string());
                return;
            }
            if busy.get() {
                return;
            }
            error.set(String::new());
            busy.set(true);
            // The username doubles as the handle and the display name.
            runtime_core::spawn_then_in(&root, async move { crate::identity::sign_up_email(&who, &pw, &name, &name).await }, move |result| {
                match result {
                    // The account exists but waits on its code: the
                    // answer is the email the code went to.
                    Ok(_) => {
                        screen.set(Screen::VerifyEmail);
                        password.set(String::new());
                        confirm.set(String::new());
                        code.set(String::new());
                        notice.set("Check your email: we sent a code that works for fifteen minutes.".to_string());
                    }
                    Err(message) => error.set(message),
                }
                busy.set(false);
            });
        }
    };
    // VerifyEmail (idea-chat only): confirm the emailed code, which signs
    // the account in as a normal login does.
    let do_verify = {
        let root = crate::app::root_alive();
        let authed = authed.clone();
        let busy = busy.clone();
        move || {
            let who = email.get();
            let digits = code.get();
            if who.trim().is_empty() || digits.trim().is_empty() {
                error.set("The email and the code are both needed.".to_string());
                return;
            }
            if busy.get() {
                return;
            }
            error.set(String::new());
            busy.set(true);
            runtime_core::spawn_then_in(&root, async move { crate::identity::verify_email(&who, &digits).await }, move |result| {
                match result {
                    Ok(_) => authed.set(true),
                    Err(message) => error.set(message),
                }
                busy.set(false);
            });
        }
    };
    // A "Resend code" link for the code step: the call is fire-and-forget —
    // its only visible effect is the green note under the fields.
    let do_resend = {
        let root = crate::app::root_alive();
        let busy = busy.clone();
        let email = email.clone();
        move || {
            if busy.get() {
                return;
            }
            error.set(String::new());
            notice.set(String::new());
            busy.set(true);
            runtime_core::spawn_then_in(&root, async move { crate::identity::resend_code(&email.get()).await }, move |result| {
                match result {
                    Ok(_) => notice.set("A new code was sent to your email.".to_string()),
                    Err(message) => error.set(message),
                }
                busy.set(false);
            });
        }
    };
    // The address the Forgot form asks about: seeded from the login form's
    // field when it holds an address, otherwise empty, and kept while the
    // person moves between the two forms.
    let forgot_email: Signal<String> = signal(String::new());
    // Forgot: email the address a reset code, then move to the reset form
    // (the same one the emailed link opens, now code-based) with a note that
    // never says whether the address has an account. The address is the one
    // the Forgot form shows (its own field, seeded from the login form's),
    // and it is copied into the shared `email` signal on success so the reset
    // form — which is bound to that signal — keeps showing it. The server
    // throttles resends to one per minute and swallows them silently inside
    // the window.
    let do_forgot = {
        let root = crate::app::root_alive();
        let busy = busy.clone();
        let email = email.clone();
        let forgot_email = forgot_email.clone();
        let code = code.clone();
        let reset_is_code = reset_is_code.clone();
        move || {
            let who = forgot_email.get().trim().to_string();
            if !looks_like_email(&who) {
                error.set("That doesn't look like an email address.".to_string());
                return;
            }
            if busy.get() {
                return;
            }
            error.set(String::new());
            notice.set(String::new());
            busy.set(true);
            runtime_core::spawn_then_in(&root, async move { crate::identity::request_password_reset(&who).await }, move |result| {
                match result {
                    Ok(()) => {
                        // The reset form the emailed link opens: same fields,
                        // now driven by a code the server just sent. Carry the
                        // address over so that form keeps showing it.
                        email.set(forgot_email.get().clone());
                        code.set(String::new());
                        reset_is_code.set(true);
                        screen.set(Screen::Reset);
                        notice.set("If that address has an account, we have emailed it a 6-digit code. It works for 15 minutes.".to_string());
                    }
                    Err(message) => error.set(message),
                }
                busy.set(false);
            });
        }
    };
    // "Send a new code" on the code-based reset form: email the address a
    // fresh reset code. The server throttles resends to one per minute and
    // swallows them silently inside the window, so success only says the
    // call went through — the notice never says whether an account exists.
    let do_reset_resend = {
        let root = crate::app::root_alive();
        let busy = busy.clone();
        let email = email.clone();
        move || {
            if busy.get() {
                return;
            }
            error.set(String::new());
            notice.set(String::new());
            busy.set(true);
            runtime_core::spawn_then_in(&root, async move { crate::identity::request_password_reset(&email.get()).await }, move |result| {
                match result {
                    Ok(()) => notice.set("Check your email for a new code.".to_string()),
                    Err(message) => error.set(message),
                }
                busy.set(false);
            });
        }
    };
    // Reset: set the new password, then show the log-in form with the
    // username filled in. Two links get here: the legacy `?reset=<token>`
    // one carries an opaque token, and an emailed `/reset?email=…&code=…`
    // carries the account's address and the code it proved.
    let do_reset = {
        let alive = alive.clone();
        let busy = busy.clone();
        let email = email.clone();
        let code = code.clone();
        let reset_is_code = reset_is_code.clone();
        move || {
            let by_code = reset_is_code.get();
            let pw = password.get();
            if pw.trim().is_empty() {
                error.set("Pick a new password.".to_string());
                return;
            }
            if by_code && (email.get().trim().is_empty() || code.get().trim().is_empty()) {
                error.set("The email and the code are both needed.".to_string());
                return;
            }
            if pw != confirm.get() {
                error.set("The passwords don't match.".to_string());
                return;
            }
            if busy.get() {
                return;
            }
            error.set(String::new());
            busy.set(true);
            let token = reset_token.get();
            let who = email.get();
            let digits = code.get();
            runtime_core::spawn_then_in(&alive, async move {
                if by_code {
                    crate::identity::apply_reset_password_with_code(&who, &digits, &pw).await
                } else {
                    crate::identity::apply_reset_password(&token, &pw).await
                }
            }, move |result| {
                match result {
                    Ok(name) => {
                        crate::auth::clear_reset_token_from_url();
                        reset_token.set(String::new());
                        username.set(name);
                        password.set(String::new());
                        confirm.set(String::new());
                        notice.set("Password changed. Log in with your new password.".to_string());
                        screen.set(Screen::LogIn);
                    }
                    Err(message) => error.set(message),
                }
                busy.set(false);
            });
        }
    };
    let on_submit: Rc<dyn Fn()> = Rc::new(move || match screen.get() {
        Screen::LogIn => do_login(),
        Screen::SignUp => do_signup(),
        Screen::Reset => do_reset(),
        Screen::VerifyEmail => do_verify(),
        Screen::Forgot => do_forgot(),
    });
    // The resend link calls the fire-and-forget resend through an Rc, so
    // each render of the form can copy the handle instead of moving it.
    // On the code-based reset form the same link emails a NEW reset code
    // instead (the server throttles to one per minute).
    let resend_fn: Rc<dyn Fn()> = {
        let do_resend = do_resend.clone();
        let reset_is_code = reset_is_code.clone();
        Rc::new(move || {
            if reset_is_code.get() && screen.get() == Screen::Reset {
                do_reset_resend();
            } else {
                do_resend();
            }
        })
    };
    // Each input gets its own Enter-to-submit handler.
    let on_enter = {
        let on_submit = on_submit.clone();
        move || {
            let on_submit = on_submit.clone();
            move |ev: &KeyEvent| {
                if ev.key == "Enter" && !ev.shift && !ev.ctrl && !ev.alt && !ev.meta {
                    on_submit();
                    KeyOutcome::PreventDefault
                } else {
                    KeyOutcome::Default
                }
            }
        }
    };
    let on_username_change = move |s: String| username.set(s);
    let on_pw_change = move |s: String| password.set(s);
    let on_confirm_change = move |s: String| confirm.set(s);
    let on_email_change = move |s: String| email.set(s);
    let on_forgot_email_change = move |s: String| forgot_email.set(s);
    let on_code_change = move |s: String| code.set(s);
    // Switching forms clears the passwords and any messages, so nothing typed
    // or reported in one form carries into the other. Leaving the reset form
    // drops the link's token.
    let set_screen = move |next: Screen| {
        if screen.get() != next {
            if screen.get() == Screen::Reset {
                crate::auth::clear_reset_token_from_url();
                reset_token.set(String::new());
            }
            screen.set(next);
            password.set(String::new());
            confirm.set(String::new());
            error.set(String::new());
            notice.set(String::new());
        }
    };

    // Rebuilt when any of these change; the inputs refill from their signals.
    let form = switch(
        move || (error.get(), screen.get(), busy.get(), notice.get(), reset_is_code.get()),
        move |state: &(String, Screen, bool, String, bool)| {
            let (err, current, in_flight, note, by_code) = state.clone();
            let is_signup = current == Screen::SignUp;
            let is_reset = current == Screen::Reset;
            let is_verify = current == Screen::VerifyEmail;
            let is_forgot = current == Screen::Forgot;
            // The account is keyed by an email, so both the log-in and the
            // sign-up form show one, and the code step keys on it too.

            let tab = |label: &str, target: Screen, test_id: &'static str| {
                let active = target == current;
                let tab_style = StyleRules {
                    flex_grow: Some(grow(1.0)),
                    padding_top: Some(px(10.0)),
                    padding_bottom: Some(px(10.0)),
                    align_items: Some(AlignItems::Center),
                    justify_content: Some(JustifyContent::Center),
                    border_bottom_width: Some(border_width(3.0)),
                    border_bottom_color: Some(if active {
                        col(theme::ACCENT)
                    } else {
                        col(theme::DIVIDER)
                    }),
                    ..Default::default()
                };
                let text_style = StyleRules {
                    font_size: Some(px(15.0)),
                    font_weight: Some(FontWeight::SemiBold),
                    color: Some(col(if active { TEXT } else { TEXT_MUTED })),
                    ..Default::default()
                };
                let label = label.to_string();
                ui! {
                    view(style = tab_style, test_id = test_id) {
                        text(style = text_style) { label }
                    }
                    .on_touch(move |ev| {
                        if ev.phase == TouchPhase::Ended {
                            set_screen(target);
                        }
                        TouchResponse::CONSUMED
                    })
                }
            };
            let tabs = (!is_reset).then(|| {
                ui! {
                    view(style = StyleRules {
                        align_self: Some(AlignSelf::Stretch),
                        margin_top: Some(px(20.0)),
                        flex_direction: Some(FlexDirection::Row),
                        ..Default::default()
                    }) {
                        tab("Log In", Screen::LogIn, "login-tab-signin")
                        tab("Sign Up", Screen::SignUp, "login-tab-signup")
                    }
                }
            });

            let (heading, sub) = match current {
                Screen::LogIn => ("Welcome back!", "We're so excited to see you again!"),
                Screen::SignUp => ("Create an account", "Pick an email and a password to join."),
                Screen::Reset => ("Choose a new password", "This link works once."),
                Screen::VerifyEmail => ("Check your email", "Enter the code we sent to your email to finish."),
                Screen::Forgot => ("Reset your password", "We'll email your address a six-digit code."),
            };
            let notice_el = (!note.is_empty()).then(|| {
                ui! {
                    text(style = StyleRules {
                        margin_bottom: Some(px(4.0)),
                        font_size: Some(px(13.0)),
                        color: Some(col(theme::SUCCESS)),
                        text_align: Some(TextAlign::Center),
                        ..Default::default()
                    }) { note }
                }
            });
            let username_label: String = if current == Screen::LogIn {
                "Email".to_string()
            } else {
                "Username".to_string()
            };
            let username_el = is_signup.then(|| {
                ui! {
                    view(style = StyleRules {
                        align_self: Some(AlignSelf::Stretch),
                        flex_direction: Some(FlexDirection::Column),
                        ..Default::default()
                    }) {
                        text(style = label_style.clone()) { username_label }
                        text_input(
                            value = username,
                            test_id = "login-email",
                            on_change = on_username_change,
                            placeholder = "username",
                            style = field_style.clone(),
                        )
                        .on_key_down(on_enter())
                    }
                }
            });
            // Log in only: opens the Forgot form, which asks the server to
            // email a reset code to the address typed here. The address the
            // login field holds seeds the Forgot form's own field.
            let forgot_el = (current == Screen::LogIn).then(|| {
                let open = {
                    let forgot_email = forgot_email.clone();
                    let email = email.clone();
                    move || {
                        let seed = email.get();
                        // Prefill when the login field holds an address; the
                        // submit check is the stricter judge of one.
                        if seed.contains('@') {
                            forgot_email.set(seed);
                        }
                        set_screen(Screen::Forgot);
                    }
                };
                ui! {
                    view(style = StyleRules {
                        margin_top: Some(px(6.0)),
                        flex_direction: Some(FlexDirection::Row),
                        ..Default::default()
                    }, test_id = "login-forgot") {
                        text(style = StyleRules {
                            font_size: Some(px(12.0)),
                            color: Some(col(theme::TEXT_LINK)),
                            ..Default::default()
                        }) { "Forgot your password?".to_string() }
                    }
                    .on_touch(move |ev| {
                        if ev.phase == TouchPhase::Ended {
                            open();
                        }
                        TouchResponse::CONSUMED
                    })
                }
            });
            // The Email field, shown on every step of the flow — the first
            // field of the log-in form, the sign-up form, and the code step.
            // The Forgot form shows its own address field instead.
            let email_el = (!is_forgot).then(|| ui! {
                view(style = StyleRules {
                    align_self: Some(AlignSelf::Stretch),
                    flex_direction: Some(FlexDirection::Column),
                    ..Default::default()
                }) {
                    text(style = label_style.clone()) { "Email".to_string() }
                    text_input(
                        value = email,
                        test_id = "login-email-field",
                        on_change = on_email_change,
                        placeholder = "you@example.com",
                        style = field_style.clone(),
                    )
                    .on_key_down(on_enter())
                }
            });
            // The Forgot form's own address field, seeded from the login
            // form's and kept while the person works the reset flow.
            let forgot_email_el = is_forgot.then(|| ui! {
                view(style = StyleRules {
                    align_self: Some(AlignSelf::Stretch),
                    flex_direction: Some(FlexDirection::Column),
                    ..Default::default()
                }) {
                    text(style = label_style.clone()) { "Email".to_string() }
                    text_input(
                        value = forgot_email,
                        test_id = "login-forgot-email",
                        on_change = on_forgot_email_change,
                        placeholder = "you@example.com",
                        style = field_style.clone(),
                    )
                    .on_key_down(on_enter())
                }
            });
            // Idea-chat's code step: the code the server emailed, entered
            // against the email above. The reset form shows the same code
            // field once it works with a code — from an emailed `/reset`
            // link (filled in from the link) or from the Forgot form.
            let code_el = (is_verify || by_code).then(|| {
                ui! {
                    view(style = StyleRules {
                        align_self: Some(AlignSelf::Stretch),
                        flex_direction: Some(FlexDirection::Column),
                        ..Default::default()
                    }) {
                        text(style = label_style.clone()) { "Code".to_string() }
                        text_input(
                            value = code,
                            test_id = "login-code",
                            on_change = on_code_change,
                            placeholder = "code from your email",
                            style = field_style.clone(),
                        )
                        .on_key_down(on_enter())
                    }
                }
            });
            let err_el = (!err.is_empty()).then(|| {
                ui! {
                    text(style = StyleRules {
                        margin_top: Some(px(12.0)),
                        font_size: Some(px(13.0)),
                        color: Some(col(theme::DANGER)),
                        text_align: Some(TextAlign::Center),
                        ..Default::default()
                    }) { err }
                }
            });
            let username_hint = is_signup.then(|| {
                ui! {
                    text(style = hint_style.clone()) {
                        "This is how others see you. You can change it later.".to_string()
                    }
                }
            });
            let confirm_el = (is_signup || is_reset).then(|| {
                ui! {
                    view(style = StyleRules {
                        align_self: Some(AlignSelf::Stretch),
                        flex_direction: Some(FlexDirection::Column),
                        ..Default::default()
                    }) {
                        text(style = label_style.clone()) { "Confirm password".to_string() }
                        text_input(
                            value = confirm,
                            test_id = "login-confirm-password",
                            on_change = on_confirm_change,
                            placeholder = "type it again",
                            secure = true,
                            style = field_style.clone(),
                        )
                        .on_key_down(on_enter())
                    }
                }
            });

            let submit_label = match (current, in_flight) {
                (Screen::LogIn, true) => "Logging in…",
                (Screen::LogIn, false) => "Log In",
                (Screen::SignUp, true) => "Creating account…",
                (Screen::SignUp, false) => "Create Account",
                (Screen::Reset, true) => "Saving…",
                (Screen::Reset, false) => "Set Password",
                (Screen::VerifyEmail, true) => "Verifying…",
                (Screen::VerifyEmail, false) => "Verify",
                (Screen::Forgot, true) => "Sending…",
                (Screen::Forgot, false) => "Send code",
            }
            .to_string();
            let password_label = if is_reset { "New password" } else { "Password" }.to_string();
            // The Forgot form is one email field and the Send code button;
            // it has no password of its own.
            let password_el = (!is_verify && !is_forgot).then(|| ui! {
                view(style = StyleRules {
                    align_self: Some(AlignSelf::Stretch),
                    flex_direction: Some(FlexDirection::Column),
                    ..Default::default()
                }) {
                    text(style = label_style.clone()) { password_label }
                    text_input(
                        value = password,
                        test_id = "login-password",
                        on_change = on_pw_change,
                        placeholder = "••••••••",
                        secure = true,
                        style = field_style.clone(),
                    )
                    .on_key_down(on_enter())
                }
            });
            let resend_click = {
                let resend_fn = resend_fn.clone();
                move || resend_fn()
            };
            // The code step resends a verification code; the code-based
            // reset form emails a new RESET code instead (same handler, the
            // link's label says which it is).
            let resend_label = if is_reset { "Send a new code" } else { "Resend code" }.to_string();
            let resend_el = (is_verify || (is_reset && by_code)).then(|| {
                ui! {
                    view(style = StyleRules {
                        margin_top: Some(px(6.0)),
                        flex_direction: Some(FlexDirection::Row),
                        ..Default::default()
                    }, test_id = "login-resend-code") {
                        text(style = StyleRules {
                            font_size: Some(px(12.0)),
                            color: Some(col(theme::TEXT_LINK)),
                            ..Default::default()
                        }) { resend_label.clone() }
                    }
                    .on_touch(move |ev| {
                        if ev.phase == TouchPhase::Ended {
                            resend_click();
                        }
                        TouchResponse::CONSUMED
                    })
                }
            });
            let submit_click = {
                let on_submit = on_submit.clone();
                move || on_submit()
            };

            let (switch_prompt, switch_action, switch_to, switch_test_id) = match current {
                Screen::LogIn => ("Need an account?", "Sign up", Screen::SignUp, "login-signup-toggle"),
                Screen::SignUp => ("Already have an account?", "Log in", Screen::LogIn, "login-signin-toggle"),
                Screen::Reset => ("Remembered it?", "Log in", Screen::LogIn, "login-signin-toggle"),
                Screen::VerifyEmail => ("Wrong email?", "Start over", Screen::LogIn, "login-signin-toggle"),
                Screen::Forgot => ("Remembered it?", "Back to log in", Screen::LogIn, "login-signin-toggle"),
            };
            let switch_link = ui! {
                view(style = StyleRules {
                    margin_top: Some(px(16.0)),
                    gap: Some(px(4.0)),
                    flex_direction: Some(FlexDirection::Row),
                    justify_content: Some(JustifyContent::Center),
                    ..Default::default()
                }, test_id = switch_test_id) {
                    text(style = StyleRules {
                        font_size: Some(px(13.0)),
                        color: Some(col(TEXT_MUTED)),
                        ..Default::default()
                    }) { switch_prompt.to_string() }
                    text(style = StyleRules {
                        font_size: Some(px(13.0)),
                        font_weight: Some(FontWeight::SemiBold),
                        color: Some(col(theme::TEXT_LINK)),
                        ..Default::default()
                    }) { switch_action.to_string() }
                }
                .on_touch(move |ev| {
                    if ev.phase == TouchPhase::Ended {
                        set_screen(switch_to);
                    }
                    TouchResponse::CONSUMED
                })
            };

            ui! {
                view(style = StyleRules {
                    // One inset column for the whole form: the fields, the
                    // primary button and the switch link share it, so the
                    // card reads as a single grid rather than a full-width
                    // button crowding inset fields.
                    width: Some(px(crate::app::mobile::fit_width(312.0))),
                    align_self: Some(AlignSelf::Center),
                    flex_direction: Some(FlexDirection::Column),
                    ..Default::default()
                }) {
                    if let Some(el) = tabs {
                        el
                    }
                    text(style = heading_style.clone()) { heading.to_string() }
                    text(style = sub_style.clone()) { sub.to_string() }
                    if let Some(el) = notice_el {
                        el
                    }
                    if let Some(el) = username_el {
                        el
                    }
                    if let Some(el) = username_hint {
                        el
                    }
                    if let Some(el) = email_el {
                        el
                    }
                    if let Some(el) = forgot_email_el {
                        el
                    }
                    if let Some(el) = password_el {
                        el
                    }
                    if let Some(el) = forgot_el {
                        el
                    }
                    if let Some(el) = confirm_el {
                        el
                    }
                    if let Some(el) = err_el {
                        el
                    }
                    if let Some(el) = code_el {
                        el
                    }
                    if let Some(el) = resend_el {
                        el
                    }
                    view(style = submit_style.clone()) {
                        button(
                            label = submit_label,
                            test_id = "login-submit",
                            on_click = submit_click,
                            // Read live so the button greys out while `busy`.
                            disabled = move || busy.get(),
                            style = crate::styles::ButtonBox().kind(crate::styles::ButtonBoxKind::Primary),
                        )
                    }
                    switch_link
                }
            }
        },
    );

    ui! {
        view(style = StyleRules {
            width: Some(pct(100.0)),
            height: Some(pct(100.0)),
            background: Some(col(BG_RAIL)),
            align_items: Some(AlignItems::Center),
            justify_content: Some(JustifyContent::Center),
            overflow: Some(Overflow::Hidden),
            position: Some(Position::Relative),
            ..Default::default()
        }) {
            // Decoration behind the card: two huge soft accent washes in
            // opposite corners, plus a faint cassette-motif pair (a rounded
            // shell with two reel circles) framing the card. All pure theme
            // roles at low opacity, so the canvas reads as decorated rather
            // than a bare fill, in every palette.
            view(style = StyleRules {
                position: Some(Position::Absolute),
                left: Some(px(-140.0)),
                top: Some(px(-180.0)),
                width: Some(px(420.0)),
                height: Some(px(420.0)),
                background: Some(col(theme::BG_ACCENT_SUBTLE)),
                opacity: Some(Tokenized::Literal(0.35)),
                ..rounded(210.0)
            }) {}
            view(style = StyleRules {
                position: Some(Position::Absolute),
                right: Some(px(-160.0)),
                bottom: Some(px(-200.0)),
                width: Some(px(460.0)),
                height: Some(px(460.0)),
                background: Some(col(theme::BG_USER_PANEL)),
                opacity: Some(Tokenized::Literal(0.6)),
                ..rounded(230.0)
            }) {}
            cassette_motif(-460.0, -60.0)
            cassette_motif(420.0, 80.0)
            view(style = card_style) {
                login_lockup()
                form
            }
        }
    }
}

#[cfg(test)]
mod looks_like_email_tests {
    use super::looks_like_email;

    #[test]
    fn ordinary_addresses_pass() {
        assert!(looks_like_email("ada@example.com"));
        assert!(looks_like_email("ada.lovelace+tag@sub.example.co.uk"));
        assert!(looks_like_email("a@b.c"));
        assert!(looks_like_email("first.last@domain.org"));
    }

    #[test]
    fn no_at_sign_is_rejected() {
        assert!(!looks_like_email("adaexample.com"));
        assert!(!looks_like_email(""));
        assert!(!looks_like_email("@example.com"));
        assert!(!looks_like_email("ada@"));
    }

    #[test]
    fn two_at_signs_are_rejected() {
        assert!(!looks_like_email("ada@exa@mple.com"));
        assert!(!looks_like_email("@ada@example.com"));
    }

    #[test]
    fn empty_either_side_is_rejected() {
        assert!(!looks_like_email("@example.com"));
        assert!(!looks_like_email("ada@"));
        assert!(!looks_like_email("@.com"));
    }

    #[test]
    fn whitespace_anywhere_is_rejected() {
        assert!(!looks_like_email("ada @example.com"));
        assert!(!looks_like_email("ada@example .com"));
        assert!(!looks_like_email(" ada@example.com"));
        assert!(!looks_like_email("ada@example.com "));
        assert!(!looks_like_email("ada\t@example.com"));
    }

    #[test]
    fn a_domain_without_a_dot_is_rejected() {
        assert!(!looks_like_email("ada@localhost"));
        assert!(!looks_like_email("ada@example"));
    }

    #[test]
    fn a_dot_must_have_text_on_both_sides() {
        assert!(!looks_like_email("ada@.com"));
        assert!(!looks_like_email("ada@example."));
        assert!(looks_like_email("ada@example.c"));
    }

    #[test]
    fn unicode_local_and_domain_are_accepted() {
        assert!(looks_like_email("ada@exämple.com"));
        assert!(looks_like_email("ïda@ëxample.com"));
        assert!(looks_like_email("用户@示例.中国"));
    }
}
