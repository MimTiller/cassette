//! The sticker picker of a message box: a search field over the stickers of
//! every server the user is in, the open server's first, each server's under
//! its name. The caller sends the one that is pressed.

use std::rc::Rc;

use runtime_core::{component, memo, signal, ui, Element, ObjectFit, Signal, StyleRules};

use crate::avatar_chip::grow;
use crate::backend::Sticker;
use crate::hint::{Hint, HintPlace};
use crate::picker_card::{PickerCard, PickerTitle};
use crate::picture::{NameTile, Picture};
use crate::style_helpers::px;
use crate::styles::{
    PickerFoot, PickerFootName, StickerGrid, StickerGroup, StickerTileBox, StickerTileBoxMarked, STICKER_FACE_PX,
};

/// One server's stickers, as the picker lists them.
#[derive(Clone, PartialEq)]
struct Group {
    server_id: i64,
    name: String,
    stickers: Vec<Sticker>,
}

/// Whether `s` matches the lower-cased search `q` (empty matches all).
fn matches(s: &Sticker, q: &str) -> bool {
    q.is_empty()
        || s.name.to_lowercase().contains(q)
        || s.description.to_lowercase().contains(q)
        || s.related_emoji.to_lowercase().contains(q)
}

/// The groups in picker order: the open server first, then the rest as the
/// rail lists them; servers with no stickers are left out.
fn ordered(mut groups: Vec<Group>, current: Option<i64>) -> Vec<Group> {
    groups.retain(|g| !g.stickers.is_empty());
    if let Some(cur) = current {
        if let Some(i) = groups.iter().position(|g| g.server_id == cur) {
            let g = groups.remove(i);
            groups.insert(0, g);
        }
    }
    groups
}

#[component]
pub fn StickerPicker(on_pick: Option<Rc<dyn Fn(Sticker)>>) -> Element {
    let query = signal(String::new());
    // `None` until every server was asked.
    let groups: Signal<Option<Vec<Group>>> = signal(None);
    let current = crate::mentions::server_id();
    runtime_core::spawn_then_in(
        &runtime_core::ScopeAlive::current(),
        async move {
            let mut groups = Vec::new();
            for server in crate::backend::list_servers().await.unwrap_or_default() {
                let stickers = crate::backend::list_stickers(server.id).await.unwrap_or_default();
                groups.push(Group { server_id: server.id, name: server.name, stickers });
            }
            groups
        },
        move |found| groups.set(Some(ordered(found, current))),
    );

    let shown = memo(move || -> Vec<Group> {
        let typed = query.get().trim().to_lowercase();
        let found = groups.get().unwrap_or_default().into_iter();
        found
            .map(|group| Group { stickers: group.stickers.into_iter().filter(|s| matches(s, &typed)).collect(), ..group })
            .filter(|group| !group.stickers.is_empty())
            .collect()
    });
    let nothing = memo(move || {
        if groups.with(Option::is_none) || !shown.with(Vec::is_empty) {
            ""
        } else if query.with(|typed| typed.trim().is_empty()) {
            "No stickers yet. Server admins can add them in Server Settings → Stickers."
        } else {
            "No stickers match that search."
        }
    });
    // What Enter takes.
    let first = memo(move || {
        let searching = !query.with(|typed| typed.trim().is_empty());
        shown.with(|groups| groups.first().filter(|_| searching).and_then(|group| group.stickers.first().cloned()))
    });
    // The sticker under the pointer, or the last one that was.
    let pointed: Signal<Option<Sticker>> = signal(None);
    let named = memo(move || {
        let first = || shown.with(|groups| groups.first().and_then(|group| group.stickers.first().cloned()));
        pointed.get().or_else(first).map(|sticker| sticker.name).unwrap_or_default()
    });
    runtime_core::effect!({
        query.get();
        runtime_core::untrack(move || pointed.set(None));
    });

    let pick: Rc<dyn Fn(Sticker)> = on_pick.unwrap_or_else(|| Rc::new(|_| {}));
    let pick_first = {
        let pick = pick.clone();
        move || {
            if let Some(sticker) = first.get() {
                pick(sticker);
            }
        }
    };
    ui! {
        PickerCard(
            test_id = "sticker-picker",
            search_id = "sticker-search-input",
            placeholder = "Search stickers",
            query = query,
            on_enter = pick_first,
        ) {
            scroll_view(style = StyleRules { flex_grow: Some(grow(1.0)), min_height: Some(px(0.0)), ..Default::default() }) {
                if !nothing.get().is_empty() {
                    Hint(text = nothing.get(), place = HintPlace::Top)
                }
                for group in shown, key = group.server_id {
                    {
                        let pick = pick.clone();
                        let (server, name) = (group.server_id, group.name);
                        let stickers = memo(move || {
                            shown.with(|groups| groups.iter().find(|g| g.server_id == server).map(|g| g.stickers.clone()).unwrap_or_default())
                        });
                        ui! {
                            view(style = StickerGroup()) {
                                PickerTitle(name = name)
                                view(style = StickerGrid()) {
                                    for sticker in stickers, key = sticker.id {
                                        StickerTile(sticker = sticker, first = first, pointed = pointed, on_pick = pick.clone())
                                    }
                                }
                            }
                        }
                    }
                }
            }
            view(style = PickerFoot()) {
                text(style = PickerFootName()) { move || named.get() }
            }
        }
    }
}

#[component]
fn StickerTile(
    #[prop(required)] sticker: Sticker,
    #[prop(required)] first: runtime_core::Memo<Option<Sticker>>,
    #[prop(required)] pointed: Signal<Option<Sticker>>,
    #[prop(required)] on_pick: Rc<dyn Fn(Sticker)>,
) -> Element {
    let name = sticker.name.clone();
    let picture = ui! {
        Picture(
            test_id = "sticker-picture",
            src = sticker.image.clone(),
            alt = sticker.name.clone(),
            style = StyleRules {
                width: Some(px(STICKER_FACE_PX)),
                height: Some(px(STICKER_FACE_PX)),
                object_fit: Some(ObjectFit::Contain),
                ..Default::default()
            },
            instead = move || ui! { NameTile(name = name.clone(), size = STICKER_FACE_PX) },
        )
    };
    let id = sticker.id;
    let marked = runtime_core::rx!(if first.with(|first| first.as_ref().is_some_and(|first| first.id == id)) {
        StickerTileBoxMarked::Yes
    } else {
        StickerTileBoxMarked::No
    });
    let under = sticker.clone();
    ui! {
        pressable(
            on_click = move || on_pick(sticker.clone()),
            preserves_focus = true,
            on_hover = move |over| {
                if over {
                    pointed.set(Some(under.clone()));
                }
            },
            style = StickerTileBox().marked(marked),
            test_id = "sticker-tile",
        ) {
            picture
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sticker(id: i64, server_id: i64, name: &str, description: &str, related: &str) -> Sticker {
        Sticker {
            id,
            server_id,
            name: name.to_string(),
            description: description.to_string(),
            related_emoji: related.to_string(),
            image: format!("/media/{id}.png"),
        }
    }


    #[test]
    fn search_matches_name_description_and_related_emoji() {
        let s = sticker(1, 1, "Wave", "a friendly hello", "👋");
        assert!(matches(&s, ""));
        assert!(matches(&s, "wav"));
        assert!(matches(&s, "hello"));
        assert!(matches(&s, "👋"));
        assert!(!matches(&s, "cat"));
    }

    #[test]
    fn the_open_server_comes_first_and_empty_servers_drop_out() {
        let g = |id: i64, n: usize| Group {
            server_id: id,
            name: format!("S{id}"),
            stickers: (0..n as i64).map(|i| sticker(id * 10 + i, id, "x", "", "🙂")).collect(),
        };
        let out = ordered(vec![g(1, 1), g(2, 0), g(3, 2)], Some(3));
        assert_eq!(out.iter().map(|g| g.server_id).collect::<Vec<_>>(), vec![3, 1]);
    }
}
