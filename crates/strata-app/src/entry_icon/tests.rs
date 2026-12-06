// SPDX-License-Identifier: MIT

use std::path::PathBuf;

use strata_core::model::{EntryKind, FileEntry, Location, MetadataValue as MV};
use strata_kit::{
    icons::{catppuccin as ctp, lucide},
    look::Look,
};

use super::{
    BOX, COG, DISC, DOCUMENTS, EXTENSION_GROUPS, FILE_ARCHIVE, FILE_AUDIO, FILE_SPREADSHEET,
    FILE_TERMINAL, FILE_TYPE, FILENAME_AFFIX_PATTERNS, FILENAME_ICONS, FOLDER, FOLDER_LOCK,
    KEY_ROUND, PICTURES, VIDEOS, X, catppuccin, entry_icon, icon_for_name,
};

fn entry(name: &str, kind: EntryKind, listable: MV<bool>) -> FileEntry {
    FileEntry {
        location: Location::local(PathBuf::from("/tmp").join(name)),
        thumbnail_path: None,
        display_name: name.to_owned(),
        native_name: name.into(),
        kind,
        is_hidden: name.starts_with('.'),
        listable,
        modified_unix_seconds: MV::Unknown,
        created_unix_seconds: MV::Unknown,
        recent_unix_seconds: MV::Unknown,
        recent_uri: None,
        size: MV::Unknown,
        child_count: MV::Unknown,
        image_dimensions: MV::Unknown,
        duration_seconds: MV::Unknown,
        mode: MV::Unknown,
    }
}

#[test]
fn icon_resolution_catalog_completeness_and_coloring() {
    for (name, exp) in [
        ("AGENTS.md", catppuccin::MARKDOWN),
        ("flake.lock", catppuccin::NIX_LOCK),
        ("Cargo.toml", catppuccin::CARGO),
        ("lib.rs", catppuccin::RUST),
        ("types.d.ts", catppuccin::TYPESCRIPT_DEF),
        ("Dockerfile.dev", catppuccin::DOCKER),
        (".env.local", catppuccin::ENV),
        ("photo.png", PICTURES),
        ("layered.psd", PICTURES),
        ("archive.tar.gz", FILE_ARCHIVE),
        ("id_ed25519", KEY_ROUND),
        ("markdown", DOCUMENTS),
    ] {
        assert_eq!(icon_for_name(name), exp, "{name}");
    }
    assert_eq!(
        entry_icon(&entry("dir", EntryKind::Directory, MV::Known(true))),
        FOLDER
    );
    assert_eq!(
        entry_icon(&entry("root", EntryKind::Directory, MV::Known(false))),
        FOLDER_LOCK
    );
    assert_eq!(
        entry_icon(&entry("bad", EntryKind::SymbolicLink, MV::Unknown)),
        X
    );
    assert_eq!(
        entry_icon(&entry("AGENTS.md", EntryKind::File, MV::Unknown)),
        catppuccin::MARKDOWN
    );

    let mut keys = vec![
        BOX,
        COG,
        DISC,
        DOCUMENTS,
        FILE_ARCHIVE,
        FILE_AUDIO,
        FILE_SPREADSHEET,
        FILE_TERMINAL,
        FILE_TYPE,
        FOLDER,
        FOLDER_LOCK,
        KEY_ROUND,
        PICTURES,
        VIDEOS,
        X,
    ];
    keys.extend(FILENAME_ICONS.iter().map(|(_, i)| *i));
    keys.extend(FILENAME_AFFIX_PATTERNS.iter().map(|(_, _, i)| *i));
    keys.extend(EXTENSION_GROUPS.iter().map(|(_, i)| *i));

    let look_with = |dark, icons| {
        let mut l = Look::fallback(dark);
        l.icons = icons;
        l
    };
    let (dark, light, themed) = (
        look_with(true, ctp::for_background(true)),
        look_with(false, ctp::for_background(false)),
        look_with(true, lucide::SET),
    );
    for look in [&dark, &light, &themed] {
        assert!(keys.iter().all(|k| look.icon_named(k).is_some()));
        assert!(
            look.icon_named(FOLDER)
                .unwrap()
                .body
                .contains("currentColor")
        );
    }
    let md = icon_for_name("AGENTS.md");
    let (d, l, t) = (
        dark.icon_named(md).unwrap().body,
        light.icon_named(md).unwrap().body,
        themed.icon_named(md).unwrap().body,
    );
    assert!(
        !d.contains("currentColor")
            && !l.contains("currentColor")
            && d != l
            && t.contains("currentColor")
    );
}

#[test]
fn theme_names_follow_the_content_type_and_standard_places() {
    let text = super::themed_names(&entry("notes.txt", EntryKind::File, MV::Known(true)));
    assert!(
        text.iter().any(|name| name.starts_with("text-")),
        "{text:?}"
    );
    let picture = super::themed_names(&entry("photo.png", EntryKind::File, MV::Known(true)));
    assert!(
        picture.iter().any(|name| name.starts_with("image-")),
        "{picture:?}"
    );
    assert!(
        text.iter()
            .chain(&picture)
            .all(|name| !name.ends_with("-symbolic")),
        "{text:?} {picture:?}"
    );

    let mut home = entry("home", EntryKind::Directory, MV::Known(true));
    home.location = Location::local(glib::home_dir());
    assert!(
        super::themed_names(&home)
            .iter()
            .any(|name| name == "user-home"),
        "the home folder asks the theme for its place icon"
    );
    assert_eq!(
        super::themed_names(&entry("elsewhere", EntryKind::Directory, MV::Known(true))),
        ["folder"]
    );
}
