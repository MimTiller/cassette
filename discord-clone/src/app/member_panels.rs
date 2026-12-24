//! The small menu under a row (a channel's, a category's).
//! Split out of `app.rs`; `use super::*` keeps app.rs's imports and shared
//! colors/helpers in scope.

use crate::menu::MenuItem;
use super::*;
use runtime_core::primitives::portal::ViewportRect;

/// Whether a measured row rect is a usable menu anchor: a node that is
/// detached, hidden or not yet laid out measures zero in BOTH dimensions
/// (the framework's own degeneracy criterion — the portal handler keeps the
/// last rect only "when the trigger disappears or measures zero in both
/// dimensions"). Placing the menu from such a measurement puts it at the
/// window's top-left origin (the backend computes top = 0 + 0 + offset,
/// left = 0), so the measurement is reported as unmeasurable instead and
/// the backend keeps its centered fallback, then tracks the row again once
/// it lays out. A caret-like zero-width, positive-height measurement stays
/// usable.
pub(super) fn row_menu_rect_is_usable(rect: &ViewportRect) -> bool {
    rect.width != 0.0 || rect.height != 0.0
}

/// The anchor rect for a row action menu: `None` when the row cannot be
/// measured (an unfilled ref — the row has not mounted) or its measurement
/// is degenerate (zero in both dimensions, [`row_menu_rect_is_usable`]).
/// [`action_menu`] mounts its overlay through [`chan_menu_anchor`], so the
/// channel-row Rename/Delete menu never lands on the window origin; pinned
/// by `chan_menu_anchor_rule_pinned` in `sidebar.rs`.
pub(super) fn usable_menu_rect(rect: Option<ViewportRect>) -> Option<ViewportRect> {
    rect.filter(|r| row_menu_rect_is_usable(r))
}

/// The anchor for the row action menus (channel rows, category headers,
/// member rows — everything [`action_menu`] renders): the ROW's own
/// viewport rect, measured by the framework from the `Ref<ViewHandle>`
/// bound to the row. The opening event's coordinates are never read — the
/// row's/gear's touch handler only sets the open signal — so a touch,
/// keyboard or synthetic event without usable coordinates anchors exactly
/// the same as a real one. When the row cannot be measured the anchor
/// reports `None` ([`usable_menu_rect`]) and the web backend centers the
/// overlay until the first real measurement, then tracks the row.
fn chan_menu_anchor(row: Ref<ViewHandle>) -> AnchorTarget {
    let inner = AnchorTarget::from(row);
    AnchorTarget::from_fn(move || usable_menu_rect(inner.rect()))
}

/// One entry of [`action_menu`]: its label, whether it takes something away,
/// and its handler.
pub(super) type MenuEntry = (&'static str, bool, Rc<dyn Fn()>);

/// A small popup menu under the row it belongs to (a channel's, a category's).
/// The open one is named by a SHARED `Signal<Option<i64>>`: the row's handler
/// sets it to `Some(key)`, so one menu shows at a time. There is no backdrop,
/// so the rest of the screen stays in use; the click-outside layer closes it.
/// `entries` are asked for when it opens; a press on one runs its handler and
/// closes the menu.
pub(super) fn action_menu(
    open: Signal<Option<i64>>,
    key: i64,
    anchor: Ref<ViewHandle>,
    entries: impl Fn() -> Vec<MenuEntry> + 'static,
) -> Element {
    ui! {
        if open.get() == Some(key) {
            anchored_overlay(
                target = chan_menu_anchor(anchor),
                side = ElementSide::Below,
                align = ElementAlign::Start,
                offset = 6.0,
                backdrop = BackdropMode::None,
            ) {
                view(style = StyleRules { width: Some(px(200.0)), ..crate::style_helpers::menu_panel() }) {
                    for (label, danger, run) in entries().into_iter() {
                        MenuItem(
                            label = label,
                            danger = danger,
                            on_press = move || {
                                run();
                                open.set(None);
                            },
                        )
                    }
                }
                .on_touch(|_| TouchResponse::CONSUMED)
            }
        }
    }
}
