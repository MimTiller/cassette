//! Pins the shape of the Android Enter shim carried by `index.html`'s inline
//! script, so the shim can't silently lose its scoping.

#[cfg(test)]
mod tests {
    const INDEX_HTML: &str = include_str!("../../index.html");

    #[test]
    fn index_html_has_android_enter_shim() {
        assert!(INDEX_HTML.contains("beforeinput"));
        assert!(INDEX_HTML.contains("insertLineBreak"));
        assert!(INDEX_HTML.contains("insertParagraph"));
        // The synthetic keydown the shim re-dispatches for Enter.
        assert!(INDEX_HTML.contains("KeyboardEvent"));
        assert!(INDEX_HTML.contains("keydown"));
        assert!(INDEX_HTML.contains("key: \"Enter\""));
        // The composer is tagged so Android keyboards show a send action.
        assert!(INDEX_HTML.contains("enterkeyhint"));
    }

    #[test]
    fn enterkeyhint_is_scoped_to_composer() {
        // The tagging helper must filter on the composer placeholder before
        // the enterkeyhint attribute is set: the placeholder check sits
        // between the composer-check helper and the setAttribute call.
        let helper = INDEX_HTML
            .find("function isMessageComposer")
            .expect("composer check helper");
        let set_hint = INDEX_HTML[helper..]
            .find("setAttribute(\"enterkeyhint\"")
            .map(|i| helper + i)
            .expect("enterkeyhint setAttribute");
        let scoped = &INDEX_HTML[helper..set_hint];
        assert!(scoped.contains("placeholder"));
        assert!(scoped.contains("Message"));
        assert!(scoped.contains("Message #"));
        // Tagging runs on every device (no coarse-pointer gate): it observes
        // the DOM and re-tags on focus.
        assert!(INDEX_HTML.contains("MutationObserver"));
        assert!(INDEX_HTML.contains("focusin"));
    }

    #[test]
    fn shim_is_scoped_to_coarse_pointer_composer() {
        // Only on touch devices...
        assert!(INDEX_HTML.contains("pointer: coarse"));
        // ...and only for the message composer, not every textarea: the
        // handler filters on the composer's placeholder.
        assert!(INDEX_HTML.contains("placeholder"));
        assert!(INDEX_HTML.contains("Message #"));
        assert!(INDEX_HTML.contains("e.preventDefault()"));
    }
}