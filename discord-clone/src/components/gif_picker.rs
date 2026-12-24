//! The GIF picker of a message box: a search field over two columns of GIFs,
//! Giphy's trending ones until something is typed. The caller sends the one
//! that is pressed.
//!
//! The answers come from `discord_server::gifs::gif_search`, which talks to
//! Giphy on the server (the API key never reaches the browser) and caches
//! them. A search waits until the typing pauses (`DEBOUNCE_MS`), so that a
//! development key's 100 calls an hour are not spent one keystroke at a time,
//! and only the answer to the newest question counts.

use std::cell::Cell;
use std::rc::Rc;

use discord_server::gifs::{Gif, GifPage};
use runtime_core::{
    after_ms_detached, component, memo, pressable, rx, signal, ui, Element, IntoElement, Position, ScopeAlive, Signal,
    StyleRules,
};

use crate::avatar_chip::grow;
use crate::hint::{Hint, HintPlace};
use crate::picker_card::{list_width, PickerCard};
use crate::skeleton::{Skeleton, SkeletonKind};
use crate::style_helpers::{pct, px};
use crate::styles::{
    GifColumn, GifColumns, GifCredit, GifCreditText, GifList, GifTileBox, GifTilePicture, GIF_GAP_PX, PICKER_PAD_PX,
};
use crate::text_button::{ButtonKind, ButtonSize, TextButton};

const DEBOUNCE_MS: i32 = 400;

/// The width of a column in a list this wide: two of them and a gap stand
/// inside the padding.
fn column_width(list: f32) -> f32 {
    (list - 2.0 * PICKER_PAD_PX - GIF_GAP_PX) / 2.0
}

/// Split `gifs` into two columns, each GIF going to the shorter one, with the
/// height it has when it is `col_w` wide.
fn masonry(gifs: &[Gif], col_w: f32) -> [Vec<(Gif, f32)>; 2] {
    let mut cols: [Vec<(Gif, f32)>; 2] = [Vec::new(), Vec::new()];
    let mut heights = [0.0f32; 2];
    for g in gifs {
        let h = (g.preview_height as f32 * col_w / g.preview_width.max(1) as f32).clamp(60.0, 360.0);
        let c = if heights[0] <= heights[1] { 0 } else { 1 };
        heights[c] += h + GIF_GAP_PX;
        cols[c].push((g.clone(), h));
    }
    cols
}

/// One tile of a column. Giphy can repeat a GIF on another page, so its key
/// has its place too.
#[derive(Clone, PartialEq)]
struct Tile {
    key: String,
    gif: Gif,
    /// Its width in heights.
    ratio: f32,
}

/// What the server has answered so far.
#[derive(Clone, PartialEq, Default)]
struct Results {
    gifs: Vec<Gif>,
    /// Where the next page begins, if there is one.
    next: Option<u32>,
    /// An answer is on its way.
    asking: bool,
    /// Why the first page did not come.
    trouble: Option<String>,
}

/// What the card has to show.
#[derive(Clone, Debug, PartialEq)]
enum Found {
    Coming,
    Lost(String),
    Nothing,
    Gifs,
}

impl Results {
    fn found(&self) -> Found {
        match &self.trouble {
            _ if !self.gifs.is_empty() => Found::Gifs,
            _ if self.asking => Found::Coming,
            Some(why) => Found::Lost(why.clone()),
            None => Found::Nothing,
        }
    }
}

/// Ask the server for the page of `query` at `offset`: the first one takes the
/// place of what is there, another one is added to it. `newest` counts the
/// questions.
fn ask(alive: &ScopeAlive, query: String, offset: u32, results: Signal<Results>, newest: Signal<u32>) {
    let mine = newest.get() + 1;
    newest.set(mine);
    results.update(|now| Results { asking: true, ..if offset == 0 { Results::default() } else { now.clone() } });
    runtime_core::spawn_then_in(alive, crate::backend::gif_search(query, offset), move |answer| {
        if newest.get() != mine {
            return;
        }
        let mut now = Results { asking: false, ..results.get() };
        match answer {
            Ok(GifPage { gifs, next_offset }) => {
                now.gifs.extend(gifs);
                now.next = next_offset;
            }
            Err(why) if offset == 0 => now.trouble = Some(why),
            // The button for the page is still there.
            Err(why) => crate::toast::failed(why),
        }
        results.set(now);
    });
}

#[component]
pub fn GifPicker(on_pick: Option<Rc<dyn Fn(Gif)>>) -> Element {
    let query = signal(String::new());
    // The first page is asked for at once.
    let results = signal(Results { asking: true, ..Results::default() });
    let newest = signal(0u32);

    let alive = ScopeAlive::current();
    let search: Rc<dyn Fn(u32)> = Rc::new(move |offset| ask(&alive, query.get().trim().to_string(), offset, results, newest));
    let opened = Cell::new(false);
    let typed = search.clone();
    runtime_core::effect!({
        query.get();
        let (typed, opened) = (typed.clone(), opened.replace(true));
        runtime_core::untrack(move || {
            if !opened {
                typed(0);
                return;
            }
            let mine = newest.get() + 1;
            newest.set(mine);
            after_ms_detached(DEBOUNCE_MS, move || {
                if newest.is_alive() && newest.get() == mine {
                    typed(0);
                }
            });
        });
    });

    let found = memo(move || results.with(Results::found));
    let more = memo(move || results.with(|results| results.next));
    let asking = memo(move || results.with(|results| results.asking));
    let pick: Rc<dyn Fn(Gif)> = on_pick.unwrap_or_else(|| Rc::new(|_| {}));
    let col_w = column_width(list_width());
    let column = move |nth: usize| {
        memo(move || -> Vec<Tile> {
            let columns = results.with(|results| masonry(&results.gifs, col_w));
            let tile = |(n, (gif, height)): (usize, &(Gif, f32))| Tile { key: format!("{n}:{}", gif.id), gif: gif.clone(), ratio: col_w / height };
            columns[nth].iter().enumerate().map(tile).collect()
        })
    };
    let (left, right) = (column(0), column(1));

    let (now, again) = (search.clone(), search.clone());
    ui! {
        PickerCard(
            test_id = "gif-picker",
            search_id = "gif-search-input",
            placeholder = "Search GIPHY",
            query = query,
            on_enter = move || now(0),
        ) {
            scroll_view(style = StyleRules { flex_grow: Some(grow(1.0)), min_height: Some(px(0.0)), ..Default::default() }) {
                match found.get() {
                    Found::Coming => { Skeleton(kind = SkeletonKind::Gifs) },
                    Found::Lost(why) => {{
                        let (why, again) = (why.clone(), again.clone());
                        ui! {
                            Hint(text = why, place = HintPlace::Top) {
                                TextButton(
                                    test_id = "gifs-again",
                                    label = "Try Again",
                                    kind = ButtonKind::Secondary,
                                    size = ButtonSize::Small,
                                    on_press = move || again(0),
                                )
                            }
                        }
                    }},
                    Found::Nothing => { Hint(text = "No GIFs match that search.", place = HintPlace::Top) },
                    Found::Gifs => {{
                        let (pick, search) = (pick.clone(), search.clone());
                        let other = pick.clone();
                        ui! {
                            view(style = GifList()) {
                                view(style = GifColumns()) {
                                    view(style = GifColumn()) {
                                        for tile in left, key = tile.key.clone() {
                                            GifTile(gif = tile.gif, ratio = tile.ratio, on_pick = pick.clone())
                                        }
                                    }
                                    view(style = GifColumn()) {
                                        for tile in right, key = tile.key.clone() {
                                            GifTile(gif = tile.gif, ratio = tile.ratio, on_pick = other.clone())
                                        }
                                    }
                                }
                                match more.get() {
                                    None => {},
                                    Some(next) => {{
                                        let (next, search) = (*next, search.clone());
                                        ui! {
                                            TextButton(
                                                test_id = "gifs-more",
                                                label = rx!(if asking.get() { "Loading…" } else { "Load More" }.to_string()),
                                                kind = ButtonKind::Secondary,
                                                disabled = asking,
                                                on_press = move || search(next),
                                            )
                                        }
                                    }},
                                }
                            }
                        }
                    }},
                }
            }
            // Giphy asks for this line.
            view(style = GifCredit()) {
                text(style = GifCreditText()) { "Powered by GIPHY" }
            }
        }
    }
}

/// A GIF as wide as its column.
#[component]
fn GifTile(
    #[prop(required)] gif: Gif,
    #[prop(static)] ratio: f32,
    #[prop(required)] on_pick: Rc<dyn Fn(Gif)>,
) -> Element {
    let name = if gif.title.is_empty() { "GIF".to_string() } else { gif.title.clone() };
    let picture = ui! { image(src = gif.preview_url.clone(), alt = name, style = GifTilePicture()) };
    let tile = pressable(vec![picture], move || on_pick(gif.clone())).with_style(GifTileBox()).test_id("gif-tile").into_element();
    ui! {
        view(style = StyleRules {
            position: Some(Position::Relative),
            width: Some(pct(100.0)),
            aspect_ratio: Some(ratio),
            ..Default::default()
        }) { tile }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gif(w: u32, h: u32) -> Gif {
        Gif {
            id: format!("{w}x{h}"),
            title: String::new(),
            preview_url: String::new(),
            preview_width: w,
            preview_height: h,
            url: String::new(),
            width: w,
            height: h,
        }
    }

    #[test]
    fn masonry_fills_the_shorter_column() {
        // A tall GIF goes left; the next two both fit under it on the right.
        let col_w = column_width(420.0);
        let cols = masonry(&[gif(100, 300), gif(200, 100), gif(200, 100)], col_w);
        assert_eq!(cols[0].len(), 1);
        assert_eq!(cols[1].len(), 2);
        assert!((cols[1][0].1 - col_w / 2.0).abs() < 0.5);
    }
}
