//! A form on a settings page: it is sent once at a time, and says what came of
//! it.

use std::future::Future;

use runtime_core::{component, memo, rx, signal, ui, Element, Signal};

use crate::icon_button::Press;
use crate::styles::{FormButtons, FormFootBox, FormNote, FormNoteTone};
use crate::text_button::TextButton;

#[derive(Clone, Copy)]
pub(crate) struct Form {
    /// It was sent, and the answer is on its way.
    pub(crate) busy: Signal<bool>,
    /// Why the last try failed.
    pub(crate) error: Signal<String>,
}

impl Form {
    pub(crate) fn new() -> Self {
        Form { busy: signal(false), error: signal(String::new()) }
    }

    /// Wait for `sent`. A toast says `done` when it worked, and `then` gets
    /// the answer while the page is still open; the form says why it did not.
    /// A dialog over the page may send it after the page was closed.
    pub(crate) fn send<T: 'static>(
        self,
        sent: impl Future<Output = Result<T, String>> + 'static,
        done: &'static str,
        then: impl FnOnce(T) + 'static,
    ) {
        if self.busy.is_alive() {
            if self.busy.get() {
                return;
            }
            self.busy.set(true);
            self.error.set(String::new());
        }
        runtime_core::spawn_then_in(&crate::app::shell_alive(), sent, move |answer| {
            // The page may be closed by now.
            let open = self.busy.is_alive();
            if open {
                self.busy.set(false);
            }
            match answer {
                Ok(answer) => {
                    crate::toast::done(done);
                    if open {
                        then(answer);
                    }
                }
                Err(why) if open => self.error.set(why),
                Err(why) => crate::toast::failed(why),
            }
        });
    }
}

/// What stands under a form's fields: why the last try failed, or else a
/// `hint`, other buttons (`children`), and the one that sends it once it is
/// `ready`.
#[component]
pub(crate) fn FormFoot(
    #[prop(static)] test_id: &'static str,
    #[prop(required)] form: Form,
    #[prop(static)] hint: &'static str,
    #[prop(static)] label: &'static str,
    ready: bool,
    #[prop(static)] on_press: Press,
    children: Vec<Element>,
) -> Element {
    let Form { busy, error } = form;
    let failed = memo(move || error.with(|why| !why.is_empty()));
    let tone = rx!(if failed.get() { FormNoteTone::Error } else { FormNoteTone::Hint });
    ui! {
        view(style = FormFootBox()) {
            if failed.get() || !hint.is_empty() {
                text(style = FormNote().tone(tone.clone())) {
                    move || if failed.get() { error.get() } else { hint.to_string() }
                }
            }
            view(style = FormButtons()) {
                children
                TextButton(
                    test_id = test_id,
                    label = rx!(if busy.get() { "Saving…" } else { label }.to_string()),
                    disabled = rx!(busy.get() || !ready.get()),
                    on_press = on_press,
                )
            }
        }
    }
}
