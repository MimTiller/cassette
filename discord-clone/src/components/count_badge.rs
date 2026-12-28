//! `CountBadge`: the red number of things that wait for you, at the end of a
//! row.

use runtime_core::{component, rx, ui, Element};

use crate::styles::{BadgeText, CountBadgeBox};

/// A count for a badge: nothing for none, and "99+" from a hundred on.
pub fn short_count(count: i64) -> String {
    match count {
        ..=0 => String::new(),
        1..=99 => count.to_string(),
        _ => "99+".to_string(),
    }
}

/// `count` in a red pill. Nothing while there is nothing to count.
#[component]
pub fn CountBadge(count: i64, #[prop(static)] test_id: &'static str) -> Element {
    let shown = count.clone();
    ui! {
        if count.get() > 0 {{
            let shown = shown.clone();
            ui! {
                view(style = CountBadgeBox(), test_id = test_id) {
                    text(style = BadgeText()) { rx!(short_count(shown.get())) }
                }
            }
        }}
    }
}

#[cfg(test)]
mod tests {
    use super::short_count;

    #[test]
    fn a_count_stays_short() {
        assert_eq!([0, 1, 99, 100, 2_000].map(short_count), ["", "1", "99", "99+", "99+"]);
    }
}
