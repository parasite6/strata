// SPDX-License-Identifier: MIT

//! The freedesktop icon names an entry asks an installed icon theme for.
//!
//! The names are the content type's own themed icon (`GThemedIcon`'s list), as GTK's
//! file chooser shows them, with the folder place names a desktop uses for Home and its
//! standard folders. Symbolic-only names are dropped so a monochrome theme icon never
//! replaces a recognisable bundled one.

use std::{
    cell::RefCell,
    collections::HashMap,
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
}

/// The theme icon names for `entry`, most specific first.
pub(crate) fn names(entry: &FileEntry) -> Rc<Vec<String>> {
    if entry.is_directory() {
        return folder_names(entry.location.native_path());
    }
    file_names(&entry.display_name)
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
