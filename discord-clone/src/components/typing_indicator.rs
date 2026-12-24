//! Who else is typing in a conversation, above its message box. The row keeps
//! its height while nobody is, so the messages stay where they are when someone
//! starts.

use std::time::Duration;

use runtime_core::animation::{AnimProp, AnimatedValue, LoopFactory, Repeat, SequenceFactory, TweenTo, Wait};
use runtime_core::{component, memo, reduce_motion, switch, ui, untrack, Element, Ref, Signal, ViewHandle};

use crate::app::typing;
use crate::styles::{TypingDot, TypingGroup, TypingRow, TypingText, TypingTextPart};

/// One round of a dot: it lights up and fades again, each dot a little after
/// the one before it.
const DOTS: u64 = 3;
const RISE_MS: u64 = 250;
const STAGGER_MS: u64 = 160;
const DIM: f32 = 0.35;

/// The line that says who is typing, cut into names and the words between them.
fn line(names: &[String]) -> Vec<(String, TypingTextPart)> {
    let name = |n: &String| (n.clone(), TypingTextPart::Name);
    let word = |w: &str| (w.to_string(), TypingTextPart::Word);
    match names {
        [] => vec![],
        [one] => vec![name(one), word("is typing…")],
        [one, two] => vec![name(one), word("and"), name(two), word("are typing…")],
        [one, two, three] => vec![name(&format!("{one},")), name(two), word("and"), name(three), word("are typing…")],
        _ => vec![word("Several people are typing…")],
    }
}

#[component]
pub fn TypingIndicator(#[prop(required)] conversation: Signal<Option<i64>>) -> Element {
    let names = memo(move || conversation.get().map(typing::who).unwrap_or_default());
    ui! {
        view(style = TypingRow(), test_id = "typing-row") {
            if !names.get().is_empty() {
                Dots()
                switch(move || names.get(), |names: &Vec<String>| {
                    let parts: Vec<Element> = line(names)
                        .into_iter()
                        .map(|(part, kind)| ui! { text(style = TypingText().part(kind)) { part } })
                        .collect();
                    ui! { view(style = TypingGroup()) { parts } }
                })
            }
        }
    }
}

/// Three dots that light up one after the other.
#[component]
fn Dots() -> Element {
    let dots: Vec<Element> = (0..DOTS).map(|index| ui! { Dot(index = index) }).collect();
    ui! { view(style = TypingGroup()) { dots } }
}

#[component]
fn Dot(#[prop(static)] index: u64) -> Element {
    let dot: Ref<ViewHandle> = Ref::new();
    if !untrack(|| reduce_motion().get()) {
        let light = AnimatedValue::new(DIM);
        light.bind(dot, AnimProp::Opacity);
        let to = |opacity| TweenTo::new(opacity, Duration::from_millis(RISE_MS)).ease_in_out();
        let wait = |ms| Wait::new(Duration::from_millis(ms));
        let round = SequenceFactory::new()
            .then(wait(index * STAGGER_MS))
            .then(to(1.0))
            .then(to(DIM))
            .then(wait((DOTS - index) * STAGGER_MS));
        light.animate(LoopFactory::new(round, Repeat::Forever));
    }
    ui! { view(style = TypingDot()) {}.bind(dot) }
}

#[cfg(test)]
mod tests {
    use super::line;

    fn read(names: &[&str]) -> String {
        let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
        line(&names).into_iter().map(|(part, _)| part).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn up_to_three_people_are_named() {
        assert_eq!(read(&[]), "");
        assert_eq!(read(&["Amy"]), "Amy is typing…");
        assert_eq!(read(&["Amy", "Bo"]), "Amy and Bo are typing…");
        assert_eq!(read(&["Amy", "Bo", "Cy"]), "Amy, Bo and Cy are typing…");
        assert_eq!(read(&["Amy", "Bo", "Cy", "Di"]), "Several people are typing…");
    }
}
