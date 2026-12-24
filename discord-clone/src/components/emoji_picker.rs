//! The emoji picker: a search field over the emoji in their sections, with a
//! button for each section beside them and the name of the emoji under the
//! pointer below them.
//!
//! A message box and the button for a reaction open it, each in its own place,
//! and get what was picked through `on_pick`.
//!
//! There are close to two thousand emoji, so the page only has the lines in
//! view and a few around them. The height of every line is known, and with it
//! the place of every section: the button of a section goes there, and the
//! title of the section in view stays at the top.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use icons_lucide::{
    APPLE, CAR, CLOCK, FLAG, GAMEPAD_2, HAND, HEART, LEAF, LIGHTBULB, SEARCH_X, SMILE, STAR,
};
use runtime_core::primitives::flat_list::{ItemSize, VirtualizerHandle};
use runtime_core::primitives::portal::ElementSide;
use runtime_core::{
    component, memo, rx, signal, ui, Element, FlexDirection, IconData, Ref, Signal, StyleRules,
};
use runtime_vocabulary::builders::virtualizer;

use crate::avatar_chip::grow;
use crate::emoji_autocomplete::{matching, EmojiSuggestion};
use crate::emoji_data;
use crate::hint::{Hint, HintPlace};
use crate::icon_button::{IconButton, IconButtonSize};
use crate::picker_card::{list_width, PickerCard, PickerTitle};
use crate::style_helpers::px;
use crate::styles::{
    EmojiCellBox, EmojiCellBoxMarked, EmojiLines, EmojiPane, EmojiPinned, EmojiRail, PickerBody, PickerFoot,
    PickerFootFace, PickerFootName, EMOJI_CELL_PX, EMOJI_RAIL_PX, PICKER_EDGE_PX, PICKER_TITLE_PX,
};

/// The two sections that are not one of Unicode's categories.
const RECENT: &str = "Recently Used";
const OWN: &str = "This Server";

/// The least space between two emoji of a line, and that between two lines.
const GAP_PX: f32 = 4.0;
const LINE_PX: f32 = EMOJI_CELL_PX + GAP_PX;
/// The size of an emoji in its cell, and in the line under the list.
const FACE_PX: f32 = 34.0;
const FOOT_FACE_PX: f32 = 28.0;
/// As much of the list as is drawn above and below what is in view, in heights
/// of the list.
const OVERSCAN: f32 = 0.5;
/// How many emoji picked lately are remembered.
const RECENT_CAP: usize = 16;

/// The drawing on a section's button.
fn glyph_of(section: &str) -> IconData {
    match section {
        RECENT => CLOCK,
        OWN => STAR,
        "People & Body" => HAND,
        "Animals & Nature" => LEAF,
        "Food & Drink" => APPLE,
        "Activities" => GAMEPAD_2,
        "Travel & Places" => CAR,
        "Objects" => LIGHTBULB,
        "Symbols" => HEART,
        "Flags" => FLAG,
        _ => SMILE,
    }
}

/// The emoji picked lately, newest first, with a `:` between them.
const KEY_RECENT: &str = "emoji_recent";

fn load_recent() -> Vec<EmojiSuggestion> {
    let kept = crate::auth::store().get_now(KEY_RECENT).ok().flatten().unwrap_or_default();
    kept.split(':').filter_map(emoji_data::find).map(EmojiSuggestion::from).collect()
}

/// Put `glyph` in front of the emoji picked lately.
fn remember(glyph: &str) {
    let before = load_recent().into_iter().map(|emoji| emoji.token()).filter(|other| other != glyph);
    let now: Vec<String> = std::iter::once(glyph.to_string()).chain(before).take(RECENT_CAP).collect();
    let _ = crate::auth::store().set_now(KEY_RECENT, &now.join(":"));
}

/// One line of the list.
#[derive(Clone, Debug, PartialEq, Hash)]
enum Line {
    Title(&'static str),
    Emoji {
        /// The same emoji can stand in two sections.
        section: &'static str,
        emoji: Vec<EmojiSuggestion>,
        /// Its first emoji is the one that Enter takes.
        marked: bool,
    },
}

impl Line {
    fn height(&self) -> f32 {
        match self {
            Line::Title(_) => PICKER_TITLE_PX,
            Line::Emoji { .. } => LINE_PX,
        }
    }

    /// Two lines with the same key show the same.
    fn key(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.hash(&mut hasher);
        hasher.finish()
    }
}

/// How many emoji stand in a line with this much room, and the space between
/// two of them.
fn columns(room: f32) -> (usize, f32) {
    let count = (((room + GAP_PX) / (EMOJI_CELL_PX + GAP_PX)) as usize).max(2);
    (count, (room - count as f32 * EMOJI_CELL_PX) / (count - 1) as f32)
}

/// Which emoji there are to pick from.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum EmojiSet {
    /// Unicode's.
    #[default]
    Plain,
    /// Unicode's, and the open server's own.
    Server,
    /// Those that can be a reaction. The server takes none with a letter or a
    /// digit in it, which leaves out the `<:name:id>` of a server's own and the
    /// keycaps.
    Reaction,
}

impl EmojiSet {
    fn has(self, emoji: &EmojiSuggestion) -> bool {
        match self {
            Self::Plain => !emoji.is_custom(),
            Self::Server => true,
            Self::Reaction => !emoji.token().contains(|c: char| c.is_ascii_alphanumeric()),
        }
    }
}

type Section = (&'static str, Vec<EmojiSuggestion>);

/// The sections of the list, without those that have no emoji.
fn sections(recent: &[EmojiSuggestion], own: &[EmojiSuggestion], set: EmojiSet) -> Vec<Section> {
    let categories = emoji_data::CATEGORIES.iter().map(|c| (c.label, c.emojis.iter().map(EmojiSuggestion::from).collect()));
    let all = [(RECENT, recent.to_vec()), (OWN, own.to_vec())].into_iter().chain(categories);
    all.map(|(name, emoji): Section| (name, emoji.into_iter().filter(|emoji| set.has(emoji)).collect::<Vec<_>>()))
        .filter(|(_, emoji)| !emoji.is_empty())
        .collect()
}

/// The lines of all sections, each under its title.
fn lines_of(sections: &[Section], columns: usize) -> Vec<Line> {
    let mut lines = Vec::new();
    for (section, emoji) in sections {
        lines.push(Line::Title(section));
        lines.extend(emoji.chunks(columns).map(|emoji| Line::Emoji { section, emoji: emoji.to_vec(), marked: false }));
    }
    lines
}

/// The lines of what a search finds, the server's own emoji first.
fn lines_for(typed: &str, own: &[EmojiSuggestion], set: EmojiSet, columns: usize) -> Vec<Line> {
    let typed = typed.trim().to_lowercase();
    let mut found: Vec<EmojiSuggestion> =
        own.iter().filter(|emoji| emoji.name().to_lowercase().contains(&typed)).cloned().collect();
    found.extend(matching(&typed).into_iter().map(EmojiSuggestion::from));
    found.retain(|emoji| set.has(emoji));
    let line = |(i, emoji): (usize, &[EmojiSuggestion])| Line::Emoji { section: "", emoji: emoji.to_vec(), marked: i == 0 };
    found.chunks(columns).enumerate().map(line).collect()
}

/// How far down the title of `section` stands.
fn top_of(lines: &[Line], section: &str) -> Option<f32> {
    let title = lines.iter().position(|line| matches!(line, Line::Title(name) if *name == section))?;
    Some(lines[..title].iter().map(Line::height).sum())
}

/// The section at the top of a list that is scrolled by `offset`. A browser
/// rounds an offset to its own pixels.
fn section_at(lines: &[Line], offset: f32) -> Option<&'static str> {
    let mut top = 0.0;
    let mut section = None;
    for line in lines {
        if section.is_some() && top > offset + 1.0 {
            break;
        }
        if let Line::Title(name) = line {
            section = Some(*name);
        }
        top += line.height();
    }
    section
}

/// The first emoji of the list.
fn first(lines: &[Line]) -> Option<EmojiSuggestion> {
    lines.iter().find_map(|line| match line {
        Line::Title(_) => None,
        Line::Emoji { emoji, .. } => emoji.first().cloned(),
    })
}

/// `on_pick` gets the text of the picked emoji: the emoji itself, or the
/// `<:name:id>` of one of the server's own.
#[component]
pub fn EmojiPicker(
    on_pick: Option<Rc<dyn Fn(String)>>,
    #[prop(static)] set: EmojiSet,
) -> Element {
    let query = signal(String::new());
    let searching = memo(move || !query.with(|typed| typed.trim().is_empty()));
    let recent = load_recent();
    let own = memo(move || -> Vec<EmojiSuggestion> {
        crate::mentions::revision();
        crate::custom_emoji::list().into_iter().map(EmojiSuggestion::from).collect()
    });
    let sections = memo(move || own.with(|own| sections(&recent, own, set)));
    let names = memo(move || sections.with(|sections| sections.iter().map(|(name, _)| *name).collect::<Vec<_>>()));

    let (columns, gap) = columns(list_width() - EMOJI_RAIL_PX - PICKER_EDGE_PX);
    let lines = memo(move || {
        if searching.get() {
            own.with(|own| lines_for(&query.get(), own, set, columns))
        } else {
            sections.with(|sections| lines_of(sections, columns))
        }
    });
    let nothing = memo(move || lines.with(Vec::is_empty));

    let list: Ref<VirtualizerHandle> = Ref::new();
    let offset = signal(0.0f32);
    let current = memo(move || lines.with(|lines| section_at(lines, offset.get())));

    // The emoji under the pointer, or the last one that was.
    let pointed: Signal<Option<EmojiSuggestion>> = signal(None);
    let shown = memo(move || pointed.get().or_else(|| lines.with(|lines| first(lines))));

    let pick: Rc<dyn Fn(&EmojiSuggestion)> = Rc::new(move |emoji| {
        if let EmojiSuggestion::BuiltIn { glyph, .. } = emoji {
            remember(glyph);
        }
        if let Some(on_pick) = &on_pick {
            on_pick(emoji.token());
        }
    });
    let pick_first = {
        let pick = pick.clone();
        move || {
            if searching.get() {
                if let Some(emoji) = lines.with(|lines| first(lines)) {
                    pick(&emoji);
                }
            }
        }
    };

    // What a search finds is read from its beginning.
    runtime_core::effect!({
        query.get();
        runtime_core::untrack(move || {
            pointed.set(None);
            list.with(|list| list.scroll_to(0.0, 0.0));
        });
    });
    let go_to = move |section: &'static str| {
        let go = move || {
            if let Some(top) = lines.with(|lines| top_of(lines, section)) {
                list.with(|list| list.scroll_to(0.0, top));
            }
        };
        if searching.get() {
            // The sections are back once the field is empty.
            query.set(String::new());
            runtime_core::after_ms_detached(0, move || {
                if query.is_alive() {
                    go();
                }
            });
        } else {
            go();
        }
    };

    let rows = virtualizer(
        move || lines.with(Vec::len),
        move |i| lines.with(|lines| lines.get(i).map_or(i as u64, Line::key)),
        ItemSize::Known(Rc::new(move |i| lines.with(|lines| lines.get(i).map_or(0.0, Line::height)))),
        move |i| match lines.with(|lines| lines.get(i).cloned()) {
            None => ui! { view {} },
            Some(Line::Title(name)) => ui! { PickerTitle(name = name) },
            Some(Line::Emoji { emoji, marked, .. }) => {
                ui! { EmojiLine(emoji = emoji, marked = marked, gap = gap, pointed = pointed, on_pick = pick.clone()) }
            }
        },
    )
    .overscan(OVERSCAN)
    .content_inset_end(PICKER_EDGE_PX)
    .style(StyleRules { flex_grow: Some(grow(1.0)), flex_basis: Some(px(0.0)), min_height: Some(px(0.0)), ..Default::default() })
    .on_scroll(move |_, y| offset.set(y))
    .on_handle(move |handle| list.fill(handle))
    .build();

    let not_found = rx!(format!("No emoji is called \u{201c}{}\u{201d}.", query.get().trim()));
    ui! {
        PickerCard(
            test_id = "emoji-picker",
            search_id = "emoji-search-input",
            placeholder = "Find the perfect emoji",
            query = query,
            on_enter = pick_first,
        ) {
            view(style = PickerBody()) {
                view(style = EmojiRail()) {
                    for name in names, key = name {
                        IconButton(
                            test_id = "emoji-section",
                            label = name,
                            glyph = glyph_of(name),
                            size = IconButtonSize::Large,
                            side = ElementSide::Start,
                            active = rx!(current.get() == Some(name)),
                            open = rx!(current.get() == Some(name)),
                            on_press = move || go_to(name),
                        )
                    }
                }
                view(style = EmojiPane()) {
                    view(style = EmojiLines()) {
                        rows
                        if nothing.get() {
                            Hint(text = not_found.clone(), glyph = Some(SEARCH_X), place = HintPlace::Over)
                        }
                        match current.get() {
                            None => {},
                            Some(name) => {{
                                let name = *name;
                                ui! { view(style = EmojiPinned()) { PickerTitle(name = name) } }
                            }},
                        }
                    }
                    view(style = PickerFoot()) {
                        match shown.get() {
                            None => {},
                            Some(emoji) => {{
                                let (face, name) = (emoji.face(FOOT_FACE_PX), format!(":{}:", emoji.name()));
                                ui! {
                                    view(style = PickerFootFace()) { face }
                                    text(style = PickerFootName()) { name }
                                }
                            }},
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn EmojiLine(
    #[prop(required)] emoji: Vec<EmojiSuggestion>,
    #[prop(static)] marked: bool,
    #[prop(static)] gap: f32,
    #[prop(required)] pointed: Signal<Option<EmojiSuggestion>>,
    #[prop(required)] on_pick: Rc<dyn Fn(&EmojiSuggestion)>,
) -> Element {
    let cells: Vec<_> = emoji.into_iter().enumerate().collect();
    ui! {
        view(style = StyleRules {
            flex_direction: Some(FlexDirection::Row),
            column_gap: Some(px(gap)),
            padding_left: Some(px(PICKER_EDGE_PX)),
            ..Default::default()
        }) {
            for cell in cells, key = cell.0 {
                EmojiCell(emoji = cell.1, marked = marked && cell.0 == 0, pointed = pointed, on_pick = on_pick.clone())
            }
        }
    }
}

#[component]
fn EmojiCell(
    #[prop(required)] emoji: EmojiSuggestion,
    #[prop(static)] marked: bool,
    #[prop(required)] pointed: Signal<Option<EmojiSuggestion>>,
    #[prop(required)] on_pick: Rc<dyn Fn(&EmojiSuggestion)>,
) -> Element {
    let test_id = if emoji.is_custom() { "custom-emoji-cell" } else { "emoji-cell" };
    let (face, name, under) = (emoji.face(FACE_PX), format!(":{}:", emoji.name()), emoji.clone());
    ui! {
        pressable(
            on_click = move || on_pick(&emoji),
            preserves_focus = true,
            on_hover = move |over| {
                if over {
                    pointed.set(Some(under.clone()));
                }
            },
            style = EmojiCellBox().marked(if marked { EmojiCellBoxMarked::Yes } else { EmojiCellBoxMarked::No }),
            a11y_label = name,
            test_id = test_id,
        ) {
            face
        }
    }
}

thread_local! {
    static ANCHOR: std::cell::Cell<Option<(f32, f32)>> = const { std::cell::Cell::new(None) };
}

/// Remember where (window coordinates) the button that is opening the
/// reaction picker was pressed, so the picker can open beside it.
pub fn set_anchor(x: f32, y: f32) {
    ANCHOR.with(|a| a.set(Some((x, y))));
}

/// The last press `set_anchor` recorded, if any.
pub fn anchor() -> Option<(f32, f32)> {
    ANCHOR.with(|a| a.get())
}

/// Where a `w` x `h` picker card goes for a press at `at` in a `vw` x `vh`
/// window: to the left of the press (to the right when there is no room),
/// its top a little above the press, kept 8px inside the window.
pub fn place_card(at: (f32, f32), w: f32, h: f32, vw: f32, vh: f32) -> (f32, f32) {
    let (x, y) = at;
    let left = if x - w - 12.0 >= 8.0 { x - w - 12.0 } else { (x + 12.0).min(vw - w - 8.0) };
    let top = (y - 40.0).min(vh - h - 8.0).max(8.0);
    (left.max(8.0), top)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn own(name: &str) -> EmojiSuggestion {
        EmojiSuggestion::Custom { name: name.into(), id: 1, image: String::new() }
    }

    fn names(lines: &[Line]) -> Vec<&'static str> {
        lines.iter().filter_map(|line| if let Line::Title(name) = line { Some(*name) } else { None }).collect()
    }

    #[test]
    fn card_opens_beside_the_press_and_stays_inside() {
        // Room on the left: the card ends 12px left of the press.
        assert_eq!(place_card((1000.0, 300.0), 420.0, 440.0, 1600.0, 900.0), (568.0, 260.0));
        // Near the bottom: pulled up to fit.
        assert_eq!(place_card((1000.0, 880.0), 420.0, 440.0, 1600.0, 900.0), (568.0, 452.0));
        // Near the left edge: opens to the right instead.
        assert_eq!(place_card((100.0, 20.0), 420.0, 440.0, 1600.0, 900.0), (112.0, 8.0));
    }

    #[test]
    fn a_line_fills_the_room_it_has() {
        assert_eq!(columns(348.0), (8, 4.0));
        let (count, gap) = columns(298.0);
        assert_eq!(count, 6);
        assert!((count as f32 * EMOJI_CELL_PX + 5.0 * gap - 298.0).abs() < 0.01);
    }

    #[test]
    fn a_section_without_emoji_is_left_out() {
        let categories: Vec<_> = emoji_data::CATEGORIES.iter().map(|c| c.label).collect();
        assert_eq!(names(&lines_of(&sections(&[], &[], EmojiSet::Server), 8)), categories);
        let recent = [EmojiSuggestion::from(&emoji_data::CATEGORIES[0].emojis[2])];
        let all = lines_of(&sections(&recent, &[own("party")], EmojiSet::Server), 8);
        assert_eq!(names(&all)[..3], [RECENT, OWN, categories[0]]);
        let plain = lines_of(&sections(&recent, &[own("party")], EmojiSet::Plain), 8);
        assert_eq!(names(&plain)[..2], [RECENT, categories[0]]);
    }

    #[test]
    fn every_emoji_stands_in_its_section() {
        let all = lines_of(&sections(&[], &[], EmojiSet::Plain), 8);
        let shown: usize = all.iter().map(|line| if let Line::Emoji { emoji, .. } = line { emoji.len() } else { 0 }).sum();
        assert_eq!(shown, emoji_data::all_emojis().count());
    }

    #[test]
    fn the_top_of_a_section_is_where_the_list_shows_it() {
        let lines = lines_of(&sections(&[], &[], EmojiSet::Plain), 8);
        assert_eq!(top_of(&lines, "Smileys & People"), Some(0.0));
        for name in names(&lines) {
            let top = top_of(&lines, name).unwrap();
            assert_eq!(section_at(&lines, top), Some(name));
            // Half a pixel short of it after rounding.
            assert_eq!(section_at(&lines, top - 0.5), Some(name));
            assert_eq!(section_at(&lines, top + LINE_PX), Some(name));
        }
        assert_eq!(section_at(&lines, 1e9), Some("Flags"));
        assert_eq!(top_of(&lines, OWN), None);
    }

    #[test]
    fn a_search_has_the_servers_own_first_and_marks_one() {
        let found = lines_for("Heart", &[own("two_hearts_here"), own("party")], EmojiSet::Server, 8);
        assert_eq!(first(&found), Some(own("two_hearts_here")));
        assert!(names(&found).is_empty());
        assert_eq!(section_at(&found, 0.0), None);
        let marked = found.iter().filter(|line| matches!(line, Line::Emoji { marked: true, .. })).count();
        assert_eq!(marked, 1);
        assert!(lines_for("zzz_no_such_emoji_zzz", &[own("party")], EmojiSet::Server, 8).is_empty());
    }

    #[test]
    fn a_reaction_has_no_letter_or_digit() {
        let shown = |lines: &[Line]| -> Vec<String> {
            let emoji = lines.iter().filter_map(|line| if let Line::Emoji { emoji, .. } = line { Some(emoji) } else { None });
            emoji.flatten().map(|emoji| emoji.token()).collect()
        };
        let all = shown(&lines_of(&sections(&[], &[own("party")], EmojiSet::Reaction), 8));
        assert!(all.iter().any(|token| token == "👍"));
        assert!(!all.iter().any(|token| token == "1️⃣" || token.contains("party")));
        assert!(shown(&lines_for("party", &[own("party")], EmojiSet::Reaction, 8)).iter().all(|token| !token.contains("party")));
    }

    #[test]
    fn lines_that_show_something_else_have_another_key() {
        let lines = lines_of(&sections(&[], &[own("party")], EmojiSet::Server), 8);
        let mut keys: Vec<_> = lines.iter().map(Line::key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), lines.len());
    }
}
