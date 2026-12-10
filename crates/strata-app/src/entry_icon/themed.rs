// SPDX-License-Identifier: MIT

//! The freedesktop icon names an entry asks an installed icon theme for.
//!
//! The names are the content type's own themed icon (`GThemedIcon`'s list), as GTK's
//! file chooser shows them, with the folder place names a desktop uses for Home and its
//! standard folders. Symbolic-only names are dropped so a monochrome theme icon never
//! replaces a recognisable bundled one.

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    rc::Rc,
};

use glib::prelude::*;
use strata_core::model::FileEntry;

const NAME_CACHE_LIMIT: usize = 4096;

thread_local! {
    /// Content-type names by lowercased file name: a folder's refill asks for each name once,
    /// and every row of that type shares the list.
    static FILE_NAMES: RefCell<HashMap<String, Rc<Vec<String>>>> = RefCell::new(HashMap::new());
    /// Folder names by path: standard places cost several user-directory lookups.
    static FOLDER_NAMES: RefCell<HashMap<PathBuf, Rc<Vec<String>>>> = RefCell::new(HashMap::new());
    /// The chosen theme's own icon names, scanned once per theme.
    static OWN_STEMS: RefCell<Option<(String, Rc<HashSet<String>>)>> = const { RefCell::new(None) };
}

/// Forgets the chosen theme's own icon names; the next listing scans the new theme.
pub(crate) fn clear_own_stems() {
    OWN_STEMS.with_borrow_mut(|cache| *cache = None);
}

/// The theme icon names for `entry`, most specific first.
pub(crate) fn names(entry: &FileEntry) -> Rc<Vec<String>> {
    if entry.is_directory() {
        return folder_names(entry.location.native_path());
    }
    own_first(file_names(&entry.display_name))
}

/// Puts the names the chosen theme itself ships before the ones only its parents carry: a
/// theme that spells a type its own way (`text-x-script`) must not lose to a parent's name
/// for the same type (`text-x-shellscript`) whose art the parent happens to have.
pub(super) fn own_first(names: Rc<Vec<String>>) -> Rc<Vec<String>> {
    let Some(theme) = super::lookup_theme() else {
        return names;
    };
    let stems = own_stems(&theme);
    let own = |name: &&String| stems.contains(name.as_str());
    if !names.iter().any(|name| !own(&name)) || !names.iter().any(|name| own(&name)) {
        return names;
    }
    let mut ordered: Vec<String> = names.iter().filter(own).cloned().collect();
    ordered.extend(names.iter().filter(|name| !own(name)).cloned());
    Rc::new(ordered)
}

fn own_stems(theme: &str) -> Rc<HashSet<String>> {
    OWN_STEMS.with_borrow_mut(|cache| {
        if let Some((cached, stems)) = cache
            && cached == theme
        {
            return stems.clone();
        }
        let stems = Rc::new(scan_theme_stems(theme));
        *cache = Some((theme.to_owned(), stems.clone()));
        stems
    })
}

/// Every icon name `theme` ships itself, ignoring the themes it inherits.
fn scan_theme_stems(theme: &str) -> HashSet<String> {
    let mut stems = HashSet::new();
    for root in icon_roots() {
        let dir = root.join(theme);
        if dir.is_dir() {
            collect_stems(&dir, 0, &mut stems);
        }
    }
    stems
}

fn collect_stems(dir: &Path, depth: usize, stems: &mut HashSet<String>) {
    // Categories hold size directories: `mimetypes/scalable`, `places/64`.
    if depth > 2 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_stems(&path, depth + 1, stems);
        } else if matches!(
            path.extension().and_then(|extension| extension.to_str()),
            Some("svg" | "png")
        ) && let Some(stem) = path.file_stem().and_then(|stem| stem.to_str())
        {
            stems.insert(stem.to_owned());
        }
    }
}

/// The icon roots the freedesktop lookup searches, read from the environment like the lookup
/// itself: GLib caches these per process, so a test's own XDG directories would not reach it.
fn icon_roots() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut roots = Vec::new();
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| home.as_ref().map(|home| home.join(".local/share")));
    if let Some(data_home) = data_home {
        roots.push(data_home.join("icons"));
    }
    if let Some(home) = home {
        roots.push(home.join(".icons"));
    }
    let data_dirs =
        std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".to_owned());
    roots.extend(
        std::env::split_paths(&data_dirs)
            .filter(|dir| !dir.as_os_str().is_empty())
            .map(|dir| dir.join("icons")),
    );
    roots
}

fn file_names(file_name: &str) -> Rc<Vec<String>> {
    let key = file_name.to_lowercase();
    if let Some(found) = FILE_NAMES.with_borrow(|cache| cache.get(&key).cloned()) {
        return found;
    }
    let names = Rc::new(content_type_icon_names(file_name));
    FILE_NAMES.with_borrow_mut(|cache| {
        if cache.len() >= NAME_CACHE_LIMIT {
            cache.clear();
        }
        cache.insert(key, names.clone());
    });
    names
}

fn content_type_icon_names(file_name: &str) -> Vec<String> {
    let (content_type, _) = gio::content_type_guess(Some(file_name), None::<&[u8]>);
    let mut names = gio::content_type_get_icon(&content_type)
        .downcast::<gio::ThemedIcon>()
        .map(|icon| {
            icon.names()
                .iter()
                .map(|name| name.to_string())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    names.retain(|name| !name.ends_with("-symbolic"));
    names
}

pub(crate) fn folder_names(path: Option<&Path>) -> Rc<Vec<String>> {
    let key = path.map(Path::to_path_buf).unwrap_or_default();
    if let Some(found) = FOLDER_NAMES.with_borrow(|cache| cache.get(&key).cloned()) {
        return found;
    }
    let names = Rc::new(match path.and_then(special_folder_name) {
        Some(special) => vec![special.to_owned(), "folder".to_owned()],
        None => vec!["folder".to_owned()],
    });
    FOLDER_NAMES.with_borrow_mut(|cache| {
        if cache.len() >= NAME_CACHE_LIMIT {
            cache.clear();
        }
        cache.insert(key, names.clone());
    });
    names
}

fn special_folder_name(path: &Path) -> Option<&'static str> {
    special_places().get(path).copied()
}

/// The standard places by path: one `user-dirs.dirs` read, not one per listed folder.
fn special_places() -> &'static HashMap<PathBuf, &'static str> {
    static PLACES: std::sync::OnceLock<HashMap<PathBuf, &'static str>> = std::sync::OnceLock::new();
    PLACES.get_or_init(|| {
        let mut places = HashMap::new();
        places.insert(glib::home_dir(), "user-home");
        for (directory, name) in [
            (glib::UserDirectory::Desktop, "user-desktop"),
            (glib::UserDirectory::Documents, "folder-documents"),
            (glib::UserDirectory::Downloads, "folder-download"),
            (glib::UserDirectory::Music, "folder-music"),
            (glib::UserDirectory::Pictures, "folder-pictures"),
            (glib::UserDirectory::PublicShare, "folder-publicshare"),
            (glib::UserDirectory::Templates, "folder-templates"),
            (glib::UserDirectory::Videos, "folder-videos"),
        ] {
            if let Some(path) = glib::user_special_dir(directory) {
                places.insert(path, name);
            }
        }
        places
    })
}
