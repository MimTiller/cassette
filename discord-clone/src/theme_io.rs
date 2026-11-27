//! Import and export of custom theme JSON. Pure logic, no UI: `export_json`
//! writes the shape, `import_json` reads it, validates against
//! `discord_server::custom_themes` and warns about low text contrast.
//! A role filled from the base palette can be an rgba value, so the
//! `palette_ok` check runs only when every colour is a plain hex.

use runtime_shared::__serde_json as serde_json;
use serde_json::Value;

use discord_server::custom_themes::{color_ok, name_ok, palette_ok};

use crate::theme::{ThemeName, ROLES};

/// A theme read from JSON: name, base, the 30 colours in role order, and any
/// contrast warnings.
#[derive(Debug, Clone, PartialEq)]
pub struct Imported {
    pub name: String,
    pub base: String,
    /// One colour per role, in `ROLES` order.
    pub colors: Vec<String>,
    pub warnings: Vec<String>,
}

/// The text-on-background pairs checked for WCAG contrast at import.
const CONTRAST_PAIRS: [(&str, &str); 5] = [
    ("color-text-strong", "color-bg-primary"),
    ("color-text-normal", "color-bg-primary"),
    ("color-text-muted", "color-bg-primary"),
    ("color-text-link", "color-bg-primary"),
    ("color-text-on-accent", "color-accent"),
];

const CONTRAST_MIN: f64 = 4.5;

/// A built-in theme's 30 colours in `ROLES` order (its export payload).
pub fn builtin_colors(name: ThemeName) -> Vec<String> {
    ROLES.iter().map(|(_, token)| name.value(token).to_string()).collect()
}

/// The `base` a built-in theme exports as: Light is "light", every other "dark".
pub fn builtin_base(name: ThemeName) -> &'static str {
    if name == ThemeName::Light {
        "light"
    } else {
        "dark"
    }
}

/// Write the JSON shape, roles in `ROLES` order, pretty enough to paste.
pub fn export_json(name: &str, base: &str, colors: &[String]) -> String {
    let esc = |s: &str| Value::String(s.to_string()).to_string();
    let mut out = format!(
        "{{\n  \"name\": {},\n  \"base\": {},\n  \"colors\": {{\n",
        esc(name),
        esc(base)
    );
    for (i, (_, token)) in ROLES.iter().enumerate() {
        out.push_str(&format!("    \"{}\": {}", token, esc(&colors[i])));
        if i + 1 < ROLES.len() {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str("  }\n}");
    out
}

/// Read the JSON shape. A missing role is filled from the base built-in
/// palette; unknown extra keys are ignored. Low contrast only warns.
pub fn import_json(text: &str) -> Result<Imported, String> {
    let parsed: Value =
        serde_json::from_str(text).map_err(|_| "the text is not valid JSON.".to_string())?;
    let obj = parsed
        .as_object()
        .ok_or("the JSON must be an object with name, base and colors.")?;
    let name = obj
        .get("name")
        .and_then(Value::as_str)
        .ok_or("the JSON needs a name string.")?;
    if !name_ok(name) {
        return Err("a theme name is 2-32 letters, digits, underscores, dashes or spaces.".into());
    }
    let base = obj
        .get("base")
        .and_then(Value::as_str)
        .ok_or("the JSON needs a base string.")?;
    let base_theme = match base {
        "dark" => ThemeName::Dark,
        "light" => ThemeName::Light,
        _ => return Err("the base must be \"dark\" or \"light\".".into()),
    };
    let colors = obj
        .get("colors")
        .and_then(Value::as_object)
        .ok_or("the colors must be an object of token names to hex colours.")?;

    let mut filled: Vec<String> = Vec::with_capacity(ROLES.len());
    for (role, token) in ROLES.iter() {
        match colors.get(*token) {
            Some(value) => {
                let given = value
                    .as_str()
                    .ok_or(format!("the {} value must be a string.", token))?;
                if !color_ok(given) {
                    return Err(format!("{} must be a #rrggbb hex colour.", token));
                }
                filled.push(given.to_string());
            }
            None => filled.push(base_theme.value(role).to_string()),
        }
    }
    if filled.iter().all(|c| color_ok(c)) {
        palette_ok(&filled)?;
    }

    let mut warnings = Vec::new();
    for (text_token, bg_token) in CONTRAST_PAIRS {
        let t = token_index(text_token);
        let b = token_index(bg_token);
        if let Some(ratio) = contrast_ratio(&filled[t], &filled[b]) {
            if ratio < CONTRAST_MIN {
                warnings.push(format!(
                    "low contrast: {} on {} is {:.1}:1 (below {:.1}:1).",
                    text_token, bg_token, ratio, CONTRAST_MIN
                ));
            }
        }
    }

    Ok(Imported {
        name: name.to_string(),
        base: base.to_string(),
        colors: filled,
        warnings,
    })
}

fn token_index(token: &str) -> usize {
    ROLES.iter().position(|(_, name)| *name == token).unwrap()
}

/// WCAG 2.1 contrast ratio of two `#rrggbb` colours; None when either is not
/// a plain hex colour (an rgba role has no ratio).
pub fn contrast_ratio(a: &str, b: &str) -> Option<f64> {
    let lum = |hex: &str| -> Option<f64> {
        if !color_ok(hex) {
            return None;
        }
        let chan = |i: usize| -> Option<f64> {
            let c = u8::from_str_radix(&hex[1 + i * 2..1 + i * 2 + 2], 16).ok()? as f64 / 255.0;
            Some(if c <= 0.03928 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            })
        };
        Some(0.2126 * chan(0)? + 0.7152 * chan(1)? + 0.0722 * chan(2)?)
    };
    let la = lum(a)?;
    let lb = lum(b)?;
    Some((la.max(lb) + 0.05) / (la.min(lb) + 0.05))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme;

    fn hex_palette() -> Vec<String> {
        ROLES.iter().map(|(v, _)| v.to_string()).collect::<Vec<_>>()
    }

    #[test]
    fn round_trip_gives_the_same_colors() {
        let mut palette = hex_palette();
        for value in &mut palette {
            if !color_ok(value) {
                *value = "#3c47c0".into(); // a plain-hex stand-in for an rgba role
            }
        }
        let json = export_json("My Theme", "dark", &palette);
        let imported = import_json(&json).unwrap();
        assert_eq!(imported.name, "My Theme");
        assert_eq!(imported.base, "dark");
        assert_eq!(imported.colors, palette);
    }

    #[test]
    fn a_missing_role_fills_from_the_base() {
        let json = r##"{"name":"fill","base":"dark","colors":{"color-accent":"#303030","color-text-normal":"#6e6e6e"}}"##;
        let imported = import_json(json).unwrap();
        assert_eq!(imported.colors.len(), 30);
        assert_eq!(imported.colors[token_index("color-text-normal")], "#6e6e6e");
        // Filled roles come from the built-in dark palette, rgba included.
        assert_eq!(
            imported.colors[token_index("color-text-strong")],
            theme::ThemeName::Dark.value(theme::TEXT_STRONG)
        );
        assert_eq!(
            imported.colors[token_index("color-overlay")],
            theme::ThemeName::Dark.value(theme::OVERLAY)
        );
        assert_eq!(imported.colors[token_index("color-accent")], "#303030");
    }

    #[test]
    fn a_bad_hex_is_refused_and_names_the_role() {
        let err = import_json(r##"{"name":"bad","base":"dark","colors":{"color-accent":"#zzz"}}"##)
            .unwrap_err();
        assert_eq!(err, "color-accent must be a #rrggbb hex colour.");
    }

    #[test]
    fn wrong_shapes_are_refused() {
        assert_eq!(
            import_json("not json").unwrap_err(),
            "the text is not valid JSON."
        );
        assert_eq!(
            import_json(r##"{"name":"ok","base":"dark","colors":[]}"##).unwrap_err(),
            "the colors must be an object of token names to hex colours."
        );
        assert_eq!(
            import_json(r##"{"name":"ok","base":"purple","colors":{}}"##).unwrap_err(),
            "the base must be \"dark\" or \"light\"."
        );
        assert_eq!(
            import_json(r##"{"name":"x","base":"dark","colors":{}}"##).unwrap_err(),
            "a theme name is 2-32 letters, digits, underscores, dashes or spaces."
        );
    }

    #[test]
    fn a_low_contrast_theme_warns_and_still_imports() {
        let json = r##"{"name":"dim","base":"dark","colors":{"color-bg-primary":"#000000","color-text-muted":"#6e6e6e"}}"##;
        let imported = import_json(json).unwrap();
        assert_eq!(imported.warnings.len(), 1);
        assert!(
            imported.warnings[0].starts_with("low contrast: color-text-muted on color-bg-primary")
        );
        assert_eq!(imported.colors[0], "#000000");
    }

    #[test]
    fn built_in_helpers_follow_the_role_order_and_base_rule() {
        for name in ThemeName::ALL {
            let colors = builtin_colors(name);
            assert_eq!(colors.len(), ROLES.len());
            for (i, (_, token)) in ROLES.iter().enumerate() {
                assert_eq!(colors[i], name.value(token));
            }
            let base = if name == ThemeName::Light { "light" } else { "dark" };
            assert_eq!(builtin_base(name), base);
            // A hex-only built-in round-trips through import unchanged.
            if colors.iter().all(|c| color_ok(c)) {
                let imported = import_json(&export_json(name.key(), base, &colors)).unwrap();
                assert_eq!(imported.colors, colors);
            }
        }
    }

    #[test]
    fn black_on_white_is_21() {
        let ratio = contrast_ratio("#000000", "#ffffff").unwrap();
        assert!((ratio - 21.0).abs() < 0.01);
        assert_eq!(contrast_ratio("rgba(0,0,0,0.6)", "#ffffff"), None);
    }
}
