//! `SearchField`: the dark field that says what to look for in the list under
//! it.

use icons_lucide::{SEARCH, X};
use runtime_core::{component, icon, ui, Element, Ref, Signal, StyleRules, TextInputHandle};

use crate::avatar_chip::grow;
use crate::controls::on_enter as enter_key;
use crate::icon_button::{IconButton, IconButtonSize, Press};
use crate::style_helpers::{borderless_input, col, px};
use crate::styles::{SearchBox, SearchGlyph};
use crate::theme;

const GLYPH_PX: f32 = 18.0;
/// Safari on a phone zooms the page into a field whose text is smaller than
/// 16px.
const TEXT_PX: f32 = 15.0;
const PHONE_TEXT_PX: f32 = 16.0;

/// The field for `query`. The magnifier at its end gives way to a cross that
/// empties it as soon as something is typed.
#[component]
pub fn SearchField(
    #[prop(static)] test_id: &'static str,
    #[prop(required)] query: Signal<String>,
    #[prop(static)] placeholder: &'static str,
    /// What is searched, for a screen reader.
    #[prop(static)] label: &'static str,
    /// Whether the caret goes into the field when it appears.
    #[prop(static)] takes_caret: bool,
    #[prop(static)] on_enter: Press,
) -> Element {
    let field: Ref<TextInputHandle> = Ref::new();
    let clear = move || {
        query.set(String::new());
        field.with(|field| field.focus());
    };
    ui! {
        view(style = SearchBox()) {
            text_input(
                value = query,
                on_change = move |typed: String| query.set(typed),
                placeholder = placeholder.to_string(),
                autofocus = takes_caret,
                test_id = test_id,
                style = StyleRules {
                    width: Some(px(0.0)),
                    flex_grow: Some(grow(1.0)),
                    background: Some(col("transparent")),
                    font_size: Some(px(if crate::app::mobile::is_phone() { PHONE_TEXT_PX } else { TEXT_PX })),
                    color: Some(col(theme::TEXT_STRONG)),
                    ..borderless_input()
                },
            )
                .bind(field)
                .a11y_label(label)
                .on_key_down(enter_key(move || on_enter.run()))
            if query.get().is_empty() {
                view(style = SearchGlyph()) {
                    icon(SEARCH).color(|| theme::live(theme::TEXT_MUTED)).size(GLYPH_PX)
                }
            } else {
                IconButton(test_id = "search-clear", label = "Clear", glyph = X, size = IconButtonSize::Small, on_press = clear)
            }
        }
    }
}
