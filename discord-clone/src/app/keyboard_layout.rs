//! Pins the viewport meta that keeps the composer above the Android soft
//! keyboard. `interactive-widget=resizes-content` makes Chrome shrink the
//! layout viewport when the on-screen keyboard opens, so the app's
//! bottom-anchored composer stays visible above it instead of behind it.
//! Browsers without the directive (iOS, desktop) ignore it.

#[cfg(test)]
mod tests {
    const INDEX_HTML: &str = include_str!("../../index.html");
    const COMPOSER_RS: &str = include_str!("composer.rs");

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

    #[test]
    fn composer_column_allows_shrinking() {
        // With `interactive-widget=resizes-content` the layout viewport
        // shrinks with the keyboard; the app's columns then have to give
        // way or the composer gets clipped out of the shortened column.
        // Pin the composer's side of that contract from `composer.rs`:
        //
        // 1. The composer COLUMN (`composer_area`) must not pin
        //    `flex_shrink` (and must not pin a fixed height): the web
        //    backend only emits explicitly-set style properties, so an
        //    unset `flex_shrink` keeps the CSS default (shrinkable) and
        //    the column follows the keyboard-resized viewport instead of
        //    overflowing it.
        // 2. The composer BAR inside the column keeps `flex_shrink: 0`
        //    and a 48px `min_height`: the shrink is absorbed by the
        //    message list above, never by the input bar itself, so the
        //    composer stays visible at full height above the keyboard.
        let col_start = COMPOSER_RS
            .find("let composer_area = ui!")
            .expect("composer column");
        let col_style = &COMPOSER_RS[col_start..];
        let col_style = &col_style[..col_style.find("}) {").expect("composer column style end")];
        assert!(
            !col_style.contains("flex_shrink"),
            "the composer column must not pin flex_shrink: it has to shrink with the keyboard-resized viewport"
        );
        assert!(
            !col_style.contains("height: Some(px("),
            "the composer column must not pin a fixed height"
        );
        let bar_start = COMPOSER_RS
            .find("let composer_style = StyleRules")
            .expect("composer bar style");
        let bar_style = &COMPOSER_RS[bar_start..];
        let bar_style = &bar_style[..bar_style.find("};").expect("composer bar style end")];
        assert!(
            bar_style.contains("flex_shrink: Some(grow(0.0))"),
            "the composer bar must not shrink: the message list gives way instead"
        );
        assert!(
            bar_style.contains("min_height: Some(px(48.0))"),
            "the composer bar keeps its 48px height above the keyboard"
        );
    }
}