//! Client side of user blocking: the signed-in user's blocked list (read with
//! every fresh connection and after every change), block / unblock, and the
//! "blocked message" placeholder the channel list shows instead of a blocked
//! user's messages. The server side is `discord_server::blocks`.

use crate::theme;
use runtime_core::{ui, AlignItems, Element, FlexDirection, Signal, StyleRules};

use crate::style_helpers::{col, px};
use crate::text_button::{ButtonKind, TextButton};

pub use crate::backend::BlockedUser;

/// Whether `user_id` is in the blocked list.
pub fn is_blocked(list: &[BlockedUser], user_id: i64) -> bool {
    list.iter().any(|b| b.user_id == user_id)
}

/// Fetch the blocked list into `blocked`. `rev` is bumped when it changed, so
/// the message list re-filters.
pub fn load(blocked: Signal<Vec<BlockedUser>>, rev: Signal<u32>) {
    runtime_core::spawn_then_in(&crate::app::shell_alive(), crate::backend::list_blocked(), move |result| {
        if let Some(list) = result.ok().filter(|list| *list != blocked.peek()) {
            blocked.set(list);
            rev.update(|n| n + 1);
        }
    });
}

/// Block (or, with `block` false, unblock) `user_id`, then reload the list. A
/// refusal is said in a toast. `done` runs once it is done.
pub fn set_blocked(
    user_id: i64,
    block: bool,
    blocked: Signal<Vec<BlockedUser>>,
    rev: Signal<u32>,
    done: impl FnOnce() + 'static,
) {
    runtime_core::spawn_then_in(&crate::app::shell_alive(), crate::backend::set_blocked(user_id, block), move |result| {
        match result {
            Ok(list) => {
                blocked.set(list);
                rev.update(|n| n + 1);
                done();
            }
            Err(why) => crate::toast::failed(why),
        }
    });
}

/// The row that stands in for a run of consecutive messages from blocked
/// users: "N Blocked Message(s) — Show". Show reveals exactly those messages
/// (their ids join `revealed`).
pub fn hidden_run_row(ids: Vec<i64>, revealed: Signal<Vec<i64>>) -> Element {
    let label = if ids.len() == 1 {
        "1 Blocked Message".to_string()
    } else {
        format!("{} Blocked Messages", ids.len())
    };
    ui! {
        view(style = StyleRules {
            flex_direction: Some(FlexDirection::Row),
            align_items: Some(AlignItems::Center),
            gap: Some(px(6.0)),
            padding_top: Some(px(6.0)),
            padding_bottom: Some(px(6.0)),
            padding_left: Some(px(66.0)),
            ..Default::default()
        }) {
            text(style = StyleRules { font_size: Some(px(14.0)), color: Some(col(theme::TEXT_MUTED)), ..Default::default() }) { label }
            text(style = StyleRules { font_size: Some(px(14.0)), color: Some(col(theme::TEXT_MUTED)), ..Default::default() }) { "—".to_string() }
            TextButton(
                test_id = "blocked-show",
                label = "Show",
                kind = ButtonKind::Link,
                on_press = move || revealed.update(|shown| [shown.as_slice(), &ids].concat()),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn membership_is_by_user_id() {
        let list = vec![BlockedUser { user_id: 7, username: "zed".into(), avatar_url: None }];
        assert!(is_blocked(&list, 7));
        assert!(!is_blocked(&list, 8));
    }
}
