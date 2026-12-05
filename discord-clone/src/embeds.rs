//! Link preview cards of loaded messages, by message id (filled from
//! `Message` and `MessageEmbeds` frames). Opening a card's link goes through
//! `crate::open_url::open`.

use discord_server::link_previews::Embed;
use std::cell::RefCell;
use std::collections::HashMap;

thread_local! {
    static CARDS: RefCell<HashMap<i64, Vec<Embed>>> = RefCell::new(HashMap::new());
}

/// Record `message_id`'s cards (empty = none). Returns whether they changed.
pub fn set(message_id: i64, embeds: Vec<Embed>) -> bool {
    CARDS.with(|c| {
        let mut c = c.borrow_mut();
        let same = match c.get(&message_id) {
            Some(old) => *old == embeds,
            None => embeds.is_empty(),
        };
        if same {
            return false;
        }
        if embeds.is_empty() {
            c.remove(&message_id);
        } else {
            c.insert(message_id, embeds);
        }
        true
    })
}

/// `message_id`'s cards.
pub fn get(message_id: i64) -> Vec<Embed> {
    CARDS.with(|c| c.borrow().get(&message_id).cloned().unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::{get, set};
    use discord_server::link_previews::Embed;

    fn card(url: &str) -> Embed {
        Embed { url: url.to_string(), ..Default::default() }
    }

    #[test]
    fn an_unknown_message_has_no_cards() {
        assert!(get(404).is_empty());
    }

    #[test]
    fn setting_the_same_cards_twice_reports_no_change() {
        let cards = vec![card("https://a.example"), card("https://b.example")];
        assert!(set(1, cards.clone()), "first set changes something");
        assert!(!set(1, cards.clone()), "an identical set is a no-op");
        assert_eq!(get(1), cards);
    }

    #[test]
    fn clearing_an_unknown_message_is_not_a_change() {
        // Nobody ever set id 2, so "no cards for 2" is already the state.
        assert!(!set(2, Vec::new()));
        assert!(get(2).is_empty());
    }

    #[test]
    fn replacing_a_messages_cards_reports_a_change() {
        set(3, vec![card("https://a.example")]);
        assert!(set(3, vec![card("https://b.example")]));
        assert_eq!(get(3), vec![card("https://b.example")]);
    }

    #[test]
    fn clearing_a_message_leaves_no_cards() {
        set(4, vec![card("https://a.example")]);
        assert!(set(4, Vec::new()), "clearing cards that exist is a change");
        assert!(get(4).is_empty());
        // And the entry is really gone, not an empty list.
        assert!(!set(4, Vec::new()));
    }

    #[test]
    fn cards_of_one_message_do_not_leak_to_another() {
        set(5, vec![card("https://a.example")]);
        set(6, vec![card("https://b.example")]);
        assert_eq!(get(5), vec![card("https://a.example")]);
        assert_eq!(get(6), vec![card("https://b.example")]);
    }
}
