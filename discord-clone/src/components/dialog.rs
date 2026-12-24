//! `Dialog`: a card over the dimmed window that asks for one thing.
//!
//! A dialog is in the page only while it is open (`if open.get() { … }` where
//! it is mounted). One that waited there without a size would keep its fields
//! and buttons in the Tab order, and could not take the caret when it opens. A
//! press beside the card closes it, and so does Escape (`popups::dialogs`).

use std::time::Duration;

use runtime_core::accessibility::Role;
use runtime_core::animation::{AnimProp, AnimatedValue, TweenTo};
use runtime_core::{
    component, icon, reduce_motion, ui, untrack, Element, IconData, KeyboardKind, Reactive, Ref, Signal, StyleRules,
    TouchResponse, ViewHandle,
};

use crate::controls::{modal_close_button, on_enter, CloseLayer};
use crate::icon_button::Press;
use crate::style_helpers::{px, text_field_style};
pub use crate::styles::DialogCardSize as DialogSize;

use crate::styles::{
    DialogAbout, DialogBody, DialogCard, DialogError, DialogFoot, DialogHead, DialogLabel, DialogLayer, DialogPartBox,
    DialogScroll, DialogTitle, FieldIcon, FieldWithIcon, FIELD_ICON_PX, FIELD_ICON_ROOM,
};
use crate::theme;

/// The time a dialog takes to come up, and the size it starts from.
const OPEN_MS: u64 = 150;
const OPEN_FROM: f32 = 0.95;

/// A dialog called `title`, with a quiet line `about` it, its parts
/// (`children`) and its buttons (`actions`, the main one last). One that does
/// its work as it is used has no `actions`.
#[component]
pub fn Dialog(
    #[prop(static)] test_id: &'static str,
    #[prop(static)] title: String,
    about: String,
    #[prop(static, default = DialogSize::Regular)] size: DialogSize,
    #[prop(static)] on_close: Press,
    #[prop(static)] actions: Vec<Element>,
    children: Vec<Element>,
) -> Element {
    let layer: Ref<ViewHandle> = Ref::new();
    let card: Ref<ViewHandle> = Ref::new();
    let time = Duration::from_millis(OPEN_MS);
    let fade = AnimatedValue::new(0.0_f32);
    fade.bind(layer, AnimProp::Opacity);
    fade.animate(TweenTo::new(1.0, time).ease_out());
    if !untrack(|| reduce_motion().get()) {
        let grow = AnimatedValue::new(OPEN_FROM);
        grow.bind(card, AnimProp::Scale);
        grow.animate(TweenTo::new(1.0, time).ease_out());
    }

    let beside = on_close.clone();
    let name = title.clone();
    let has_about = is_said(&about);
    let has_foot = !actions.is_empty();
    ui! {
        view(style = DialogLayer(), test_id = test_id) {
            CloseLayer(on_press = beside)
            view(style = DialogCard().size(size)) {
                view(style = DialogHead()) {
                    text(style = DialogTitle()) { title }
                    if has_about() {
                        text(style = DialogAbout()) { about.clone() }
                    }
                }
                scroll_view(style = DialogScroll()) {
                    view(style = DialogBody()) { children }
                }
                if has_foot {
                    view(style = DialogFoot()) { actions }
                }
                { modal_close_button(move || on_close.run()) }
            }
                .bind(card)
                .a11y_role(Role::Dialog)
                .a11y_label(name)
                .on_touch(|_| TouchResponse::CONSUMED)
        }
            .bind(layer)
    }
}

/// Whether `line` says anything, live.
fn is_said(line: &Reactive<String>) -> impl Fn() -> bool + 'static {
    let line = line.clone();
    move || !line.get().is_empty()
}

/// A part of a dialog under its name (`label`), with `error` below it.
#[component]
pub fn DialogPart(#[prop(static)] label: &'static str, error: String, children: Vec<Element>) -> Element {
    let has_error = is_said(&error);
    ui! {
        view(style = DialogPartBox()) {
            text(style = DialogLabel()) { label }
            children
            if has_error() {
                text(style = DialogError()) { error.clone() }
            }
        }
    }
}

/// A one-line field bound to `value`. The caret goes into it as the dialog
/// opens, and Enter runs `on_submit`. `glyph` is drawn in front of the text. A
/// `secure` one shows dots for what is typed. A phone brings up the `keyboard`
/// that suits what is asked for.
#[component]
pub fn DialogField(
    #[prop(static)] test_id: &'static str,
    #[prop(static)] label: &'static str,
    #[prop(required)] value: Signal<String>,
    #[prop(static)] placeholder: String,
    glyph: Option<IconData>,
    error: String,
    #[prop(static, default = true)] takes_caret: bool,
    #[prop(static)] secure: bool,
    #[prop(static)] keyboard: KeyboardKind,
    #[prop(static)] on_submit: Press,
) -> Element {
    let first = glyph.get_untracked();
    let style = StyleRules {
        padding_left: Some(px(if first.is_some() { FIELD_ICON_ROOM } else { 10.0 })),
        ..text_field_style()
    };
    ui! {
        DialogPart(label = label, error = error) {
            view(style = FieldWithIcon()) {
                text_input(
                    value = value,
                    on_change = move |typed: String| value.set(typed),
                    placeholder = placeholder,
                    autofocus = takes_caret,
                    secure = secure,
                    keyboard = keyboard,
                    style = style,
                    test_id = test_id,
                )
                    .a11y_label(label)
                    .on_key_down(on_enter(move || on_submit.run()))
                if let Some(first) = first {
                    view(style = FieldIcon()) {
                        icon(first)
                            .data(move || glyph.get().unwrap_or(first))
                            .color(|| theme::live(theme::TEXT_MUTED))
                            .size(FIELD_ICON_PX)
                    }
                }
            }
        }
    }
}
