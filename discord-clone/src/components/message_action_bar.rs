//! `MessageActionBar`: the small bar of buttons over a message's top right
//! corner while the pointer is on the message, or while its menu is open:
//! react, edit (your own message), reply, and "more", which opens the menu.
//!
//! It is a child of the row it belongs to, so the row still counts as hovered
//! while the pointer is on the bar.

use icons_lucide::{ELLIPSIS, PENCIL, REPLY, SMILE_PLUS};
use runtime_core::{component, ui, Element, Ref, ViewHandle};

use crate::icon_button::{IconButton, IconButtonSize, Press};
use crate::styles::MessageBar;

/// The bar, while `shown`. `at` is bound to it, for what its buttons open to
/// be placed beside. There is no edit button without an `on_edit`, no reply
/// button without an `on_reply`, and no react button without the Add Reactions
/// permission.
#[component]
pub fn MessageActionBar(
    shown: bool,
    menu_open: bool,
    #[prop(required)] at: Ref<ViewHandle>,
    #[prop(static)] on_react: Press,
    #[prop(static)] on_edit: Option<Press>,
    #[prop(static)] on_reply: Option<Press>,
    #[prop(static)] on_more: Press,
) -> Element {
    let is_menu_open = menu_open.clone();
    ui! {
        if shown.get() || is_menu_open.get() {{
            let can_react = crate::mentions::can_here(discord_server::permissions::Permissions::ADD_REACTIONS);
            let react = can_react.then(|| on_react.clone());
            let (edit, reply, more) = (on_edit.clone(), on_reply.clone(), on_more.clone());
            ui! {
                view(style = MessageBar()) {
                    if let Some(react) = react {
                        IconButton(
                            test_id = "msg-react",
                            label = "Add Reaction",
                            glyph = SMILE_PLUS,
                            size = IconButtonSize::Large,
                            on_press = react,
                        )
                    }
                    if let Some(edit) = edit {
                        IconButton(
                            test_id = "msg-edit",
                            label = "Edit",
                            glyph = PENCIL,
                            size = IconButtonSize::Large,
                            on_press = edit,
                        )
                    }
                    if let Some(reply) = reply {
                        IconButton(
                            test_id = "msg-reply",
                            label = "Reply",
                            glyph = REPLY,
                            size = IconButtonSize::Large,
                            on_press = reply,
                        )
                    }
                    IconButton(
                        test_id = "msg-more",
                        label = "More",
                        glyph = ELLIPSIS,
                        size = IconButtonSize::Large,
                        open = menu_open.clone(),
                        on_press = more,
                    )
                }
                .bind(at)
            }
        }}
    }
}
