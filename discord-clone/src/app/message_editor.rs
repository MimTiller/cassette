//! Changing a message: the field that stands in the place of its text.

use runtime_core::accessibility::AccessibilityProps;
use runtime_core::{component, pressable, rx, IntoElement};

use super::message_box::{enter_action, field_style, EnterAction, MAX_ROWS};
use super::*;
use crate::icon_button::Press;
use crate::styles::{
    DialogError, MessageEdit, MessageEditField, MessageEditFieldSaving, MessageEditHint, MessageEditKeys,
    MessageEditKeysWays, MessageEditWord,
};
use crate::text_button::{ButtonKind, TextButton};

/// The message that is being changed, if any, and what is typed for it.
#[derive(Clone, Copy)]
pub(super) struct Changing {
    pub(super) message: Signal<Option<i64>>,
    pub(super) text: Signal<String>,
}

impl Changing {
    pub(super) fn of(s: &ShellState) -> Self {
        Changing { message: s.live_editing, text: s.live_edit_text }
    }

    /// Begin with `message`, which reads `text` as it is typed.
    pub(super) fn begin(&self, message: i64, text: String) {
        self.text.set(text);
        self.message.set(Some(message));
    }

    /// Leave `message` as it is on the server.
    fn end(&self, message: i64) {
        if self.message.get() == Some(message) {
            self.message.set(None);
        }
    }
}

/// The field that changes `message`, which read `before`. Enter saves what is
/// typed, and Escape leaves the message as it was (see `popups::entries`). It
/// stays, with the reason, when the server refuses the change.
#[component]
pub(super) fn MessageEditor(
    #[prop(static)] message: i64,
    #[prop(static)] before: String,
    /// The message holds files, and may do without a text.
    #[prop(static)] has_files: bool,
    #[prop(required)] changing: Changing,
    #[prop(required)] gateway: crate::backend::Gateway,
) -> Element {
    let text = changing.text;
    let field: Ref<TextAreaHandle> = Ref::new();
    let saving = signal(false);
    let error = signal(String::new());
    let cancel = move || changing.end(message);
    let save = Press::from(move || {
        if saving.get() {
            return;
        }
        let typed = text.get();
        let typed = typed.trim();
        if typed == before.trim() {
            changing.end(message);
        } else if typed.is_empty() && !has_files {
            // The keys are for the question now.
            field.with(|field| field.blur());
            message_view::ask_delete(gateway, message);
        } else {
            saving.set(true);
            error.set(String::new());
            gateway.edit_message(message, crate::emoji_shortcode::encode_draft(typed), move |answer| match answer {
                Ok(()) => changing.end(message),
                Err(why) if saving.is_alive() => {
                    error.set(why);
                    saving.set(false);
                }
                // The field was closed meanwhile.
                Err(why) => crate::toast::failed(why),
            });
        }
    });

    let on_enter = save.clone();
    let area = runtime_vocabulary::builders::text_area()
        .value(text)
        .on_change(move |typed: String| text.set(typed))
        .on_key_down(move |ev: &KeyEvent| {
            // What is typed while the server has the change would be lost.
            if saving.get() {
                return KeyOutcome::PreventDefault;
            }
            if enter_action(ev) == EnterAction::Send {
                on_enter.run();
                return KeyOutcome::PreventDefault;
            }
            KeyOutcome::Default
        })
        .max_rows(MAX_ROWS)
        .autofocus(true)
        .style(field_style)
        .a11y(AccessibilityProps { label: Some("Edit message".into()), ..Default::default() })
        .test_id("edit-input")
        .on_handle(move |handle| field.fill(handle))
        .build();
    let (ways, ways_out) = if mobile::by_touch() {
        let buttons = vec![
            ui! { TextButton(test_id = "cancel-edit", label = "Cancel", kind = ButtonKind::Secondary, on_press = cancel) },
            ui! { TextButton(test_id = "save-edit", label = "Save", disabled = saving, on_press = save) },
        ];
        (MessageEditKeysWays::Buttons, buttons)
    } else {
        let words = vec![
            ui! { text(style = MessageEditHint()) { "escape to" } },
            ui! { Word(test_id = "cancel-edit", word = "cancel", on_press = cancel) },
            ui! { text(style = MessageEditHint()) { "\u{2022} enter to" } },
            ui! { Word(test_id = "save-edit", word = "save", on_press = save) },
        ];
        (MessageEditKeysWays::Words, words)
    };
    ui! {
        view(style = MessageEdit()) {
            view(style = MessageEditField().saving(rx!(if saving.get() { MessageEditFieldSaving::Yes } else { MessageEditFieldSaving::No }))) {
                area
            }
            if !error.get().is_empty() {
                text(style = DialogError()) { move || error.get() }
            }
            view(style = MessageEditKeys().ways(ways)) { ways_out }
        }
    }
}

/// A word in the line under the field that does what it says.
#[component]
fn Word(#[prop(static)] test_id: &'static str, #[prop(static)] word: &'static str, #[prop(static)] on_press: Press) -> Element {
    pressable(vec![ui! { text(style = MessageEditWord()) { word } }], move || on_press.run())
        .test_id(test_id)
        .into_element()
}
