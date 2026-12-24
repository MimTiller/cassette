//! `profile_effects` — the "Profile Effects" settings section: a preview card
//! and the pickers for its banner, the avatar decoration and the profile
//! effect. Every choice is free and saves straight away. The banner may also be
//! a picture of one's own. Also [`EffectOverlay`], which the profile card draws
//! its effect with.

use crate::app_icon::svg_data_url;
use crate::avatar_chip::{decoration_svg, decoration_url};
use crate::avatar_crop::Frame;
use crate::card_head::{banner_svg, banner_url, is_picture, RoomForBanner};
use crate::icon_button::Press;
use crate::picture_part::{ask_picture, NOTE};
use crate::profile_preview::ProfilePreview;
use crate::style_helpers::{pct, px};
use crate::styles::{
    PictureChoice, PictureChoiceFill, PictureChoiceWide, PictureFrame, PictureFrameWide, PictureGround,
    PictureGroundShape, PictureName, PictureNameTone, SettingsNote, SettingsPage,
};
use crate::theme;
use runtime_core::accessibility::{AccessibilityTraits, Role};
use runtime_core::{
    component, icon, memo, pressable, rx, signal, ui, AlignItems, Element, FlexDirection, FlexWrap, IntoElement,
    JustifyContent, Memo, ObjectFit, PointerEvents, Position, ScopeAlive, Signal, StyleRules,
};
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::rc::Rc;

/// What the decoration picker offers: test id, label, catalog id.
static DECORATION_CHOICES: [(&str, &str, Option<&str>); 6] = [
    ("profile-decoration-none", "None", None),
    ("profile-decoration-cat-ears", "Cat ears", Some("cat_ears")),
    ("profile-decoration-cassette-reels", "Cassette reels", Some("cassette_reels")),
    ("profile-decoration-halo", "Halo", Some("halo")),
    ("profile-decoration-flower-crown", "Flower crown", Some("flower_crown")),
    ("profile-decoration-sparkles", "Sparkles", Some("sparkles")),
];

/// What the effect picker offers: test id, label, catalog id.
static EFFECT_CHOICES: [(&str, &str, Option<&str>); 4] = [
    ("profile-effect-none", "None", None),
    ("profile-effect-vhs-static", "VHS static", Some("vhs_static")),
    ("profile-effect-falling-petals", "Falling petals", Some("falling_petals")),
    ("profile-effect-starfield", "Starfield", Some("starfield")),
];

/// What the banner picker offers.
static BANNER_CHOICES: [(&str, &str, Option<&str>); 11] = [
    ("profile-banner-none", "None", None),
    ("profile-banner-night-drive", "Night drive", Some("night_drive")),
    ("profile-banner-moonlit-cat", "Moonlit cat", Some("moonlit_cat")),
    ("profile-banner-northern-lights", "Northern lights", Some("northern_lights")),
    ("profile-banner-night-train", "Night train", Some("night_train")),
    ("profile-banner-koi-pond", "Koi pond", Some("koi_pond")),
    ("profile-banner-balloon-ride", "Balloon ride", Some("balloon_ride")),
    ("profile-banner-mixtape", "Mixtape", Some("mixtape")),
    ("profile-banner-deep-sea", "Deep sea", Some("deep_sea")),
    ("profile-banner-cherry-branch", "Cherry branch", Some("cherry_branch")),
    ("profile-banner-paper-dunes", "Paper dunes", Some("paper_dunes")),
];

/// The art for a catalog id (`discord_server::profiles::PROFILE_EFFECTS`), or
/// `None` for an id this build doesn't know.
fn effect_svg(id: &str) -> Option<&'static str> {
    match id {
        "vhs_static" => Some(include_str!("../icons/vhs_static.svg")),
        "falling_petals" => Some(include_str!("../icons/falling_petals.svg")),
        "starfield" => Some(include_str!("../icons/starfield.svg")),
        _ => None,
    }
}

/// The sign for adding a picture.
const ADD_PX: f32 = 20.0;

/// The whole of a positioned box.
fn over_all() -> StyleRules {
    StyleRules {
        position: Some(Position::Absolute),
        left: Some(px(0.0)),
        top: Some(px(0.0)),
        width: Some(pct(100.0)),
        height: Some(pct(100.0)),
        ..Default::default()
    }
}

/// `effect`'s art over the whole of a card: the last child of a positioned box
/// with hidden overflow. Each file slices itself to the box from the top, so
/// the image fills instead of keeping the file's own shape. It takes no pointer
/// events, so the card's controls still work under it.
#[component]
pub(crate) fn EffectOverlay(#[prop(static)] effect: Signal<Option<String>>, #[prop(static)] test_id: &'static str) -> Element {
    let art = move || effect.get().as_deref().and_then(effect_svg);
    ui! {
        view(style = StyleRules { pointer_events: Some(PointerEvents::None), ..over_all() }) {
            if art().is_some() {
                image(
                    src = move || art().map(svg_data_url).unwrap_or_default(),
                    alt = "",
                    style = StyleRules {
                        width: Some(pct(100.0)),
                        height: Some(pct(100.0)),
                        object_fit: Some(ObjectFit::Fill),
                        ..Default::default()
                    },
                    test_id = test_id,
                )
            }
        }
    }
}

/// The banner that a person has picked themselves, or the sign that they can,
/// over the whole of a tile's picture.
#[component]
fn OwnBanner(#[prop(required)] picture: Memo<Option<String>>) -> Element {
    ui! {
        if picture.with(|picture| picture.is_some()) {
            image(
                src = move || picture.get().unwrap_or_default(),
                alt = "",
                style = StyleRules { object_fit: Some(ObjectFit::Cover), ..over_all() },
            )
        } else {
            view(style = StyleRules {
                align_items: Some(AlignItems::Center),
                justify_content: Some(JustifyContent::Center),
                ..over_all()
            }) {
                icon(icons_lucide::IMAGE_PLUS).color(move || theme::live(theme::TEXT_MUTED)).size(ADD_PX)
            }
        }
    }
}

/// One choice in a picker: a thumbnail of its art over its label, lit while it
/// is the one worn. A `round` one shows a decoration on an avatar's circle and
/// a `wide` one a banner, both moving while the pointer is on the tile, or
/// one's `own` banner. The others show an effect on a little card.
#[component]
fn ChoiceTile(
    #[prop(static)] test_id: &'static str,
    #[prop(reactive)] label: &'static str,
    #[prop(static)] art: Option<&'static str>,
    #[prop(static)] own: Option<Memo<Option<String>>>,
    #[prop(static)] round: bool,
    #[prop(static)] wide: bool,
    chosen: bool,
    #[prop(static)] on_press: Press,
) -> Element {
    let hovered = signal(false);
    let fill = {
        let chosen = chosen.clone();
        rx!(match (chosen.get(), hovered.get()) {
            (true, _) => PictureChoiceFill::Chosen,
            (false, true) => PictureChoiceFill::Lit,
            (false, false) => PictureChoiceFill::Rest,
        })
    };
    let tone = {
        let chosen = chosen.clone();
        rx!(if chosen.get() { PictureNameTone::Chosen } else { PictureNameTone::Rest })
    };
    let shape = if round { PictureGroundShape::Avatar } else { PictureGroundShape::Card };
    let frame = if wide { PictureFrameWide::On } else { PictureFrameWide::Off };
    let width = if wide { PictureChoiceWide::On } else { PictureChoiceWide::Off };
    let picture = move |svg: &str| {
        if wide {
            banner_url(svg, hovered.get())
        } else if round {
            decoration_url(svg, hovered.get(), 0)
        } else {
            svg_data_url(svg)
        }
    };
    let content = vec![
        ui! {
            view(style = PictureFrame().wide(frame)) {
                view(style = PictureGround().shape(shape)) {}
                if let Some(svg) = art {
                    image(
                        src = move || picture(svg),
                        alt = "",
                        style = StyleRules { object_fit: Some(ObjectFit::Fill), ..over_all() },
                    )
                }
                if let Some(picture) = own {
                    OwnBanner(picture = picture)
                }
            }
        },
        ui! { text(style = PictureName().tone(tone)) { move || label.get() } },
    ];
    pressable(content, move || on_press.run())
        .on_hover(move |over| hovered.set(over))
        .with_style(PictureChoice().fill(fill).wide(width))
        .test_id(test_id)
        .a11y_role(Role::RadioButton)
        .a11y_state(move || if chosen.get() { AccessibilityTraits::CHECKED } else { AccessibilityTraits::empty() })
        .into_element()
}

/// The choices of one kind on their way to the server. They go one at a time:
/// of several quick ones, the last follows once the one before it is answered,
/// so that it is the one that stays.
#[derive(Clone, Default)]
struct Sending {
    busy: Rc<Cell<bool>>,
    next: Rc<RefCell<Option<Option<String>>>>,
}

thread_local! {
    static BANNER: Sending = Sending::default();
    static DECORATION: Sending = Sending::default();
    static EFFECT: Sending = Sending::default();
}

impl Sending {
    /// Give `choice` to `store`. `answered` hears what came of the last one.
    fn send<A>(
        &self,
        choice: Option<String>,
        store: fn(Option<String>) -> A,
        answered: impl Fn(Result<Option<String>, String>) + 'static,
    ) where
        A: Future<Output = Result<Option<String>, String>> + 'static,
    {
        if self.busy.replace(true) {
            self.next.replace(Some(choice));
            return;
        }
        let sending = self.clone();
        runtime_core::spawn_then_in(&crate::app::shell_alive(), store(choice), move |answer| {
            sending.busy.set(false);
            match sending.next.take() {
                Some(next) => sending.send(next, store, answered),
                None => answered(answer),
            }
        });
    }
}

/// What this account wears, as the page shows it.
#[derive(Clone, Copy)]
struct Worn {
    banner: Signal<Option<String>>,
    decoration: Signal<Option<String>>,
    effect: Signal<Option<String>>,
    /// What stands on the card besides.
    about: Signal<String>,
}

impl Worn {
    /// Take over what the server has.
    fn load(self) {
        let me = crate::auth::CURRENT_USER_ID.load(std::sync::atomic::Ordering::SeqCst);
        runtime_core::spawn_then_in(&crate::app::shell_alive(), crate::backend::get_user_profile(me, None), move |result| {
            let Ok(p) = result else { return };
            crate::auth::remember_avatar_decoration(&p.username, p.avatar_decoration.clone());
            if self.effect.is_alive() {
                self.banner.set(p.profile_banner);
                self.decoration.set(p.avatar_decoration);
                self.effect.set(p.profile_effect);
                self.about.set(p.about);
            }
        });
    }

    /// The slot has shown a choice since before the server had it. Now that the
    /// server `answered`, it shows what is stored.
    fn settle(self, slot: Signal<Option<String>>, answered: Result<Option<String>, String>) {
        match answered {
            Ok(stored) if slot.is_alive() => slot.set(stored),
            Ok(_) => {}
            Err(why) => {
                crate::toast::failed(why);
                self.load();
            }
        }
    }

    /// Let the user pick a banner of their own.
    fn pick_banner(self, page: &ScopeAlive) {
        ask_picture(page, Frame::Banner, crate::toast::failed, move |picture| self.wear_banner(Some(picture)));
    }

    fn wear_banner(self, choice: Option<String>) {
        // The dialog that positions a picture may outlast the page.
        if self.banner.is_alive() {
            self.banner.set(choice.clone());
        }
        BANNER.with(|sending| {
            sending.send(choice, crate::backend::set_profile_banner, move |answer| self.settle(self.banner, answer))
        });
    }

    fn wear_decoration(self, choice: Option<&'static str>) {
        let choice = choice.map(str::to_string);
        self.decoration.set(choice.clone());
        crate::auth::remember_avatar_decoration(&crate::auth::current_username(), choice.clone());
        DECORATION.with(|sending| {
            sending.send(choice, crate::backend::set_avatar_decoration, move |answer| self.settle(self.decoration, answer))
        });
    }

    fn wear_effect(self, choice: Option<&'static str>) {
        let choice = choice.map(str::to_string);
        self.effect.set(choice.clone());
        EFFECT.with(|sending| {
            sending.send(choice, crate::backend::set_profile_effect, move |answer| self.settle(self.effect, answer))
        });
    }
}

#[component]
pub fn ProfileEffects() -> Element {
    let username = crate::auth::current_username();
    let worn = Worn {
        banner: signal(None),
        decoration: signal(crate::auth::avatar_decoration_for(&username)),
        effect: signal(None),
        about: signal(String::new()),
    };
    worn.load();
    let Worn { banner, decoration, effect, about } = worn;
    let shown = crate::auth::shown_name(&username);
    let preview = ui! { ProfilePreview(name = shown, about = about, banner = banner, effect = effect) };
    let is = |choice: Option<&'static str>, slot: Signal<Option<String>>| rx!(slot.with(|worn| worn.as_deref() == choice));
    let own_banner = memo(move || banner.get().filter(|banner| is_picture(banner)));
    let own_label = rx!(if own_banner.with(|own| own.as_deref().is_some_and(|own| own.starts_with("data:"))) {
        "Uploading…"
    } else {
        "Your own"
    });
    let page = ScopeAlive::current();
    let tile_row = StyleRules {
        flex_direction: Some(FlexDirection::Row),
        flex_wrap: Some(FlexWrap::Wrap),
        gap: Some(px(8.0)),
        ..Default::default()
    };
    ui! {
        view(style = SettingsPage()) {
            // A pick makes the card grow. The choices under it keep their place.
            view {
                { preview }
                RoomForBanner(banner = banner)
            }
            { crate::settings_suite::settings_card("Profile banner".to_string(), vec![
                ui! {
                    view(style = tile_row.clone()) {
                        for choice in BANNER_CHOICES.iter(), key = choice.0 {
                            ChoiceTile(
                                test_id = choice.0,
                                label = choice.1,
                                art = choice.2.and_then(banner_svg),
                                wide = true,
                                chosen = is(choice.2, banner),
                                on_press = move || worn.wear_banner(choice.2.map(str::to_string)),
                            )
                        }
                        ChoiceTile(
                            test_id = "profile-banner-own",
                            label = own_label,
                            own = Some(own_banner),
                            wide = true,
                            chosen = rx!(own_banner.with(|own| own.is_some())),
                            on_press = move || worn.pick_banner(&page),
                        )
                    }
                },
                ui! { text(style = SettingsNote()) { format!("Your own picture: {NOTE}") } },
            ]) }
            { crate::settings_suite::settings_card("Avatar decoration".to_string(), vec![
                ui! {
                    view(style = tile_row.clone()) {
                        for choice in DECORATION_CHOICES.iter(), key = choice.0 {
                            ChoiceTile(
                                test_id = choice.0,
                                label = choice.1,
                                art = choice.2.and_then(decoration_svg),
                                round = true,
                                chosen = is(choice.2, decoration),
                                on_press = move || worn.wear_decoration(choice.2),
                            )
                        }
                    }
                }
            ]) }
            { crate::settings_suite::settings_card("Profile effect".to_string(), vec![
                ui! {
                    view(style = tile_row.clone()) {
                        for choice in EFFECT_CHOICES.iter(), key = choice.0 {
                            ChoiceTile(
                                test_id = choice.0,
                                label = choice.1,
                                art = choice.2.and_then(effect_svg),
                                chosen = is(choice.2, effect),
                                on_press = move || worn.wear_effect(choice.2),
                            )
                        }
                    }
                }
            ]) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{effect_svg, BANNER_CHOICES, DECORATION_CHOICES, EFFECT_CHOICES};
    use discord_server::profiles::{AVATAR_DECORATIONS, PROFILE_BANNERS, PROFILE_EFFECTS};

    #[test]
    fn the_pickers_offer_the_whole_catalog_and_nothing_else() {
        let offered = |choices: &[(&str, &str, Option<&'static str>)]| -> Vec<&'static str> {
            choices.iter().filter_map(|c| c.2).collect()
        };
        assert_eq!(offered(&DECORATION_CHOICES), AVATAR_DECORATIONS);
        assert_eq!(offered(&EFFECT_CHOICES), PROFILE_EFFECTS);
        assert_eq!(offered(&BANNER_CHOICES), PROFILE_BANNERS);
    }

    #[test]
    fn every_catalog_effect_has_art() {
        for id in PROFILE_EFFECTS {
            assert!(effect_svg(id).is_some(), "{id} has no art");
        }
        assert!(effect_svg("cat_ears").is_none());
    }
}
