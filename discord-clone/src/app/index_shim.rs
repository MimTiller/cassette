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