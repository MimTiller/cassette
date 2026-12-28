//! The app's colour themes: named colour roles, with eleven palettes (Dark,
//! Light, Purple, Sunset, Miami, Memphis, Bubblegum, Game Boy, Windows 95,
//! VHS, Blockbuster).
//!
//! Every UI colour comes from a role here (`BG_PRIMARY`, `TEXT_MUTED`,
//! `ACCENT`, …) instead of a per-file hex constant. A role's constant is its
//! value in the Dark palette, and doubles as the role's identity: each role
//! is an idealyst theme token, `style_helpers::col` turns a role constant
//! into a reference to its token, and [`live`] turns it into the active
//! theme's colour for icons. So `col(theme::ACCENT)` and
//! `live(theme::ACCENT)` follow whichever theme is active, and switching
//! themes ([`set_theme_name`]) or the accent ([`set_accent`]) recolours the
//! app at once. A colour that is not a role (an avatar or role colour, a
//! swatch) stays a literal.
//!
//! Role constants must have distinct values (a unit test checks), which is
//! what lets a value name its role.

use std::cell::Cell;

use runtime_core::{active_theme, install_theme, set_theme, Color, ThemeTokens, TokenEntry, TokenValue, Tokenized};

// ── backgrounds ─────────────────────────────────────────────────────────────
/// The chat area and main panes.
pub const BG_PRIMARY: &str = "#313338";
/// Sidebars, cards, panels.
pub const BG_SECONDARY: &str = "#2b2d31";
/// The server rail, text inputs, the darkest frames.
pub const BG_TERTIARY: &str = "#1e1f22";
/// Floating menus and dropdowns.
pub const BG_FLOATING: &str = "#111214";
/// The message bar and other raised input surfaces.
pub const BG_INPUT: &str = "#383a40";
/// The user panel at the bottom of the channel sidebar; profile cards.
pub const BG_USER_PANEL: &str = "#232428";
/// A hovered row or button.
pub const BG_HOVER: &str = "#35373c";
/// A selected row (the open channel, the active settings section).
pub const BG_SELECTED: &str = "#404249";
/// A soft accent fill (a reaction you added).
pub const BG_ACCENT_SUBTLE: &str = "#363b63";

// ── text ────────────────────────────────────────────────────────────────────
/// Names, headings and most text.
pub const TEXT_STRONG: &str = "#f2f3f5";
/// Secondary body text.
pub const TEXT_NORMAL: &str = "#dbdee1";
/// Timestamps, labels, inactive items, icons.
pub const TEXT_MUTED: &str = "#949ba4";
/// Placeholders, offline status, the faintest text.
pub const TEXT_FAINT: &str = "#80848e";
/// Interactive icons at rest.
pub const INTERACTIVE: &str = "#b5bac1";
/// Links.
pub const TEXT_LINK: &str = "#00a8fc";
/// Text on an accent, danger or success fill.
pub const TEXT_ON_ACCENT: &str = "#ffffff";

// ── accent and status ───────────────────────────────────────────────────────
/// Brand accent: primary buttons, selection, mentions.
pub const ACCENT: &str = "#5865f2";
/// A hovered accent button.
pub const ACCENT_HOVER: &str = "#4752c4";
/// Neutral secondary buttons and borders.
pub const BUTTON_SECONDARY: &str = "#4e5058";
/// Divider lines.
pub const DIVIDER: &str = "#3f4147";
/// Errors, danger text and icons, unread badges.
pub const DANGER: &str = "#f23f43";
/// Danger buttons.
pub const DANGER_STRONG: &str = "#da373c";
/// Online, success, confirmations.
pub const SUCCESS: &str = "#23a559";
/// Success / confirm buttons.
pub const SUCCESS_STRONG: &str = "#248046";
/// Idle, warnings.
pub const WARNING: &str = "#f0b232";
/// Drop shadows.
pub const SHADOW: &str = "#000000";
/// The dimming layer behind dialogs.
pub const OVERLAY: &str = "rgba(0, 0, 0, 0.6)";
/// A mention pill's background.
pub const MENTION_BG: &str = "rgba(88, 101, 242, 0.3)";
/// A mention pill's text.
pub const MENTION_TEXT: &str = "#c9cdfb";
/// The background of a message that mentions you.
pub const MENTION_ROW: &str = "rgba(240, 178, 50, 0.1)";

/// Every role: (role constant, token name). Palettes list values in this
/// order.
pub const ROLES: [(&str, &str); 30] = [
    (BG_PRIMARY, "color-bg-primary"),
    (BG_SECONDARY, "color-bg-secondary"),
    (BG_TERTIARY, "color-bg-tertiary"),
    (BG_FLOATING, "color-bg-floating"),
    (BG_INPUT, "color-bg-input"),
    (BG_USER_PANEL, "color-bg-user-panel"),
    (BG_HOVER, "color-bg-hover"),
    (BG_SELECTED, "color-bg-selected"),
    (BG_ACCENT_SUBTLE, "color-bg-accent-subtle"),
    (TEXT_STRONG, "color-text-strong"),
    (TEXT_NORMAL, "color-text-normal"),
    (TEXT_MUTED, "color-text-muted"),
    (TEXT_FAINT, "color-text-faint"),
    (INTERACTIVE, "color-interactive"),
    (TEXT_LINK, "color-text-link"),
    (TEXT_ON_ACCENT, "color-text-on-accent"),
    (ACCENT, "color-accent"),
    (ACCENT_HOVER, "color-accent-hover"),
    (BUTTON_SECONDARY, "color-button-secondary"),
    (DIVIDER, "color-divider"),
    (DANGER, "color-danger"),
    (DANGER_STRONG, "color-danger-strong"),
    (SUCCESS, "color-success"),
    (SUCCESS_STRONG, "color-success-strong"),
    (WARNING, "color-warning"),
    (SHADOW, "color-shadow"),
    (OVERLAY, "color-overlay"),
    (MENTION_BG, "color-mention-bg"),
    (MENTION_TEXT, "color-mention-text"),
    (MENTION_ROW, "color-mention-row"),
];
const ACCENT_INDEX: usize = 16;

/// The token of [`well`]. It is worked out from the palette, so it is no role
/// of its own and does not stand in theme files.
const WELL: &str = "color-bg-well";
/// The contrast from which muted text counts as readable (WCAG's least for
/// large text).
const READABLE: f64 = 3.0;

/// Discord's dark palette (the role constants themselves).
const DARK: [&str; 30] = [
    BG_PRIMARY, BG_SECONDARY, BG_TERTIARY, BG_FLOATING, BG_INPUT, BG_USER_PANEL, BG_HOVER, BG_SELECTED,
    BG_ACCENT_SUBTLE, TEXT_STRONG, TEXT_NORMAL, TEXT_MUTED, TEXT_FAINT, INTERACTIVE, TEXT_LINK,
    TEXT_ON_ACCENT, ACCENT, ACCENT_HOVER, BUTTON_SECONDARY, DIVIDER, DANGER, DANGER_STRONG, SUCCESS,
    SUCCESS_STRONG, WARNING, SHADOW, OVERLAY, MENTION_BG, MENTION_TEXT, MENTION_ROW,
];

/// "Ash": a soft light theme of mid greys rather than white, with dark grey
/// text, so it is easy on the eyes.
const LIGHT: [&str; 30] = [
    "#e9eaed", // bg primary
    "#dcdee2", // bg secondary
    "#cdd0d5", // bg tertiary
    "#f4f5f7", // bg floating (menus stand out a little lighter)
    "#d5d8dc", // bg input
    "#d1d4d9", // bg user panel
    "#d3d5da", // bg hover
    "#c6c9cf", // bg selected
    "#d3d6f2", // bg accent subtle
    "#1e2023", // text strong
    "#2f3236", // text normal
    "#5b5f67", // text muted
    "#767a83", // text faint
    "#4b4f56", // interactive
    "#0064d8", // text link
    "#ffffff", // text on accent
    "#5865f2", // accent
    "#4752c4", // accent hover
    "#a9adb5", // button secondary
    "#c2c5cb", // divider
    "#d23c3f", // danger
    "#bd2f32", // danger strong
    "#1d8a4b", // success
    "#187640", // success strong
    "#b8770b", // warning
    "#000000", // shadow
    "rgba(20, 22, 26, 0.35)", // overlay
    "rgba(88, 101, 242, 0.15)", // mention bg
    "#3c47c0", // mention text
    "rgba(184, 119, 11, 0.12)", // mention row
];

/// "Dark Purple": dark backgrounds with a violet tint and a lavender accent.
const PURPLE: [&str; 30] = [
    "#2a2633", // bg primary
    "#221e2b", // bg secondary
    "#18151f", // bg tertiary
    "#120f18", // bg floating
    "#332e3e", // bg input
    "#1d1a25", // bg user panel
    "#322c3d", // bg hover
    "#3d3549", // bg selected
    "#3b2f5c", // bg accent subtle
    "#f1edf7", // text strong
    "#ddd6e8", // text normal
    "#a198b0", // text muted
    "#807790", // text faint
    "#c1b8cf", // interactive
    "#b89cff", // text link
    "#ffffff", // text on accent
    "#9b6bff", // accent
    "#8455eb", // accent hover
    "#4e465c", // button secondary
    "#3d3647", // divider
    "#f2556a", // danger
    "#d63c55", // danger strong
    "#3dbb7a", // success
    "#2b9a60", // success strong
    "#f0b232", // warning
    "#000000", // shadow
    "rgba(10, 5, 20, 0.65)", // overlay
    "rgba(155, 107, 255, 0.3)", // mention bg
    "#ddd0ff", // mention text
    "rgba(240, 178, 50, 0.1)", // mention row
];

/// "Sunset": synthwave — deep indigo surfaces, magenta and orange accents,
/// a warm pink mention pill.
const SUNSET: [&str; 30] = [
    "#241a3e", // bg primary
    "#1c1433", // bg secondary
    "#120c24", // bg tertiary
    "#0c0819", // bg floating
    "#2c2149", // bg input
    "#171028", // bg user panel
    "#2e2452", // bg hover
    "#3a2e63", // bg selected
    "#3d2454", // bg accent subtle
    "#ffedf7", // text strong
    "#e8dce9", // text normal
    "#b0a3c0", // text muted
    "#8a7e9a", // text faint
    "#d8c6d8", // interactive
    "#ff9cf0", // text link
    "#ffffff", // text on accent
    "#c93a86", // accent
    "#a82e6e", // accent hover
    "#3d2c55", // button secondary
    "#332a4e", // divider
    "#ff6b7a", // danger
    "#d92e4f", // danger strong
    "#3fae6c", // success
    "#1e7547", // success strong
    "#ff8d3d", // warning
    "#000000", // shadow
    "rgba(8, 4, 16, 0.65)", // overlay
    "rgba(255, 110, 160, 0.25)", // mention bg
    "#ffb3d1", // mention text
    "rgba(255, 138, 77, 0.12)", // mention row
];

/// "Miami": Miami Vice — dark teal surfaces, hot pink accent and aqua
/// secondary, white text.
const MIAMI: [&str; 30] = [
    "#0e3138", // bg primary
    "#0a272e", // bg secondary
    "#071d22", // bg tertiary
    "#051519", // bg floating
    "#14414a", // bg input
    "#09252b", // bg user panel
    "#16474f", // bg hover
    "#1d5560", // bg selected
    "#1a3a44", // bg accent subtle
    "#ffffff", // text strong
    "#e8f2f0", // text normal
    "#8fb5b2", // text muted
    "#6e8b89", // text faint
    "#cfe9e6", // interactive
    "#3ee3db", // text link
    "#ffffff", // text on accent
    "#d8127e", // accent
    "#b00f66", // accent hover
    "#22505c", // button secondary
    "#1b4a52", // divider
    "#ff6b7a", // danger
    "#d12550", // danger strong
    "#35b56e", // success
    "#177f47", // success strong
    "#ffd27a", // warning
    "#000000", // shadow
    "rgba(4, 12, 16, 0.65)", // overlay
    "rgba(216, 18, 126, 0.3)", // mention bg
    "#f9b9da", // mention text
    "rgba(62, 227, 219, 0.12)", // mention row
];

/// "Memphis": 90s Memphis design — cream surfaces, bold primary accents
/// (red accent, yellow warning, blue links), near-black text and outlines.
const MEMPHIS: [&str; 30] = [
    "#f7f1de", // bg primary
    "#efe6cf", // bg secondary
    "#e6dbbc", // bg tertiary
    "#d8ccab", // bg floating
    "#fdf9ec", // bg input
    "#efe3c6", // bg user panel
    "#ecdfc0", // bg hover
    "#e2d4ac", // bg selected
    "#f3d9c9", // bg accent subtle
    "#1c1a17", // text strong
    "#2c2925", // text normal
    "#6d665c", // text muted
    "#8a8178", // text faint
    "#2e2a26", // interactive
    "#1565c8", // text link
    "#ffffff", // text on accent
    "#c62828", // accent
    "#9e1d1d", // accent hover
    "#e4d9c0", // button secondary
    "#5e5a52", // divider
    "#b3181e", // danger
    "#8c1115", // danger strong
    "#157f3f", // success
    "#0f5e2f", // success strong
    "#d9a400", // warning
    "#141210", // shadow
    "rgba(28, 26, 23, 0.35)", // overlay
    "rgba(240, 204, 92, 0.5)", // mention bg
    "#4d3908", // mention text
    "rgba(240, 204, 92, 0.25)", // mention row
];

/// "Bubblegum": a soft light theme in pastel pink and lavender with a deeper
/// pink accent.
const BUBBLEGUM: [&str; 30] = [
    "#fae9f2", // bg primary
    "#f5dfec", // bg secondary
    "#efd4e5", // bg tertiary
    "#e8daef", // bg floating
    "#ffffff", // bg input
    "#f7e4f2", // bg user panel
    "#f1dbeb", // bg hover
    "#ebd2ea", // bg selected
    "#e6d7f0", // bg accent subtle
    "#42213c", // text strong
    "#533049", // text normal
    "#7c5e75", // text muted
    "#9a8295", // text faint
    "#7c5a72", // interactive
    "#7a4fae", // text link
    "#ffffff", // text on accent
    "#c9356b", // accent
    "#a62a58", // accent hover
    "#e4d2e8", // button secondary
    "#c6a8c2", // divider
    "#ba2f42", // danger
    "#991f30", // danger strong
    "#20794f", // success
    "#175e3d", // success strong
    "#8c6458", // warning
    "#4b2545", // shadow
    "rgba(66, 33, 60, 0.35)", // overlay
    "rgba(236, 178, 220, 0.7)", // mention bg
    "#4d1d40", // mention text
    "rgba(236, 178, 220, 0.35)", // mention row
];

/// "Game Boy": the four-shade Game Boy green palette, a light scheme — the
/// screen surface is the palest olive, the rail and dark fills the mid green,
/// and all text the two dark shades.
const GAMEBOY: [&str; 30] = [
    "#9bbc0f", // bg primary (palest screen green)
    "#8bac0f", // bg secondary
    "#306230", // bg tertiary (the dark rail)
    "#8bac0f", // bg floating
    "#9bbc0f", // bg input (same pale screen so text reads)
    "#8bac0f", // bg user panel
    "#8bac0f", // bg hover (second-lightest so dark text reads)
    "#8bac0f", // bg selected (light enough for dark selected text)
    "#8bac0f", // bg accent subtle
    "#0f380f", // text strong
    "#0f380f", // text normal
    "#306230", // text muted
    "#306230", // text faint
    "#0f380f", // interactive
    "#0f380f", // text link
    "#9bbc0f", // text on accent (pale on the dark fill)
    "#0f380f", // accent (darkest line-art green)
    "#306230", // accent hover (lighter dark green)
    "#8bac0f", // button secondary
    "#306230", // divider
    "#0f380f", // danger
    "#0f380f", // danger strong
    "#306230", // success
    "#0f380f", // success strong
    "#306230", // warning
    "#0f380f", // shadow
    "rgba(15, 56, 15, 0.6)", // overlay
    "rgba(48, 98, 48, 0.4)", // mention bg
    "#0f380f", // mention text
    "rgba(48, 98, 48, 0.15)", // mention row
];

/// "Windows 95": grey window panels on a teal desktop, navy title-bar
/// accents, black text and grey bevel-like dividers.
const WIN95: [&str; 30] = [
    "#c0c0c0", // bg primary
    "#c0c0c0", // bg secondary
    "#008080", // bg tertiary (the teal desktop behind the app)
    "#c0c0c0", // bg floating
    "#ffffff", // bg input (classic white text fields)
    "#a8a8a8", // bg user panel
    "#d8d8d8", // bg hover
    "#8fa8d0", // bg selected (the steel-blue selection wash)
    "#c8d4e8", // bg accent subtle
    "#000000", // text strong
    "#000000", // text normal
    "#595959", // text muted
    "#707070", // text faint
    "#595959", // interactive
    "#000080", // text link (navy)
    "#ffffff", // text on accent
    "#000080", // accent (title-bar navy)
    "#0000a0", // accent hover
    "#a9a9a9", // button secondary
    "#808080", // divider (bevel grey)
    "#800000", // danger (maroon)
    "#800000", // danger strong
    "#004d00", // success
    "#00393a", // success strong
    "#7f6000", // warning
    "#000000", // shadow
    "rgba(0, 0, 0, 0.5)", // overlay
    "rgba(0, 0, 128, 0.15)", // mention bg
    "#000080", // mention text
    "rgba(0, 0, 128, 0.08)", // mention row
];

/// "VHS": late-night tape — near-black surfaces, CRT-amber text and accents,
/// and a REC red for danger and mentions.
const VHS: [&str; 30] = [
    "#0f0f13", // bg primary
    "#141418", // bg secondary
    "#08080a", // bg tertiary
    "#101014", // bg floating
    "#1a1a20", // bg input
    "#0c0c10", // bg user panel
    "#1c1c24", // bg hover
    "#26262e", // bg selected
    "#33270f", // bg accent subtle (amber tint)
    "#ffc060", // text strong
    "#ffb000", // text normal (CRT amber)
    "#c89a4e", // text muted
    "#8a6d3a", // text faint
    "#e0a860", // interactive
    "#7ec8e3", // text link (cold scanline blue)
    "#101014", // text on accent (dark on amber fills)
    "#ff9a3c", // accent (CRT amber-orange)
    "#cc7d2e", // accent hover
    "#3a3a42", // button secondary
    "#2a2a30", // divider
    "#ff4b4b", // danger (REC red)
    "#c81f2d", // danger strong
    "#47c75a", // success (phosphor green)
    "#2f9a44", // success strong
    "#ffcc55", // warning
    "#000000", // shadow
    "rgba(0, 0, 0, 0.65)", // overlay
    "rgba(200, 31, 45, 0.25)", // mention bg (REC red)
    "#ff8f8f", // mention text
    "rgba(200, 31, 45, 0.12)", // mention row
];

/// "Blockbuster": video-store navy with ticket-stub yellow accents and cream
/// text.
const BLOCKBUSTER: [&str; 30] = [
    "#002355", // bg primary (house navy)
    "#001a40", // bg secondary
    "#000f2b", // bg tertiary
    "#000a20", // bg floating
    "#002f66", // bg input
    "#00173a", // bg user panel
    "#002d6b", // bg hover
    "#003a7f", // bg selected
    "#0d2e52", // bg accent subtle
    "#f5f0dc", // text strong (ticket cream)
    "#e8dfc4", // text normal
    "#9aa8b8", // text muted
    "#72808e", // text faint
    "#c9d6e2", // interactive
    "#ffd700", // text link (stub yellow)
    "#001a40", // text on accent (navy on yellow)
    "#ffd700", // accent (ticket-stub yellow)
    "#e0b400", // accent hover
    "#0f2c55", // button secondary
    "#00395f", // divider
    "#ff5a5a", // danger
    "#d92e4f", // danger strong
    "#3fb86e", // success
    "#2a8a52", // success strong
    "#ff9d3b", // warning
    "#000000", // shadow
    "rgba(0, 0, 20, 0.65)", // overlay
    "rgba(255, 215, 0, 0.25)", // mention bg
    "#ffea9d", // mention text
    "rgba(255, 215, 0, 0.10)", // mention row
];

/// The themes the user can pick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeName {
    Dark,
    Light,
    Purple,
    Sunset,
    Miami,
    Memphis,
    Bubblegum,
    GameBoy,
    Win95,
    Vhs,
    Blockbuster,
}

impl ThemeName {
    pub const ALL: [ThemeName; 11] = [
        ThemeName::Dark,
        ThemeName::Light,
        ThemeName::Purple,
        ThemeName::Sunset,
        ThemeName::Miami,
        ThemeName::Memphis,
        ThemeName::Bubblegum,
        ThemeName::GameBoy,
        ThemeName::Win95,
        ThemeName::Vhs,
        ThemeName::Blockbuster,
    ];

    /// The stored name ("dark" / "light" / "purple" / "sunset" / "miami" / "memphis" / "bubblegum" / "gameboy" / "win95" / "vhs" / "blockbuster").
    pub fn key(self) -> &'static str {
        match self {
            ThemeName::Dark => "dark",
            ThemeName::Light => "light",
            ThemeName::Purple => "purple",
            ThemeName::Sunset => "sunset",
            ThemeName::Miami => "miami",
            ThemeName::Memphis => "memphis",
            ThemeName::Bubblegum => "bubblegum",
            ThemeName::GameBoy => "gameboy",
            ThemeName::Win95 => "win95",
            ThemeName::Vhs => "vhs",
            ThemeName::Blockbuster => "blockbuster",
        }
    }

    /// The name shown in Settings.
    pub fn label(self) -> &'static str {
        match self {
            ThemeName::Dark => "Dark",
            ThemeName::Light => "Light",
            ThemeName::Purple => "Dark Purple",
            ThemeName::Sunset => "Sunset",
            ThemeName::Miami => "Miami",
            ThemeName::Memphis => "Memphis",
            ThemeName::Bubblegum => "Bubblegum",
            ThemeName::GameBoy => "Game Boy",
            ThemeName::Win95 => "Windows 95",
            ThemeName::Vhs => "VHS",
            ThemeName::Blockbuster => "Blockbuster",
        }
    }

    pub fn from_key(key: &str) -> Option<ThemeName> {
        ThemeName::ALL.into_iter().find(|t| t.key() == key)
    }

    fn palette(self) -> &'static [&'static str; 30] {
        match self {
            ThemeName::Dark => &DARK,
            ThemeName::Light => &LIGHT,
            ThemeName::Purple => &PURPLE,
            ThemeName::Sunset => &SUNSET,
            ThemeName::Miami => &MIAMI,
            ThemeName::Memphis => &MEMPHIS,
            ThemeName::Bubblegum => &BUBBLEGUM,
            ThemeName::GameBoy => &GAMEBOY,
            ThemeName::Win95 => &WIN95,
            ThemeName::Vhs => &VHS,
            ThemeName::Blockbuster => &BLOCKBUSTER,
        }
    }

    /// This theme's value for a role (by index), for previews.
    pub fn value(self, role: &str) -> &'static str {
        role_index(role).map_or(BG_PRIMARY, |i| self.palette()[i])
    }
}

/// The active theme: a palette, the user's accent if they picked one, and a
/// custom palette when one is installed. `name` is the built-in the surface
/// falls back to for any role the custom colours do not cover.
#[derive(Clone)]
pub(crate) struct Theme {
    name: ThemeName,
    accent: Option<String>,
    custom: Option<Vec<String>>,
}

impl Theme {
    fn value(&self, i: usize) -> &str {
        if let (Some(a), ACCENT_INDEX) = (&self.accent, i) {
            return a.as_str();
        }
        match self.custom.as_ref().and_then(|c| c.get(i)) {
            Some(v) if !v.is_empty() => v.as_str(),
            _ => self.name.palette()[i],
        }
    }

    /// The 30 colours in role order, the user's accent among them.
    pub(crate) fn colors(&self) -> Vec<String> {
        (0..ROLES.len()).map(|i| self.value(i).to_string()).collect()
    }

    pub(crate) fn accent(&self) -> &str {
        self.value(ACCENT_INDEX)
    }

    /// The colour of [`well`] in this theme.
    fn well(&self) -> &str {
        let of = |role| role_index(role).map_or(role, |i| self.value(i));
        match crate::theme_io::contrast_ratio(of(TEXT_MUTED), of(BG_TERTIARY)) {
            Some(ratio) if ratio < READABLE => of(BG_INPUT),
            _ => of(BG_TERTIARY),
        }
    }
}

impl ThemeTokens for Theme {
    fn tokens(&self) -> Vec<TokenEntry> {
        let mut out: Vec<TokenEntry> = ROLES
            .iter()
            .enumerate()
            .map(|(i, (_, name))| TokenEntry { name, value: TokenValue::Color(Color(self.value(i).into())) })
            .collect();
        // The framework's host-surface tokens: the page behind the app and
        // the platform scrollbar.
        for (name, i) in [("color-background", 2), ("color-border-strong", 2)] {
            out.push(TokenEntry { name, value: TokenValue::Color(Color(self.value(i).into())) });
        }
        out.push(TokenEntry { name: "color-surface-alt", value: TokenValue::Color(Color("transparent".into())) });
        out.push(TokenEntry { name: WELL, value: TokenValue::Color(Color(self.well().into())) });
        out
    }
}

thread_local! {
    static CURRENT: Cell<ThemeName> = const { Cell::new(ThemeName::Dark) };
}

/// Install the saved theme and accent (call once before the first render).
pub fn install(name: Option<ThemeName>, accent: Option<String>) {
    let name = name.unwrap_or(ThemeName::Dark);
    CURRENT.with(|c| c.set(name));
    install_theme(Theme { name, accent, custom: None });
}

/// Install a saved custom palette at startup. `base` is the built-in the
/// surface falls back to (`"dark"` or `"light"`); `accent` overrides the
/// palette's own accent when given.
pub fn install_custom(base: &str, colors: &[String], accent: Option<String>) {
    let name = base_theme(base);
    CURRENT.with(|c| c.set(name));
    install_theme(Theme {
        name,
        accent,
        custom: Some(colors.to_vec()),
    });
}

/// The active theme's name, or the built-in a custom palette falls back to.
pub fn current() -> ThemeName {
    CURRENT.with(|c| c.get())
}

/// The custom palette in force, or None when a built-in theme is active.
pub fn current_custom() -> Option<Vec<String>> {
    active_theme().downcast_ref::<Theme>().and_then(|t| t.custom.clone())
}

/// The whole theme the app wears, for [`wear`] to put back after a preview.
pub(crate) fn worn() -> Theme {
    let active = runtime_core::untrack(active_theme);
    active.downcast_ref::<Theme>().cloned().unwrap_or(Theme { name: current(), accent: None, custom: None })
}

pub(crate) fn wear(theme: Theme) {
    CURRENT.with(|c| c.set(theme.name));
    set_theme(theme);
}

/// Switch themes. The accent goes back to the theme's own and the custom
/// palette is cleared.
pub fn set_theme_name(name: ThemeName) {
    CURRENT.with(|c| c.set(name));
    set_theme(Theme { name, accent: None, custom: None });
}

/// Recolour the accent within the active theme, custom palette included.
pub fn set_accent(accent: &str) {
    let custom = active_theme().downcast_ref::<Theme>().and_then(|t| t.custom.clone());
    set_theme(Theme {
        name: current(),
        accent: Some(accent.to_string()),
        custom,
    });
}

/// Switch to a custom palette: 30 colours in role order, with `base`
/// (`"dark"` or `"light"`) as the built-in fallback for roles the palette
/// does not cover, and the accent back to the palette's own.
///
/// A palette that is not 30 well-formed colours is refused: the call returns
/// false and the current theme is kept.
pub fn set_custom(base: &str, colors: &[String]) -> bool {
    if discord_server::custom_themes::palette_ok(colors).is_err() {
        return false;
    }
    let name = base_theme(base);
    CURRENT.with(|c| c.set(name));
    set_theme(Theme {
        name,
        accent: None,
        custom: Some(colors.to_vec()),
    });
    true
}

/// The built-in a custom palette's `base` names; anything else falls back to
/// Dark.
fn base_theme(base: &str) -> ThemeName {
    ThemeName::from_key(base).unwrap_or(ThemeName::Dark)
}

/// The index a palette's colour list has for role `value`.
pub fn role_index(value: &str) -> Option<usize> {
    ROLES.iter().position(|(v, _)| v.eq_ignore_ascii_case(value))
}

/// The style value for colour `value`: its role's token when it is a role
/// constant, otherwise the literal colour.
pub fn color(value: &str) -> Tokenized<Color> {
    match role_index(value) {
        Some(i) => Tokenized::token(ROLES[i].1, Color(ROLES[i].0.into())),
        None => Tokenized::Literal(Color(value.into())),
    }
}

/// The fill of what lies deeper than its surroundings and has text in it: a
/// search field, a key, a piece of code, a file's card. That is `BG_TERTIARY`,
/// or `BG_INPUT` in a theme that keeps its darkest colour for the rail and
/// could show no text on it.
pub fn well() -> Tokenized<Color> {
    Tokenized::token(WELL, Color(BG_TERTIARY.into()))
}

/// A colour that never follows the theme (swatches, theme previews).
pub fn fixed(value: &str) -> Tokenized<Color> {
    Tokenized::Literal(Color(value.into()))
}

/// The active theme's colour for `value` (a role constant; anything else is
/// returned as is), for places that take a plain `Color` such as icons.
/// Reading it inside a reactive closure re-runs the closure on a theme
/// change.
pub fn live(value: &str) -> Color {
    let Some(i) = role_index(value) else { return Color(value.into()) };
    let theme = active_theme();
    match theme.downcast_ref::<Theme>() {
        Some(t) => Color(t.value(i).into()),
        None => Color(ROLES[i].0.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use runtime_core::__with_fresh_world;

    #[test]
    fn role_values_are_distinct() {
        for (i, (a, _)) in ROLES.iter().enumerate() {
            for (b, _) in &ROLES[i + 1..] {
                assert!(!a.eq_ignore_ascii_case(b), "two roles share {a}");
            }
        }
    }

    #[test]
    fn dark_is_the_role_constants_and_accent_index_is_accent() {
        for (i, (v, _)) in ROLES.iter().enumerate() {
            assert_eq!(DARK[i], *v);
        }
        assert_eq!(ROLES[ACCENT_INDEX].0, ACCENT);
    }

    #[test]
    fn roles_resolve_to_tokens_and_others_stay_literal() {
        assert!(matches!(color(ACCENT), Tokenized::Token { name: "color-accent", .. }));
        assert!(matches!(color("#5865F2"), Tokenized::Token { name: "color-accent", .. }));
        assert!(matches!(color("#123456"), Tokenized::Literal(_)));
    }

    #[test]
    fn theme_names_round_trip() {
        for t in ThemeName::ALL {
            assert_eq!(ThemeName::from_key(t.key()), Some(t));
        }
        assert_eq!(ThemeName::Light.value(BG_PRIMARY), "#e9eaed");
    }

    #[test]
    fn text_can_be_read_in_the_wells_of_every_theme() {
        let mut lighter = Vec::new();
        for name in ThemeName::ALL {
            let theme = Theme { name, accent: None, custom: None };
            let ratio = crate::theme_io::contrast_ratio(name.value(TEXT_MUTED), theme.well()).unwrap();
            assert!(ratio >= READABLE, "{}: {ratio:.1}", name.label());
            if theme.well() != name.value(BG_TERTIARY) {
                lighter.push(name.label());
            }
        }
        assert_eq!(lighter, ["Game Boy", "Windows 95"]);
    }

    #[test]
    fn custom_palette_tokens_follow_roles_order() {
        let palette: Vec<String> = (0..30).map(|i| format!("#{:02x}0000", i + 1)).collect();
        __with_fresh_world(|| {
            install_custom("dark", &palette, None);
            let tokens = active_theme().downcast_ref::<Theme>().unwrap().tokens();
            for (i, (role, token_name)) in ROLES.iter().enumerate() {
                let entry = tokens.iter().find(|t| t.name == *token_name).unwrap();
                assert_eq!(entry.value, TokenValue::Color(Color(palette[i].clone())), "role {role}");
            }
            assert_eq!(current_custom(), Some(palette.clone()));
            assert_eq!(current(), ThemeName::Dark);
        });
    }

    #[test]
    fn set_theme_name_clears_the_custom_palette() {
        let palette: Vec<String> = ROLES.iter().map(|(v, _)| v.to_string()).collect();
        __with_fresh_world(|| {
            install_custom("light", &palette, None);
            assert_eq!(current_custom(), Some(palette.clone()));
            set_theme_name(ThemeName::Purple);
            assert_eq!(current_custom(), None);
            assert_eq!(current(), ThemeName::Purple);
        });
    }

    #[test]
    fn a_wrong_size_or_malformed_custom_palette_is_refused() {
        __with_fresh_world(|| {
            install(Some(ThemeName::Vhs), None);
            let short: Vec<String> = (0..29).map(|i| format!("#{i:02x}0000")).collect();
            assert!(!set_custom("dark", &short));
            let mut full: Vec<String> = (0..30).map(|i| format!("#{i:02x}0000")).collect();
            full[3] = "red".into();
            assert!(!set_custom("dark", &full));
            assert_eq!(current_custom(), None);
            assert_eq!(current(), ThemeName::Vhs);
        });
    }

    #[test]
    fn a_copy_of_every_built_in_palette_can_be_worn() {
        for name in ThemeName::ALL {
            let copy: Vec<String> = name.palette().iter().map(|v| v.to_string()).collect();
            __with_fresh_world(|| {
                install(None, None);
                assert!(set_custom("dark", &copy), "{}", name.label());
                assert_eq!(current_custom(), Some(copy.clone()));
            });
        }
    }

    #[test]
    fn a_preview_leaves_no_trace_once_the_worn_theme_is_back() {
        __with_fresh_world(|| {
            install(Some(ThemeName::Vhs), Some("#ff00ff".into()));
            let before = worn();
            assert_eq!(before.accent(), "#ff00ff");
            assert!(set_custom("light", &before.colors()));
            assert_eq!(worn().accent(), "#ff00ff");
            wear(before);
            assert_eq!(current(), ThemeName::Vhs);
            assert_eq!(current_custom(), None);
            assert_eq!(worn().accent(), "#ff00ff");
        });
    }

    #[test]
    fn set_accent_keeps_the_custom_palette() {
        let palette: Vec<String> = (0..30).map(|i| format!("#0{i:02x}00")).collect();
        __with_fresh_world(|| {
            install_custom("dark", &palette, None);
            set_accent("#ff00ff");
            assert_eq!(current_custom(), Some(palette.clone()));
            let tokens = active_theme().downcast_ref::<Theme>().unwrap().tokens();
            let accent = tokens.iter().find(|t| t.name == ROLES[ACCENT_INDEX].1).unwrap();
            assert_eq!(accent.value, TokenValue::Color(Color("#ff00ff".into())));
            let other = tokens.iter().find(|t| t.name == ROLES[0].1).unwrap();
            assert_eq!(other.value, TokenValue::Color(Color(palette[0].clone())));
        });
    }
}
