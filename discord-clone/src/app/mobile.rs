//! Layout classes (compact / medium / expanded) and the phone layout.
//!
//! - **Compact** (a phone, below [`PHONE_MAX`]): one pane at a time.
//! - **Medium** (a tablet, [`PHONE_MAX`] to [`TABLET_MAX`]): the rail, the channel list and the chat side by side, the channel list
//!   squeezed toward its floor (see `layout.rs`), and the member list a slide-over from the right (there is no room beside the chat).
//! - **Expanded** (a laptop or desktop, [`TABLET_MAX`] and up): every column.
//!
//! The thresholds are the framework's own breakpoints (Tailwind's md = 768 and lg = 1024); the framework signal itself needs a newer
//! runtime-core than this app is on, so the width is read from `viewport_size()` until it moves.
//!
//! Phone layout. Below [`PHONE_MAX`] the shell shows one pane at a time,
//! like Discord's mobile app: the server rail with the channel list (or the
//! DM list), or the open conversation. Opening a channel or a DM shows the
//! chat; the menu button in its header goes back to the list. The member
//! list becomes a slide-over from the right.

use std::cell::Cell;

use runtime_core::Signal;

use super::*;
use crate::theme;

/// Windows narrower than this (CSS px) get the one-pane phone layout.
pub(crate) const PHONE_MAX: f32 = 768.0;
/// Windows narrower than this (and not a phone) are a tablet: the member list slides over the chat.
pub(crate) const TABLET_MAX: f32 = 1024.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LayoutClass {
    Compact,
    Medium,
    Expanded,
}

/// The class for a window width; `0` (no size reported yet) is Expanded, so the first paint is not a collapsed one.
pub(crate) fn layout_class_for(width: f32) -> LayoutClass {
    if width <= 0.0 || width >= TABLET_MAX {
        LayoutClass::Expanded
    } else if width < PHONE_MAX {
        LayoutClass::Compact
    } else {
        LayoutClass::Medium
    }
}

/// The current layout class. Reads `viewport_size()`, so a reactive style closure that calls this re-runs on resize.
pub(crate) fn layout_class() -> LayoutClass {
    layout_class_for(viewport_size().get().width)
}

/// True on a tablet-width window (phones and wide windows are not).
pub(crate) fn is_tablet() -> bool {
    layout_class() == LayoutClass::Medium
}

/// Whether the member list is a slide-over (a phone or a tablet) rather than a column beside the chat.
pub(crate) fn members_overlay() -> bool {
    layout_class() != LayoutClass::Expanded
}

/// Which pane a phone shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Pane {
    /// The server rail and the channel list (or the DM list).
    #[default]
    List,
    /// The open channel or DM.
    Chat,
}

thread_local! {
    static PANE: Cell<Option<Signal<Pane>>> = const { Cell::new(None) };
    /// Settings screens on a phone: true while the section list shows.
    static SETTINGS_NAV: Cell<Option<Signal<bool>>> = const { Cell::new(None) };
    /// On a phone: whether the chat header shows the search box in place of the channel title.
    static SEARCH: Cell<Option<Signal<bool>>> = const { Cell::new(None) };
}

/// Install the shell's pane signals (done once by `app_shell`).
pub(super) fn install(pane: Signal<Pane>, settings_nav: Signal<bool>, search: Signal<bool>) {
    PANE.with(|p| p.set(Some(pane)));
    SETTINGS_NAV.with(|p| p.set(Some(settings_nav)));
    SEARCH.with(|p| p.set(Some(search)));
}

/// On a phone: whether the chat header is showing the search box. Reactive.
pub(crate) fn search_open() -> bool {
    SEARCH.with(|c| c.get()).map(|s| s.get()).unwrap_or(false)
}

/// Show or hide the phone's header search; opening it also shows the chat pane, where the box and its results live.
pub(crate) fn set_search(on: bool) {
    if let Some(s) = SEARCH.with(|c| c.get()) {
        s.set(on);
    }
    if on {
        show(Pane::Chat);
    }
}

/// The height of a channel or voice row: taller on a phone, for a thumb.
pub(crate) fn row_height() -> f32 {
    if is_phone() { 44.0 } else { 34.0 }
}

/// True on a phone-width window. Reads `viewport_size()`, so a reactive
/// style closure that calls this re-runs on resize.
pub(crate) fn is_phone() -> bool {
    is_phone_width(viewport_size().get().width)
}

/// Pure form of [`is_phone`]; `0` (no size reported yet) is not a phone.
pub(crate) fn is_phone_width(width: f32) -> bool {
    width > 0.0 && width < PHONE_MAX
}

fn pane() -> Pane {
    PANE.with(|p| p.get()).map(|s| s.get()).unwrap_or_default()
}

/// Switch the phone pane (a no-op on wider windows, where both show).
pub(crate) fn show(p: Pane) {
    if let Some(s) = PANE.with(|c| c.get()) {
        s.set(p);
    }
}

/// True while the given pane is hidden: only on a phone, and only when the
/// other pane is showing. Reactive in both the viewport and the pane.
pub(crate) fn hidden(p: Pane) -> bool {
    is_phone() && pane() != p
}

/// On a phone, a settings screen shows its section list (`true`) or the
/// open section (`false`). Opening a section and the back button switch.
pub(crate) fn show_settings_nav(on: bool) {
    if let Some(s) = SETTINGS_NAV.with(|c| c.get()) {
        s.set(on);
    }
}

/// True while the settings section list (`nav`) or the open section
/// (`!nav`) is hidden: only on a phone, where one shows at a time.
pub(crate) fn settings_hidden(nav: bool) -> bool {
    is_phone() && SETTINGS_NAV.with(|c| c.get()).map(|s| s.get()).unwrap_or(true) != nav
}

/// The widest a popup or dialog may be: `desktop`, or the window less a
/// 12px margin each side on a narrower one. Read untracked, at build time.
pub(crate) fn fit_width(desktop: f32) -> f32 {
    let width = viewport_size().peek().width;
    if width > 0.0 { desktop.min(width - 24.0) } else { desktop }
}

/// The widest an inline image may be in a message row: `desktop`, or what
/// fits beside the avatar on a phone. Read untracked: rows are sized when
/// they are built, so resizing the window doesn't rebuild the message list.
pub(crate) fn media_max_width(desktop: f32) -> f32 {
    let width = viewport_size().peek().width;
    if is_phone_width(width) { desktop.min(width - 90.0) } else { desktop }
}

/// A header's "back" button (a left arrow, as Discord's), running `on_back`; renders nothing off a phone.
pub(crate) fn back_button(id: &'static str, on_back: fn()) -> Element {
    switch(is_phone, move |phone: &bool| {
        if !*phone {
            return ui! { view(style = StyleRules::default()) {} };
        }
        ui! {
            view(style = StyleRules {
                width: Some(px(32.0)),
                height: Some(px(32.0)),
                margin_right: Some(px(4.0)),
                align_items: Some(AlignItems::Center),
                justify_content: Some(JustifyContent::Center),
                flex_shrink: Some(grow(0.0)),
                ..rounded(6.0)
            }, test_id = id) {
                icon(icons_lucide::ARROW_LEFT).color(|| theme::live(TEXT_MUTED)).size(22.0)
            }
            .on_touch(move |ev| {
                if ev.phase == TouchPhase::Ended {
                    on_back();
                }
                TouchResponse::CONSUMED
            })
        }
    })
}

/// Android's Back button and back gesture: back inside the app, not out of it.
/// Closes what is on top — the shared popup/dialog list Escape closes (the one
/// list in `popups::entries`, so Back never closes a smaller set), then the
/// share layers and screens Back-only handles (the share dialog and viewer, the
/// phone's header search, the DM screen), and on a phone goes from a chat back
/// to the list; only with none of that open does Back leave the app. No-op off
/// Android.
pub(super) fn install_back(s: &ShellState) {
    use runtime_shared::system_back::{add_handler, BackOutcome};
    let entries = popups::entries(s);
    let (share_dialog, share_viewer) = (s.share_dialog_open, s.share_viewer_open);
    let (settings, dms) = (s.notif_mode, s.live_dm_mode);
    let guard = add_handler(move || {
        // User Settings on a phone with a section open: Back goes back to the
        // section list first (the step the settings screen's own back button
        // takes). Checked BEFORE the shared list, which would otherwise close
        // the whole screen; the list's `notif_mode` entry is the no-section
        // case below.
        if settings.get() && is_phone() {
            let section_open = SETTINGS_NAV.with(|c| c.get()).map(|nav| !nav.get()).unwrap_or(false);
            if section_open {
                show_settings_nav(true);
                return BackOutcome::Consume;
            }
        }
        // The one list Escape closes: the open popup, else the open dialog
        // (more-specific popup first).
        if let Some(entry) = entries.iter().find(|e| (e.open)()) {
            (entry.close)();
            return BackOutcome::Consume;
        }
        // The share layers Back closes but the shared list (and Escape) do not.
        if share_viewer.get() {
            share_viewer.set(false);
            return BackOutcome::Consume;
        }
        if share_dialog.get() {
            share_dialog.set(false);
            return BackOutcome::Consume;
        }
        if search_open() {
            set_search(false);
            return BackOutcome::Consume;
        }
        if hidden(Pane::List) {
            show(Pane::List);
            return BackOutcome::Consume;
        }
        if dms.get() {
            dms.set(false);
            return BackOutcome::Consume;
        }
        BackOutcome::Default
    });
    // Until the shell is built again (a cold start with a saved session builds it twice): the newer shell's handler
    // replaces this one, whose signals would be dead.
    BACK.with(|b| *b.borrow_mut() = Some(guard));
}

thread_local! {
    /// The live shell's Back handler.
    static BACK: std::cell::RefCell<Option<runtime_shared::system_back::BackHandler>> = const { std::cell::RefCell::new(None) };
}

/// How far (px) a swipe from the left edge must travel to count as "back".
const SWIPE_BACK_PX: f32 = 60.0;

/// The phone's swipe-back: an invisible strip down the left edge of a pane; a swipe right that starts on it runs `on_back`
/// (as Discord and iOS do). An edge strip and not the whole pane, because the pan recognizer has no axis lock and a swipe
/// anywhere would fight the message list's vertical scroll. Zero wide off a phone. Place it as the pane's last child (the pane
/// must be `Position::Relative`).
pub(crate) fn swipe_back_edge(id: &'static str, on_back: fn()) -> Element {
    let moved = std::cell::Cell::new(0.0f32);
    ui! {
        view(style = move || StyleRules {
            position: Some(Position::Absolute),
            left: Some(px(0.0)),
            top: Some(px(0.0)),
            bottom: Some(px(0.0)),
            width: Some(px(if is_phone() { 18.0 } else { 0.0 })),
            ..Default::default()
        }, test_id = id) {}
            .on_touch({
                let h = pan(PanRecognizer::default(), move |ev: &PanEvent| match ev {
                    PanEvent::Began { .. } => moved.set(0.0),
                    PanEvent::Moved { delta, .. } => moved.set(delta.x),
                    PanEvent::Ended { .. } => {
                        if moved.get() >= SWIPE_BACK_PX {
                            on_back();
                        }
                    }
                    PanEvent::Cancelled => {}
                });
                move |ev: &TouchEvent| h(ev)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_width_threshold() {
        assert!(is_phone_width(1.0), "smallest positive width");
        assert!(is_phone_width(390.0));
        assert!(is_phone_width(767.0));
        assert!(is_phone_width(767.9), "just under the phone breakpoint");
        assert!(!is_phone_width(PHONE_MAX), "the breakpoint itself is not a phone");
        assert!(!is_phone_width(768.9));
        assert!(!is_phone_width(1280.0));
        assert!(!is_phone_width(0.0), "no size reported yet");
    }

    #[test]
    fn layout_classes_follow_the_framework_breakpoints() {
        assert_eq!(layout_class_for(0.0), LayoutClass::Expanded, "no size reported yet");
        assert_eq!(layout_class_for(1.0), LayoutClass::Compact);
        assert_eq!(layout_class_for(390.0), LayoutClass::Compact);
        assert_eq!(layout_class_for(767.9), LayoutClass::Compact, "just under the phone breakpoint");
        assert_eq!(layout_class_for(768.0), LayoutClass::Medium, "the phone breakpoint itself");
        assert_eq!(layout_class_for(820.0), LayoutClass::Medium);
        assert_eq!(layout_class_for(1023.9), LayoutClass::Medium, "just under the tablet breakpoint");
        assert_eq!(layout_class_for(1024.0), LayoutClass::Expanded, "the tablet breakpoint itself");
        assert_eq!(layout_class_for(1280.0), LayoutClass::Expanded);
        assert_eq!(layout_class_for(3840.0), LayoutClass::Expanded);
    }
}
