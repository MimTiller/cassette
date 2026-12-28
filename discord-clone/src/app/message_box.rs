//! What the message box of a channel and that of a direct conversation have in
//! common: the field, the keys that send, and the pickers for emoji, GIFs and
//! stickers. A message that is being changed has the same field and keys (see
//! `message_editor`).

use super::completions::Completions;
use super::*;
use crate::composer_icons;
use crate::emoji_picker::EmojiSet;
use crate::gif_picker::GifPicker;
use crate::icon_button::{Glyph, IconButton, IconButtonSize, Press};
use crate::sticker_picker::StickerPicker;
use crate::styles::MESSAGE_FIELD_PX;
use runtime_core::{component, rx, Memo};

/// The height of a line of text, and the space over and under the text that
/// puts one line in the middle of the field.
const LINE_PX: f32 = 22.0;
const FIELD_PAD_Y: f32 = (MESSAGE_FIELD_PX - LINE_PX) / 2.0;
/// The field grows with its text up to this many lines, then scrolls inside
/// itself.
pub(super) const MAX_ROWS: u32 = 8;
/// What stays free between the line with the field and the picker over it.
const PICKER_GAP: f32 = 8.0;

/// What an Enter-family key press does in the composer. The decision is a
/// pure function of the key event so it is unit-testable without a DOM.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) enum EnterAction {
    /// Plain Enter: send the message and swallow the key.
    Send,
    /// A modified Enter (Shift/Alt/Ctrl/Meta): do not send. The platform
    /// default runs, which in the composer's text area inserts a newline
    /// (Shift+Enter, Alt+Enter); Ctrl/Cmd+Enter types nothing.
    Newline,
    /// Not an Enter press the composer decides: another key, or Enter while
    /// an IME composition is open (the composition owns it).
    Other,
}

/// Decide what an Enter-family key press does. Pure: the caller maps the
/// outcome to a `KeyOutcome`.
pub(super) fn enter_action(ev: &KeyEvent) -> EnterAction {
    if ev.key != "Enter" {
        return EnterAction::Other;
    }
    // An open IME composition owns Enter: it confirms the conversion.
    if ev.composing {
        return EnterAction::Other;
    }
    if ev.shift || ev.alt || ev.ctrl || ev.meta {
        EnterAction::Newline
    } else {
        EnterAction::Send
    }
}

/// The look of a field that a message is written in: transparent, so that it
/// reads as one surface with the box around it.
pub(super) fn field_style() -> StyleRules {
    StyleRules {
        flex_grow: Some(grow(1.0)),
        min_height: Some(px(MESSAGE_FIELD_PX)),
        padding_top: Some(px(FIELD_PAD_Y)),
        padding_bottom: Some(px(FIELD_PAD_Y)),
        padding_left: Some(px(12.0)),
        padding_right: Some(px(12.0)),
        // The size of a message. Safari on a phone zooms the page into a field
        // whose text is smaller than 16px.
        font_size: Some(px(if mobile::is_phone() { 16.0 } else { 15.0 })),
        line_height: Some(Tokenized::Literal(LINE_PX)),
        background: Some(col("transparent")),
        color: Some(col(TEXT)),
        ..borderless_input()
    }
}

/// The field of a message box.
#[component]
pub(crate) fn MessageField(
    #[prop(static)] test_id: &'static str,
    /// Where the text goes. Its readers are told that somebody is typing.
    #[prop(required)] conversation: Signal<Option<i64>>,
    #[prop(required)] text: Signal<String>,
    #[prop(required)] placeholder: Memo<String>,
    #[prop(required)] completions: Completions,
    #[prop(required)] field: Ref<TextAreaHandle>,
    #[prop(static)] on_send: Press,
) -> Element {
    let on_type = move |typed: String| {
        typing::announce(conversation.get(), &typed);
        text.set(typed);
        completions.typed();
    };
    // While something is offered, the list has the first say about a key.
    let on_key = Rc::new(move |ev: &KeyEvent| match completions.key(ev) {
        KeyOutcome::Default if enter_action(ev) == EnterAction::Send => {
            on_send.run();
            KeyOutcome::PreventDefault
        }
        outcome => outcome,
    });
    // `text_area` takes its placeholder when it is built, so another one
    // builds it anew. So does showing or hiding the chat on a phone: a text
    // area measures its text when it is built, and in a hidden pane it has no
    // width to measure with.
    switch(
        move || (placeholder.get(), mobile::hidden(mobile::Pane::Chat)),
        move |(placeholder, _): &(String, bool)| {
            let on_key = on_key.clone();
            runtime_vocabulary::builders::text_area()
                .value(text)
                .placeholder(placeholder.clone())
                .on_change(on_type)
                .on_key_down(move |ev: &KeyEvent| on_key(ev))
                .max_rows(MAX_ROWS)
                .style(field_style)
                .test_id(test_id)
                .on_handle(move |handle| field.fill(handle))
                .build()
        },
    )
}

/// A picker over a message box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum BoxPicker {
    #[default]
    Emoji,
    Gif,
    Sticker,
}

/// The button that opens and closes one picker of a message box.
#[component]
pub(crate) fn PickerButton(
    #[prop(static)] kind: BoxPicker,
    #[prop(required)] open: Signal<Option<BoxPicker>>,
) -> Element {
    let (test_id, label, drawing): (_, _, fn(String) -> String) = match kind {
        BoxPicker::Emoji => ("composer-emoji", "Emoji", composer_icons::emoji_url),
        BoxPicker::Gif => ("gif-button", "GIFs", composer_icons::gif_url),
        BoxPicker::Sticker => ("sticker-button", "Stickers", composer_icons::sticker_url),
    };
    ui! {
        IconButton(
            test_id = test_id,
            label = label,
            glyph = Glyph::Drawing(drawing),
            size = IconButtonSize::Large,
            open = rx!(open.get() == Some(kind)),
            on_press = move || open.update(|now| (*now != Some(kind)).then_some(kind)),
        )
    }
}

/// The open picker, over the right end of the line that it is put before. A
/// picked emoji goes into the text; a GIF or a sticker is a message of its own,
/// for the caller to send.
#[component]
pub(crate) fn PickerPanel(
    #[prop(required)] open: Signal<Option<BoxPicker>>,
    #[prop(required)] text: Signal<String>,
    #[prop(required)] field: Ref<TextAreaHandle>,
    #[prop(static)] emoji: EmojiSet,
    #[prop(static)] on_gif: Option<Rc<dyn Fn(discord_server::gifs::Gif)>>,
    #[prop(static)] on_sticker: Option<Rc<dyn Fn(crate::backend::Sticker)>>,
) -> Element {
    let on_emoji: Rc<dyn Fn(String)> = Rc::new(move |emoji| {
        open.set(None);
        // One of the server's own goes into the text as `:name:`.
        text.update(|text| format!("{text}{}", crate::custom_emoji::plain(&emoji)));
    });
    // The search of an open picker has the caret; it goes back to the text.
    let was_open = Cell::new(false);
    runtime_core::effect!({
        let is_open = open.get().is_some();
        if was_open.replace(is_open) && !is_open && runtime_core::untrack(mobile::takes_caret) {
            field.with(|field| field.focus());
        }
    });
    ui! {
        view(style = StyleRules {
            position: Some(Position::Relative),
            height: Some(px(0.0)),
            flex_shrink: Some(grow(0.0)),
            z_index: Some(popups::POPUP_Z),
            ..Default::default()
        }) {
            match open.get() {
                None => {},
                Some(kind) => {{
                    let card = match kind {
                        BoxPicker::Emoji => ui! { EmojiPicker(on_pick = Some(on_emoji.clone()), set = emoji) },
                        BoxPicker::Gif => ui! { GifPicker(on_pick = on_gif.clone()) },
                        BoxPicker::Sticker => ui! { StickerPicker(on_pick = on_sticker.clone()) },
                    };
                    ui! {
                        view(style = StyleRules {
                            position: Some(Position::Absolute),
                            right: Some(px(0.0)),
                            bottom: Some(px(PICKER_GAP)),
                            ..Default::default()
                        }) { card }
                    }
                }},
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use runtime_core::KeyEvent;

    use super::{enter_action, EnterAction};

    #[test]
    fn plain_enter_still_sends() {
        // A plain Enter on the composer sends the message.
        assert_eq!(enter_action(&KeyEvent::new("Enter")), EnterAction::Send);
    }

    #[test]
    fn shift_enter_inserts_newline() {
        // Shift+Enter does not send: the platform default runs and inserts
        // a newline. The other modifiers behave the same way.
        let shift = KeyEvent { shift: true, ..KeyEvent::new("Enter") };
        assert_eq!(enter_action(&shift), EnterAction::Newline);
        let ctrl = KeyEvent { ctrl: true, ..KeyEvent::new("Enter") };
        assert_eq!(enter_action(&ctrl), EnterAction::Newline);
        let alt = KeyEvent { alt: true, ..KeyEvent::new("Enter") };
        assert_eq!(enter_action(&alt), EnterAction::Newline);
        let meta = KeyEvent { meta: true, ..KeyEvent::new("Enter") };
        assert_eq!(enter_action(&meta), EnterAction::Newline);
        // An open IME composition owns Enter: neither send nor newline.
        let composing = KeyEvent { composing: true, ..KeyEvent::new("Enter") };
        assert_eq!(enter_action(&composing), EnterAction::Other);
        // Keys that are not Enter are not this layer's business.
        assert_eq!(enter_action(&KeyEvent::new("a")), EnterAction::Other);
    }
}
