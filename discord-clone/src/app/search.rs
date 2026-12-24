//! The header search box: Enter runs `search_messages` over the active
//! server (with `from:` / `in:` / `has:` … filters, see
//! `discord_server::search`) and lists the results in a dropdown; clicking a
//! result jumps to the message.

use crate::icon_button::{IconButton, IconButtonSize};
use crate::styles::{SearchHit, SearchHitText, SearchHitTextPart};
use crate::text_button::{ButtonKind, ButtonSize, TextButton};
use crate::theme;
use crate::backend::SearchPage;
use super::*;

// Only the filters idea-chat's search answers: `mentions:`, `has:`, `pinned:`
// and the date filters are refused by the backend (`impl_stubs.rs`), so they
// are not advertised.
const FILTER_TIPS: &str = "Filters: from:user  in:channel";

#[cfg(target_arch = "wasm32")]
fn tz_offset_minutes() -> i64 {
    -(js_sys::Date::new_0().get_timezone_offset() as i64)
}

#[cfg(not(target_arch = "wasm32"))]
fn tz_offset_minutes() -> i64 {
    0
}

/// One result row in the search dropdown: channel + timestamp meta, author,
/// body excerpt, and a click that jumps to the message and closes the dropdown.
// idealyst-lint-disable-next-line prefer-component -- a loop's row, made from a borrowed record
fn search_result_row(hit: &discord_server::search::SearchHit, on_jump: Rc<dyn Fn(i64, i64)>, results: Signal<Option<Search>>) -> Element {
    let jump = on_jump.clone();
    let (cid, mid) = (hit.channel_id, hit.message_id);
    let author = hit.author_display_name.clone().unwrap_or_else(|| hit.author_username.clone());
    let mut body = crate::reply_reference_strip::excerpt_text(&hit.content);
    if body.chars().count() > 300 {
        body = body.chars().take(300).collect::<String>() + "…";
    }
    if body.is_empty() && hit.attachment_count > 0 {
        body = "(attachment)".to_string();
    }
    let meta = format!("#{}  ·  {}", hit.channel_name, super::time_fmt::format_full_when(hit.created_at / 1000));
    ui! {
        pressable(
            on_click = move || {
                jump(cid, mid);
                results.set(None);
            },
            style = SearchHit(),
            test_id = "search-hit",
        ) {
            text(style = SearchHitText().part(SearchHitTextPart::Place)) { meta }
            text(style = SearchHitText().part(SearchHitTextPart::Author)) { author }
            text(style = SearchHitText().part(SearchHitTextPart::Body)) { body }
        }
    }
}

thread_local! {
    /// How many searches have been asked for.
    static ASKED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// A search, as the results panel shows it from the moment it is asked for.
#[derive(Clone, Default, PartialEq)]
pub(super) struct Search {
    /// Tells it from the searches before it.
    number: u32,
    words: String,
    hits: Vec<discord_server::search::SearchHit>,
    /// Where the next page starts, while there may be one.
    next: Option<i64>,
    /// Whether a page is on its way.
    busy: bool,
    error: String,
}

impl Search {
    fn new(words: String) -> Self {
        let number = ASKED.with(|n| n.replace(n.get() + 1));
        Self { number, words, ..Default::default() }
    }

    /// The search with the page that was asked for. A message sent since the
    /// page before moves the hits along, so some of them can come again.
    fn answered(mut self, page: Result<SearchPage, String>) -> Self {
        self.busy = false;
        match page {
            Ok(page) => {
                for hit in page.hits {
                    if self.hits.iter().all(|h| h.message_id != hit.message_id) {
                        self.hits.push(hit);
                    }
                }
                self.next = page.next;
            }
            Err(e) => self.error = e,
        }
        self
    }

    fn heading(&self) -> String {
        match (self.hits.len(), self.next) {
            _ if !self.error.is_empty() => self.error.clone(),
            (0, _) if self.busy => "Searching…".to_string(),
            (0, None) => "No results".to_string(),
            (0, Some(_)) => "No results yet".to_string(),
            (1, None) => "1 result".to_string(),
            (n, None) => format!("{n} results"),
            (n, Some(_)) => format!("{n}+ results"),
        }
    }
}

/// Whether the results panel is open: it holds a search. This is the whole
/// close decision — every dismiss path (Escape, an outside click,
/// navigating away, opening Settings) closes the panel by clearing it.
fn panel_open(results: &Option<Search>) -> bool {
    results.is_some()
}

/// The search box for the server in `server`. `on_jump(channel_id,
/// message_id)` opens a result. `results` is the panel's shared state (the
/// `ShellState` signal `popups` registers): the dropdown is open while it
/// holds a search, and every close path — Escape here, and the popups
/// system's outside click, navigation and Settings there — clears it.
// idealyst-lint-disable-next-line prefer-component -- it takes the shell's own signals, none of them a live prop
pub(super) fn search_box(server: Signal<Option<i64>>, server_name: String, on_jump: Rc<dyn Fn(i64, i64)>, results: Signal<Option<Search>>) -> Element {
    // The placeholder names where search runs, per the backend's report:
    // on-device search says so ("searches this device"), `None` says off.
    let placeholder = memo(move ||
        Some(crate::backend::search_label(
            server_name.clone(),
            crate::backend::capabilities().search
        ))
    );
    let query = signal(String::new());
    // Shows `search` and asks for its next page. The answer counts while the
    // panel still shows that search.
    let run = move |search: Search| {
        let Some(server_id) = server.get() else { return };
        let (number, words, offset) = (search.number, search.words.clone(), search.next.unwrap_or(0));
        results.set(Some(Search { busy: true, error: String::new(), ..search }));
        runtime_core::spawn_then_in(
            &shell_alive(),
            crate::backend::search_messages(server_id, words, tz_offset_minutes(), offset),
            move |page| {
                if let Some(shown) = results.get().filter(|s| s.number == number) {
                    results.set(Some(shown.answered(page)));
                }
            },
        );
    };
    // The keys of an input method that is putting a word together are its own.
    let on_key = move |ev: &KeyEvent| match ev.key.as_str() {
        "Enter" if !ev.composing => {
            let words = query.get();
            if words.trim().is_empty() {
                results.set(None);
            } else {
                run(Search::new(words));
            }
            KeyOutcome::PreventDefault
        }
        "Escape" if !ev.composing => {
            if results.get().is_some() {
                popups::escape_used();
            }
            results.set(None);
            KeyOutcome::PreventDefault
        }
        _ => KeyOutcome::Default,
    };

    let dropdown = switch(
        move || results.get(),
        move |found: &Option<Search>| {
            if !panel_open(found) {
                return ui! { view(style = StyleRules { width: Some(px(0.0)), height: Some(px(0.0)), ..Default::default() }) {} };
            }
            let search = found.clone().unwrap_or_default();
            let heading = search.heading();
            let hits = search.hits.clone();
            let muted = |size: f32| StyleRules { font_size: Some(px(size)), color: Some(col(theme::TEXT_MUTED)), ..Default::default() };
            let jump_fn = on_jump.clone();
            let tips = (hits.is_empty() && !search.busy && search.error.is_empty()).then(|| {
                ui! { text(style = muted(12.0)) { FILTER_TIPS.to_string() } }
            });
            let more = search.next.is_some().then(|| {
                let busy = search.busy;
                ui! {
                    TextButton(
                        label = if busy { "Loading…".to_string() } else { "Load more".to_string() },
                        kind = ButtonKind::Secondary,
                        size = ButtonSize::Small,
                        disabled = busy,
                        on_press = move || run(search.clone()),
                    )
                }
            });
            ui! {
                view(style = StyleRules {
                    position: Some(Position::Absolute),
                    top: Some(px(34.0)),
                    right: Some(px(0.0)),
                    width: Some(px(420.0f32.min(viewport_size().peek().width - 24.0))),
                    max_height: Some(px(520.0)),
                    flex_direction: Some(FlexDirection::Column),
                    background: Some(col(theme::BG_SECONDARY)),
                    shadow: Some(runtime_core::Shadow { x: 0.0, y: 8.0, blur: 24.0, color: col(theme::SHADOW) }),
                    // The shared popup level (`popups::POPUP_Z`).
                    z_index: Some(60),
                    overflow: Some(Overflow::Hidden),
                    ..rounded(8.0)
                }) {
                    view(style = StyleRules {
                        flex_direction: Some(FlexDirection::Row),
                        align_items: Some(AlignItems::Center),
                        justify_content: Some(JustifyContent::SpaceBetween),
                        height: Some(px(40.0)),
                        padding_left: Some(px(16.0)),
                        padding_right: Some(px(12.0)),
                        ..Default::default()
                    }) {
                        text(style = StyleRules {
                            font_size: Some(px(13.0)),
                            font_weight: Some(FontWeight::SemiBold),
                            color: Some(col(theme::TEXT_MUTED)),
                            ..Default::default()
                        }) { heading }
                        IconButton(
                            test_id = "search-close",
                            label = "Close Search",
                            glyph = icons_lucide::X,
                            size = IconButtonSize::Small,
                            on_press = move || results.set(None),
                        )
                    }
                    scroll_view(style = StyleRules { flex_shrink: Some(grow(1.0)), ..Default::default() }) {
                        view(style = StyleRules {
                            flex_direction: Some(FlexDirection::Column),
                            gap: Some(px(8.0)),
                            padding_left: Some(px(12.0)),
                            padding_right: Some(px(12.0)),
                            padding_bottom: Some(px(12.0)),
                            ..Default::default()
                        }) {
                            for hit in hits.iter(), key = hit.message_id {
                                { search_result_row(hit, jump_fn.clone(), results.clone()) }
                            }
                            if let Some(el) = tips {
                                el
                            }
                            if let Some(el) = more {
                                el
                            }
                        }
                    }
                }
            }
        },
    );

    ui! {
        view(style = move || StyleRules {
            position: Some(Position::Relative),
            // Above the layer that a press closes the panel with: the box goes on with the search.
            z_index: panel_open(&results.get()).then_some(60),
            // A phone shows it alone in the header (in place of the channel title), so it takes the whole row there.
            width: (!super::mobile::is_phone()).then(|| px(220.0)),
            flex_grow: super::mobile::is_phone().then(|| grow(1.0)),
            flex_shrink: Some(grow(0.0)),
            ..Default::default()
        }) {
            view(style = StyleRules {
                flex_direction: Some(FlexDirection::Row),
                align_items: Some(AlignItems::Center),
                height: Some(px(28.0)),
                padding_left: Some(px(8.0)),
                padding_right: Some(px(8.0)),
                gap: Some(px(6.0)),
                background: Some(theme::well()),
                ..rounded(4.0)
            }) {
                text_input(
                    value = query,
                    on_change = move |v: String| query.set(v),
                    placeholder_reactive = placeholder.read_only(),
                    test_id = "message-search",
                    style = StyleRules {
                        // Zero basis: the input takes the room left beside the
                        // icon instead of its intrinsic width.
                        width: Some(px(0.0)),
                        flex_grow: Some(grow(1.0)),
                        background: Some(col("transparent")),
                        font_size: Some(px(13.0)),
                        color: Some(col(theme::TEXT_STRONG)),
                        ..borderless_input()
                    },
                )
                .on_key_down(on_key)
                icon(icons_lucide::SEARCH).color(|| theme::live(theme::TEXT_MUTED)).size(14.0)
            }
            dropdown
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The panel closes on Escape, an outside click, navigating to Home or
    /// another channel, and opening Settings. Escape clears the results in
    /// the box's own key handler; the other three are presses the shared
    /// popups system's click-outside layer turns into the same clear,
    /// because the results signal is registered with `popups::dropdowns`.
    /// Every one of those paths ends with the search cleared, and the
    /// panel is open exactly while it holds one — so each closes it.
    #[test]
    fn panel_close_triggers() {
        // Open while it holds a search...
        assert!(panel_open(&Some(Search::default())));
        // ...and closed as soon as a dismiss clears it.
        assert!(!panel_open(&None));
    }

    fn page(ids: &[i64], next: Option<i64>) -> Result<SearchPage, String> {
        let hits = ids.iter().map(|id| discord_server::search::SearchHit {
            message_id: *id,
            channel_id: 1,
            channel_name: String::new(),
            author_id: 1,
            author_username: String::new(),
            author_display_name: None,
            author_avatar: None,
            content: String::new(),
            created_at: 0,
            attachment_count: 0,
        });
        Ok(SearchPage { hits: hits.collect(), next })
    }

    #[test]
    fn a_later_page_adds_only_new_hits() {
        let search = Search::new("cat".to_string()).answered(page(&[9, 8], Some(25)));
        assert_eq!(search.heading(), "2+ results");
        // A message sent in between has moved 8 to the second page.
        let search = search.answered(page(&[8, 7], None));
        assert_eq!(search.hits.iter().map(|h| h.message_id).collect::<Vec<_>>(), [9, 8, 7]);
        assert_eq!(search.heading(), "3 results");
    }

    #[test]
    fn a_page_that_fails_keeps_the_hits_and_the_next_page() {
        let search = Search::new("cat".to_string()).answered(page(&[9], Some(25)));
        let search = search.answered(Err("no".to_string()));
        assert_eq!((search.hits.len(), search.next, search.heading().as_str()), (1, Some(25), "no"));
    }
}
