//! The page "Appearance" of the settings: the theme, its accent colour, and the
//! app's icon.

use std::rc::Rc;

use runtime_core::accessibility::Role;
use runtime_core::{component, memo, rx, signal, ui, Element, FlexDirection, Overflow, Signal, StyleRules};

use crate::app_icon::AppIcon;
use crate::avatar_chip::grow;
use crate::backend::CustomTheme;
use crate::cassette_pair::{cassette_for, dismiss, dismissed, theme_for, CassetteOfferView, ThemeOfferView};
use crate::choice::{ChoiceColor, ChoicePicture};
use crate::confirm::Question;
use crate::settings_suite::{settings_card, to_top};
use crate::style_helpers::{px, rounded, section_label};
use crate::styles::{ChoicePictures, SettingsCardHead, SettingsNote, SettingsPage, ThemeSlot};
use crate::text_button::{ButtonKind, ButtonSize, TextButton};
use crate::theme::{self, ThemeName};
use crate::theme_editor::{Draft, ThemeEditor};
use crate::theme_import::ThemeImport;
use crate::theme_io::{builtin_base, builtin_colors, export_json};

const ICON_PX: f32 = 56.0;

/// The accent colours offered beside a theme's own.
const ACCENTS: [(&str, &str); 6] = [
    ("#5865f2", "Blurple"),
    ("#9b6bff", "Violet"),
    ("#23a559", "Green"),
    ("#f23f43", "Red"),
    ("#f0b232", "Yellow"),
    ("#eb459e", "Pink"),
];

/// What the app wears, as the page marks it.
#[derive(Clone, Copy)]
struct Look {
    /// The built-in theme. The app wears it unless there is an `own` one.
    built_in: Signal<ThemeName>,
    own: Signal<Option<CustomTheme>>,
    /// All themes the user made or imported.
    themes: Signal<Vec<CustomTheme>>,
    accent: Signal<String>,
    icon: Signal<AppIcon>,
    /// The cassette offered to go with the theme that was picked.
    cassette_offer: Signal<Option<AppIcon>>,
    /// The theme offered to go with the cassette that was picked.
    theme_offer: Signal<Option<ThemeName>>,
}

impl Look {
    fn now() -> Self {
        let own = crate::notify::load_custom_choice();
        let look = Look {
            built_in: signal(theme::current()),
            own: signal(own.map(|own| CustomTheme { name: own.name, base: own.base, colors: own.colors })),
            themes: signal(Vec::new()),
            accent: signal(theme::worn().accent().to_string()),
            icon: signal(crate::app_icon::current()),
            cassette_offer: signal(None),
            theme_offer: signal(None),
        };
        look.load();
        look
    }

    /// Read the user's own themes.
    fn load(self) {
        runtime_core::spawn_then_in(&crate::app::shell_alive(), crate::backend::list_custom_themes(), move |list| {
            if let (Ok(list), true) = (list, self.themes.is_alive()) {
                self.themes.set(list);
            }
        });
    }

    fn wear(self, name: ThemeName) {
        crate::notify::save_theme(name);
        theme::set_theme_name(name);
        self.built_in.set(name);
        self.own.set(None);
        self.accent.set(name.value(theme::ACCENT).to_string());
        self.theme_offer.set(None);
        self.cassette_offer.set(cassette_for(name).filter(|icon| *icon != self.icon.get() && !dismissed(name.key())));
    }

    fn wear_own(self, own: CustomTheme) {
        if !theme::set_custom(&own.base, &own.colors) {
            return;
        }
        crate::notify::save_custom_choice(&own.name, &own.base, &own.colors);
        self.accent.set(theme::worn().accent().to_string());
        self.own.set(Some(own));
        self.cassette_offer.set(None);
    }

    fn pick_accent(self, hex: &str) {
        crate::notify::save_accent(hex);
        theme::set_accent(hex);
        self.accent.set(hex.to_string());
    }

    fn pick_icon(self, icon: AppIcon) {
        crate::app_icon::choose(icon);
        self.icon.set(icon);
        self.cassette_offer.set(None);
        let worn = self.own.with(|own| own.is_none()).then(|| self.built_in.get());
        self.theme_offer.set(theme_for(icon).filter(|name| Some(*name) != worn && !dismissed(name.key())));
    }
}

#[component]
pub(crate) fn AppearanceSettings() -> Element {
    let look = Look::now();
    let open = signal(Open::Choice);
    // The accent is one of the editor's colours, and an icon may offer another
    // theme. Leaving the editor puts back what the app wore before it.
    let edits = memo(move || open.with(|open| matches!(open, Open::Editor(_))));
    ui! {
        view(style = SettingsPage()) {
            Themes(look = look, open = open)
            if !edits.get() {
                Accents(look = look)
                Icons(look = look)
            }
        }
    }
}

/// What the card of the themes shows.
#[derive(Clone, PartialEq)]
enum Open {
    Choice,
    Import,
    Editor(Draft),
}

#[component]
fn Themes(#[prop(required)] look: Look, #[prop(required)] open: Signal<Open>) -> Element {
    let show = move |part: Open| {
        open.set(part);
        to_top();
    };
    let close = move || show(Open::Choice);
    let on_open: Rc<dyn Fn(Open)> = Rc::new(show);
    let on_saved: Rc<dyn Fn(CustomTheme)> = Rc::new(move |saved| {
        look.wear_own(saved);
        look.load();
        close();
    });
    ui! {
        match open.get() {
            Open::Choice => { ThemeChoice(look = look, on_open = on_open.clone()) },
            Open::Import => { ThemeImport(on_saved = on_saved.clone(), on_close = close) },
            Open::Editor(draft) => {
                ThemeEditor(draft = draft.clone(), on_saved = on_saved.clone(), on_close = close)
            },
        }
    }
}

/// What a new theme made out of `label` is called: a name none of `taken` has.
fn copy_name(label: &str, taken: &[CustomTheme]) -> String {
    let free = |name: &String| taken.iter().all(|theme| theme.name != *name);
    let first = format!("{label} copy");
    if free(&first) {
        return first;
    }
    (2..).map(|n| format!("{label} copy {n}")).find(free).unwrap_or(first)
}

/// All themes, and what can be done with the one that is worn.
#[component]
fn ThemeChoice(#[prop(required)] look: Look, #[prop(required)] on_open: Rc<dyn Fn(Open)>) -> Element {
    let Look { built_in, own, themes, icon, cassette_offer, .. } = look;
    // The app also wears a theme that somebody else made in this browser.
    let is_own = memo(move || {
        own.with(|own| own.as_ref().is_some_and(|own| themes.with(|all| all.iter().any(|theme| theme.name == own.name))))
    });
    let import = {
        let on_open = on_open.clone();
        move || on_open(Open::Import)
    };
    let customise = move || {
        let colors = theme::worn().colors();
        let draft = match own.get() {
            Some(own) => {
                Draft { saved_as: is_own.get().then(|| own.name.clone()), name: own.name, base: own.base, colors }
            }
            None => {
                let from = built_in.get();
                let name = themes.with(|taken| copy_name(from.label(), taken));
                Draft { saved_as: None, name, base: builtin_base(from).to_string(), colors }
            }
        };
        on_open(Open::Editor(draft));
    };
    let copy = move || {
        let built_in = built_in.get();
        let (name, base) = own.with(|own| match own {
            Some(own) => (own.name.clone(), own.base.clone()),
            None => (built_in.key().to_string(), builtin_base(built_in).to_string()),
        });
        crate::toast::copy(export_json(&name, &base, &theme::worn().colors()), "Theme copied");
    };
    let delete = move || {
        let Some(CustomTheme { name, .. }) = own.get() else { return };
        let sure = format!("Are you sure you want to delete the theme \"{name}\"? This can't be undone.");
        let question = Question::new("Delete Theme", "Deleting…", sure, move || {
            crate::backend::delete_custom_theme(name.clone())
        });
        crate::confirm::ask(question.then(move || {
            if own.is_alive() {
                look.wear(ThemeName::Dark);
                look.load();
            }
        }));
    };
    let head = ui! {
        view(style = SettingsCardHead()) {
            text(style = StyleRules { flex_grow: Some(grow(1.0)), ..section_label() }) { "Theme" }
            TextButton(
                test_id = "theme-customise",
                label = rx!((if is_own.get() { "Edit" } else { "Customise" }).to_string()),
                kind = ButtonKind::Secondary,
                size = ButtonSize::Small,
                on_press = customise,
            )
            TextButton(
                test_id = "theme-copy",
                label = "Copy",
                kind = ButtonKind::Secondary,
                size = ButtonSize::Small,
                on_press = copy,
            )
            if is_own.get() {
                TextButton(
                    test_id = "theme-delete",
                    label = "Delete",
                    kind = ButtonKind::Destructive,
                    size = ButtonSize::Small,
                    on_press = delete,
                )
            }
            TextButton(
                test_id = "theme-import-open",
                label = "Import",
                kind = ButtonKind::Secondary,
                size = ButtonSize::Small,
                on_press = import,
            )
        }
    };
    let choice = ui! {
        view(style = ChoicePictures()) {
            for name in ThemeName::ALL.iter(), key = name.key() {
                BuiltInTheme(look = look, name = *name)
            }
            for theme in themes, key = format!("{} {}", theme.name, theme.colors.join(" ")) {
                OwnTheme(look = look, theme = theme)
            }
        }
        .a11y_role(Role::RadioGroup)
    };
    // Either answer is kept, so that this pair is not offered again.
    let answer = move |switch: bool| {
        if let Some(cassette) = cassette_offer.get() {
            dismiss(cassette.key());
            if switch {
                crate::app_icon::choose(cassette);
                icon.set(cassette);
            }
        }
        cassette_offer.set(None);
    };
    let (yes, no): (Rc<dyn Fn()>, Rc<dyn Fn()>) = (Rc::new(move || answer(true)), Rc::new(move || answer(false)));
    let offer = ui! { CassetteOfferView(offer = cassette_offer, switch = Some(yes), no_thanks = Some(no)) };
    settings_card(String::new(), vec![head, choice, offer])
}

fn theme_card_id(name: ThemeName) -> &'static str {
    match name {
        ThemeName::Dark => "theme-card-dark",
        ThemeName::Light => "theme-card-light",
        ThemeName::Purple => "theme-card-purple",
        ThemeName::Sunset => "theme-card-sunset",
        ThemeName::Miami => "theme-card-miami",
        ThemeName::Memphis => "theme-card-memphis",
        ThemeName::Bubblegum => "theme-card-bubblegum",
        ThemeName::GameBoy => "theme-card-gameboy",
        ThemeName::Win95 => "theme-card-win95",
        ThemeName::Vhs => "theme-card-vhs",
        ThemeName::Blockbuster => "theme-card-blockbuster",
    }
}

#[component]
fn BuiltInTheme(#[prop(required)] look: Look, #[prop(required)] name: ThemeName) -> Element {
    let Look { built_in, own, .. } = look;
    ui! {
        view(style = ThemeSlot()) {
            ChoicePicture(
                test_id = theme_card_id(name),
                label = name.label(),
                chosen = rx!(built_in.get() == name && own.with(|own| own.is_none())),
                on_press = move || look.wear(name),
            ) {
                ThemePicture(colors = builtin_colors(name))
            }
        }
    }
}

#[component]
fn OwnTheme(#[prop(required)] look: Look, #[prop(required)] theme: CustomTheme) -> Element {
    let own = look.own;
    let (name, colors) = (theme.name.clone(), theme.colors.clone());
    ui! {
        view(style = ThemeSlot()) {
            ChoicePicture(
                test_id = "custom-theme-card",
                label = theme.name.clone(),
                chosen = rx!(own.with(|own| own.as_ref().is_some_and(|own| own.name == name))),
                on_press = move || look.wear_own(theme.clone()),
            ) {
                ThemePicture(colors = colors)
            }
        }
    }
}

/// A small window in the colours of one theme, whatever the app wears.
#[component]
fn ThemePicture(#[prop(static)] colors: Vec<String>) -> Element {
    let color = |role: &str| theme::role_index(role).and_then(|i| colors.get(i)).map(|color| theme::fixed(color));
    let pane = |width: f32, role: &str| {
        ui! { view(style = StyleRules { width: Some(px(width)), background: color(role), ..Default::default() }) {} }
    };
    let bar = |width: f32, role: &str| {
        let line = StyleRules {
            width: Some(px(width)),
            height: Some(px(6.0)),
            background: color(role),
            ..rounded(3.0)
        };
        ui! { view(style = line) {} }
    };
    ui! {
        view(style = StyleRules {
            width: Some(px(132.0)),
            height: Some(px(84.0)),
            flex_direction: Some(FlexDirection::Row),
            background: color(theme::BG_PRIMARY),
            overflow: Some(Overflow::Hidden),
            ..rounded(6.0)
        }) {
            { pane(14.0, theme::BG_TERTIARY) }
            { pane(30.0, theme::BG_SECONDARY) }
            view(style = StyleRules {
                flex_grow: Some(grow(1.0)),
                flex_direction: Some(FlexDirection::Column),
                gap: Some(px(7.0)),
                padding_top: Some(px(12.0)),
                padding_left: Some(px(8.0)),
                ..Default::default()
            }) {
                { bar(52.0, theme::TEXT_STRONG) }
                { bar(70.0, theme::TEXT_MUTED) }
                { bar(40.0, theme::ACCENT) }
            }
        }
    }
}

#[component]
fn Accents(#[prop(required)] look: Look) -> Element {
    let about = ui! {
        text(style = SettingsNote()) {
            "The highlight colour for buttons, selection and mentions. Picking a theme resets it to that theme's own."
        }
    };
    let colors = ui! {
        view(style = StyleRules { flex_direction: Some(FlexDirection::Row), gap: Some(px(4.0)), ..Default::default() }) {
            for preset in ACCENTS.iter(), key = preset.0 {
                ChoiceColor(
                    label = preset.1,
                    color = theme::fixed(preset.0),
                    chosen = rx!(look.accent.get() == preset.0),
                    on_press = move || look.pick_accent(preset.0),
                )
            }
        }
        .a11y_role(Role::RadioGroup)
    };
    settings_card("Accent color".to_string(), vec![about, colors])
}

fn icon_card_id(icon: AppIcon) -> &'static str {
    match icon {
        AppIcon::Sunset => "icon-card-sunset",
        AppIcon::Memphis => "icon-card-memphis",
        AppIcon::Miami => "icon-card-miami",
        AppIcon::Bubblegum => "icon-card-bubblegum",
        AppIcon::Classic => "icon-card-classic",
    }
}

#[component]
fn Icons(#[prop(required)] look: Look) -> Element {
    let Look { icon: worn, theme_offer, .. } = look;
    let about = ui! { text(style = SettingsNote()) { "The app icon in your browser tab." } };
    let icons = ui! {
        view(style = ChoicePictures()) {
            for icon in AppIcon::ALL.iter(), key = icon.key() {{
                let icon = *icon;
                ui! {
                    ChoicePicture(
                        test_id = icon_card_id(icon),
                        label = icon.label(),
                        chosen = rx!(worn.get() == icon),
                        on_press = move || look.pick_icon(icon),
                    ) {
                        image(
                            src = icon.data_url(),
                            alt = format!("{} app icon", icon.label()),
                            style = StyleRules { width: Some(px(ICON_PX)), height: Some(px(ICON_PX)), ..Default::default() },
                        )
                    }
                }
            }}
        }
        .a11y_role(Role::RadioGroup)
    };
    let answer = move |switch: bool| {
        if let Some(name) = theme_offer.get() {
            dismiss(name.key());
            if switch {
                look.wear(name);
            }
        }
        theme_offer.set(None);
    };
    let (yes, no): (Rc<dyn Fn()>, Rc<dyn Fn()>) = (Rc::new(move || answer(true)), Rc::new(move || answer(false)));
    let offer = ui! { ThemeOfferView(offer = theme_offer, switch = Some(yes), no_thanks = Some(no)) };
    settings_card("App icon".to_string(), vec![about, icons, offer])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_copy_of_a_theme_has_a_name_of_its_own() {
        let own = |name: &str| CustomTheme { name: name.to_string(), base: "dark".to_string(), colors: Vec::new() };
        assert_eq!(copy_name("Dark", &[]), "Dark copy");
        assert_eq!(copy_name("Dark", &[own("Dark copy")]), "Dark copy 2");
        assert_eq!(copy_name("Dark", &[own("Dark copy 2"), own("Dark copy")]), "Dark copy 3");
    }
}
