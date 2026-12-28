//! Pins the viewport meta that keeps the composer above the Android soft
//! keyboard. `interactive-widget=resizes-content` makes Chrome shrink the
//! layout viewport when the on-screen keyboard opens, so the app's
//! bottom-anchored composer stays visible above it instead of behind it.
//! Browsers without the directive (iOS, desktop) ignore it.

#[cfg(test)]
mod tests {
    const INDEX_HTML: &str = include_str!("../../index.html");

    #[test]
    fn viewport_meta_resizes_with_keyboard() {
        // The viewport meta must ask for the layout viewport to resize with
        // the keyboard, or the composer hides behind it on Android.
        let start = INDEX_HTML
            .find("<meta name=\"viewport\"")
            .expect("viewport meta tag");
        let end = INDEX_HTML[start..]
            .find("/>")
            .map(|i| start + i + 2)
            .expect("viewport meta close");
        let meta = &INDEX_HTML[start..end];
        // The base directives stay: without them the page renders at the
        // default desktop width on phones.
        assert!(meta.contains("width=device-width"));
        assert!(meta.contains("initial-scale=1"));
        // The keyboard directive: the layout viewport resizes when the soft
        // keyboard opens, so bottom-anchored UI stays above it.
        assert!(meta.contains("interactive-widget=resizes-content"));
    }
}
