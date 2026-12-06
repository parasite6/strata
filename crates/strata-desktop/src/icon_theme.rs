// SPDX-License-Identifier: MIT

//! The installed freedesktop icon themes, so Settings can offer the file and folder
//! icons they draw. The choice itself is saved in [`crate::settings::Preferences::icon_theme`]:
//! empty draws Strata's bundled icons, [`FOLLOW_SYSTEM`] the desktop's, and any other value
//! names one of the [`InstalledTheme::id`]s here.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

/// Draw the bundled icons.
pub const BUILT_IN: &str = "";

/// Draw the icons of the desktop's current icon theme.
pub const FOLLOW_SYSTEM: &str = "system";

/// An icon theme installed for the freedesktop icon theme spec: `$XDG_DATA_HOME/icons`,
/// `~/.icons`, and each `$XDG_DATA_DIRS/icons`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledTheme {
    /// The directory name, as saved in the preference and passed to the theme lookup.
    pub id: String,
    /// The name its `index.theme` gives, for the menu.
    pub name: String,
}

impl InstalledTheme {
    /// The menu label for a saved choice: `None` for a theme that is no longer installed.
    pub fn label<'a>(themes: &'a [Self], id: &str) -> Option<&'a str> {
        themes
            .iter()
            .find(|theme| theme.id == id)
            .map(|theme| theme.name.as_str())
    }
}

/// Every installed theme that draws icons, by display name.
pub fn installed() -> Vec<InstalledTheme> {
    installed_in(&roots())
}

fn roots() -> Vec<PathBuf> {
    let mut roots = vec![
        glib::user_data_dir().join("icons"),
        glib::home_dir().join(".icons"),
    ];
    roots.extend(glib::system_data_dirs().iter().map(|dir| dir.join("icons")));
    roots
}

/// Themes in `roots`, first root's copy winning a shared id, sorted by display name.
/// Cursor-only, hidden, and unreadable themes are left out: they draw no file icons.
pub fn installed_in(roots: &[PathBuf]) -> Vec<InstalledTheme> {
    let mut seen = HashSet::new();
    let mut themes = roots
        .iter()
        .filter_map(|root| std::fs::read_dir(root).ok())
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let id = entry.file_name().into_string().ok()?;
            let name = display_name(&entry.path().join("index.theme"))?;
            seen.insert(id.clone())
                .then_some(InstalledTheme { id, name })
        })
        .filter(|theme| !matches!(theme.id.as_str(), "hicolor" | "default" | "locolor"))
        .collect::<Vec<_>>();
    themes.sort_by_key(|theme| theme.name.to_lowercase());
    themes
}

/// `None` for cursor-only, hidden, or unreadable themes: the spec's `Directories` must be
/// filled with at least one icon directory for the theme to draw any.
pub fn display_name(index: &Path) -> Option<String> {
    let file = glib::KeyFile::new();
    file.load_from_file(index, glib::KeyFileFlags::NONE).ok()?;
    let group = "Icon Theme";
    let hidden = file.boolean(group, "Hidden").unwrap_or(false);
    let has_directories = file
        .string(group, "Directories")
        .is_ok_and(|directories| !directories.trim().is_empty());
    if hidden || !has_directories {
        return None;
    }
    file.string(group, "Name").ok().map(|name| name.to_string())
}

#[cfg(test)]
mod tests;
