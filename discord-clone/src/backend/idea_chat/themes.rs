//! Custom colour themes on idea-chat: nothing on this server's model carries
//! them, so they live in the browser — the same `platform_storage` store
//! `crate::auth` uses, one key per signed-in account holding a JSON list of
//! `CustomTheme` in save order. The logic is pure functions over that list so
//! the unit tests need no browser: validation, replace-by-name, the cap,
//! rename conflicts and delete match `discord_server::custom_themes`.

use serde_json;

use crate::backend::*;

use discord_server::custom_themes::{name_ok, palette_ok, BASES, MAX_PER_USER};

/// The storage key prefix: one theme list per signed-in account.
const KEY_PREFIX: &str = "idea_chat.custom_themes.";

fn store() -> std::sync::Arc<dyn storage::Storage> {
    crate::auth::store()
}

fn key(account: &str) -> String {
    KEY_PREFIX.to_owned() + account
}

fn bad_name() -> String {
    "a theme name is 2-32 letters, digits, underscores, dashes or spaces".into()
}

/// Validate and store (or replace in place) one theme in the list.
pub(crate) fn save(
    themes: &mut Vec<CustomTheme>,
    name: String,
    base: String,
    colors: Vec<String>,
) -> Result<CustomTheme, String> {
    if !name_ok(&name) {
        return Err(bad_name());
    }
    if !BASES.into_iter().any(|b| b == &base) {
        return Err("a custom theme must say which built-in palette it started from: dark or light".into());
    }
    palette_ok(&colors)?;
    let theme = CustomTheme { name, base, colors };
    match themes.iter().position(|t| t.name == theme.name) {
        Some(i) => themes[i] = theme.clone(),
        None => {
            if themes.len() >= MAX_PER_USER {
                return Err("you already have too many custom themes".into());
            }
            themes.push(theme.clone());
        }
    }
    Ok(theme)
}

/// Rename one theme in the list, unless another already has the new name.
pub(crate) fn rename(
    themes: &mut Vec<CustomTheme>,
    from: String,
    to: String,
) -> Result<CustomTheme, String> {
    if !name_ok(&to) {
        return Err(bad_name());
    }
    let Some(existing) = themes.iter().find(|t| t.name == from).cloned() else {
        return Err("no such theme".into());
    };
    if themes.iter().any(|t| t.name == to) {
        return Err("a theme with that name already exists".into());
    }
    let renamed = CustomTheme { name: to, base: existing.base, colors: existing.colors };
    let at = themes.iter().position(|t| t.name == existing.name).unwrap();
    themes[at] = renamed.clone();
    Ok(renamed)
}

/// Drop one theme from the list; an unknown name is refused like the server's.
pub(crate) fn remove(themes: &mut Vec<CustomTheme>, name: String) -> Result<(), String> {
    match themes.iter().position(|t| t.name == name) {
        None => Err("no such theme".into()),
        Some(i) => {
            themes.remove(i);
            Ok(())
        }
    }
}

fn load(account: &str) -> Vec<CustomTheme> {
    let held = store().get_now(&key(account)).ok().flatten().unwrap_or_default();
    serde_json::from_str::<Vec<CustomTheme>>(&held).unwrap_or_default()
}

/// The account `from` is called `to` now: its themes go along.
pub(crate) fn username_changed(from: &str, to: &str) {
    crate::auth::move_stored(&key(from), &key(to));
}

fn persist(account: &str, themes: &[CustomTheme]) -> Result<(), ServerError> {
    let encoded = serde_json::to_string(themes).unwrap_or_default();
    store().set_now(&key(account), &encoded).map_err(|_| ServerError::failed("this device has no room for the theme"))
}

impl ThemesApi for IdeaChatBackend {
    async fn list_custom_themes() -> Result<Vec<CustomTheme>, ServerError> {
        Ok(load(&crate::auth::current_username()))
    }

    async fn save_custom_theme(
        name: String,
        base: String,
        colors: Vec<String>,
    ) -> Result<CustomTheme, ServerError> {
        let account = crate::auth::current_username();
        let mut themes = load(&account);
        let theme = save(&mut themes, name, base, colors)
            .map_err(ServerError::failed)?;
        persist(&account, &themes)?;
        Ok(theme)
    }

    async fn rename_custom_theme(
        from: String,
        to: String,
    ) -> Result<CustomTheme, ServerError> {
        let account = crate::auth::current_username();
        let mut themes = load(&account);
        let theme = rename(&mut themes, from, to).map_err(ServerError::failed)?;
        persist(&account, &themes)?;
        Ok(theme)
    }

    async fn delete_custom_theme(name: String) -> Result<(), ServerError> {
        let account = crate::auth::current_username();
        let mut themes = load(&account);
        remove(&mut themes, name).map_err(ServerError::failed)?;
        persist(&account, &themes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use discord_server::custom_themes::COLOR_COUNT;

    fn theme(name: &str) -> CustomTheme {
        CustomTheme {
            name: name.to_string(),
            base: "dark".to_string(),
            colors: vec!["#112233".to_string(); COLOR_COUNT],
        }
    }

    #[test]
    fn save_appends_in_order_and_replaces_by_name() {
        let mut list = Vec::new();
        save(&mut list, theme("alpha").name, "dark".into(), theme("alpha").colors).unwrap();
        save(&mut list, "beta".into(), "light".into(), vec!["#ffffff".to_string(); COLOR_COUNT]).unwrap();
        assert_eq!(list[0].name, "alpha");
        assert_eq!(list[1].name, "beta");
        let saved = save(&mut list, "alpha".into(), "light".into(), vec!["#000000".to_string(); COLOR_COUNT]).unwrap();
        assert_eq!(saved.base, "light");
        assert_eq!(list.len(), 2); // replace, not a ninth slot
        assert_eq!(list[0].name, "alpha"); // order kept
    }

    #[test]
    fn save_refuses_the_ninth_new_theme_but_still_replaces() {
        let mut list = (0..MAX_PER_USER).map(|i| theme(&format!("t{i}"))).collect();
        assert_eq!(
            save(&mut list, "extra".into(), "dark".into(), theme("x").colors).unwrap_err(),
            "you already have too many custom themes"
        );
        save(&mut list, "t3".into(), "light".into(), theme("x").colors).unwrap();
        assert_eq!(list.len(), MAX_PER_USER);
    }

    #[test]
    fn rename_refuses_unknown_and_taken_names() {
        let mut list = vec![theme("alpha"), theme("beta")];
        assert_eq!(rename(&mut list, "gone".into(), "gamma".into()).unwrap_err(), "no such theme");
        assert_eq!(
            rename(&mut list, "alpha".into(), "beta".into()).unwrap_err(),
            "a theme with that name already exists"
        );
        rename(&mut list, "alpha".into(), "gamma".into()).unwrap();
        assert_eq!(list[0].name, "gamma");
        assert_eq!(rename(&mut list, "gamma".into(), "x".into()).unwrap_err(), bad_name());
    }

    #[test]
    fn delete_removes_and_refuses_unknown() {
        let mut list = vec![theme("alpha"), theme("beta")];
        remove(&mut list, "alpha".into()).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "beta");
        assert_eq!(remove(&mut list, "alpha".into()).unwrap_err(), "no such theme");
    }

    #[test]
    fn save_refuses_bad_names_bases_and_palettes() {
        let good = vec!["#112233".to_string(); COLOR_COUNT];
        let mut list = Vec::new();
        assert_eq!(save(&mut list, "x".into(), "dark".into(), good.clone()).unwrap_err(), bad_name());
        assert_eq!(
            save(&mut list, "ok".into(), "rainbow".into(), good.clone()).unwrap_err(),
            "a custom theme must say which built-in palette it started from: dark or light"
        );
        assert_eq!(
            save(&mut list, "ok".into(), "dark".into(), good[..COLOR_COUNT - 1].to_vec()).unwrap_err(),
            format!("a theme needs {COLOR_COUNT} colours, got {}", COLOR_COUNT - 1)
        );
        assert_eq!(
            save(&mut list, "ok".into(), "dark".into(), vec!["not-a-hex".to_string(); COLOR_COUNT]).unwrap_err(),
            "every colour must look like #5865f2 or rgba(88, 101, 242, 0.5)"
        );
        assert!(list.is_empty());
    }
}
