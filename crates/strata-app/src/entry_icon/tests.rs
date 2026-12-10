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
            .chain(picture.iter())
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
        super::themed_names(&entry("elsewhere", EntryKind::Directory, MV::Known(true))).as_slice(),
        ["folder"]
    );
}

#[test]
#[expect(
    unsafe_code,
    reason = "the freedesktop lookup reads XDG_DATA_HOME from the environment at call time"
)]
fn sidebar_pictures_come_from_the_chosen_theme() {
    crate::test_support::in_own_process(
        "entry_icon::tests::sidebar_pictures_come_from_the_chosen_theme",
        &[],
        || {
            let data = tempfile::tempdir().expect("data dir");
            let theme = data.path().join("icons/TestTheme");
            std::fs::create_dir_all(theme.join("scalable/places")).expect("theme dirs");
            std::fs::write(
                theme.join("index.theme"),
                "[Icon Theme]\nName=TestTheme\nDirectories=scalable/places\n\n\
                 [scalable/places]\nSize=64\nType=Scalable\nMinSize=8\nMaxSize=512\n",
            )
            .expect("index.theme");
            for name in ["folder.svg", "user-trash.svg"] {
                std::fs::write(
                    theme.join("scalable/places").join(name),
                    r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="16" height="16" fill="#ff0000"/></svg>"##,
                )
                .expect("theme icon");
            }
            // SAFETY: this test process owns its environment, and the lookup reads it at call time.
            unsafe {
                std::env::set_var("XDG_DATA_HOME", data.path());
            }
            // SAFETY: as above, for the system data directories this process searches.
            unsafe {
                std::env::set_var("XDG_DATA_DIRS", "/nonexistent");
            }
            assert!(super::set_themed_icons("TestTheme", true));

            let red = |pixels: Option<rune::Pixels>, what: &str| {
                let (width, height, rgba) = pixels
                    .unwrap_or_else(|| panic!("{what} picture"))
                    .to_rgba()
                    .expect("rgba");
                assert_eq!((width, height), (64, 64));
                let middle = ((height / 2 * width + width / 2) * 4) as usize;
                assert!(
                    rgba[middle] > 200 && rgba[middle + 1] < 60 && rgba[middle + 2] < 60,
                    "{what} is the theme's red icon: {:?}",
                    &rgba[middle..middle + 4]
                );
            };
            red(super::sidebar_folder_picture(None), "folder");
            red(super::sidebar_trash_picture(), "trash");
            super::set_themed_icons("", true);
        },
    );
}

#[test]
#[expect(
    unsafe_code,
    reason = "the freedesktop lookup reads XDG_DATA_HOME from the environment at call time"
)]
fn sidebar_pictures_take_the_closest_theme_size() {
    crate::test_support::in_own_process(
        "entry_icon::tests::sidebar_pictures_take_the_closest_theme_size",
        &[],
        || {
            let data = tempfile::tempdir().expect("data dir");
            let theme = data.path().join("icons/SizeTheme");
            for (directory, edge, color) in [
                ("16x16/places", 16, [255, 0, 0, 255]),
                ("64x64/places", 64, [0, 160, 0, 255]),
            ] {
                let folder = theme.join(directory);
                std::fs::create_dir_all(&folder).expect("theme dirs");
                let mut png = Vec::new();
                image::RgbaImage::from_pixel(edge, edge, image::Rgba(color))
                    .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
                    .expect("png");
                std::fs::write(folder.join("folder.png"), png).expect("theme icon");
            }
            std::fs::write(
                theme.join("index.theme"),
                "[Icon Theme]\nName=SizeTheme\nDirectories=16x16/places,64x64/places\n\n\
                 [16x16/places]\nSize=16\nType=Fixed\n\n\
                 [64x64/places]\nSize=64\nType=Fixed\n",
            )
            .expect("index.theme");
            // SAFETY: this test process owns its environment, and the lookup reads it at call time.
            unsafe {
                std::env::set_var("XDG_DATA_HOME", data.path());
            }
            // SAFETY: as above, for the system data directories this process searches.
            unsafe {
                std::env::set_var("XDG_DATA_DIRS", "/nonexistent");
            }
            assert!(super::set_themed_icons("SizeTheme", true));
            let (width, height, rgba) = super::sidebar_folder_picture(None)
                .expect("picture")
                .to_rgba()
                .expect("rgba");
            assert_eq!(
                (width, height),
                (64, 64),
                "a 64 px theme icon is closer to the sidebar's request than 16 px"
            );
            let middle = ((height / 2 * width + width / 2) * 4) as usize;
            assert!(
                rgba[middle + 1] > 120 && rgba[middle] < 60,
                "the 64 px green icon was picked: {:?}",
                &rgba[middle..middle + 4]
            );
            super::set_themed_icons("", true);
        },
    );
}

#[test]
#[expect(
    unsafe_code,
    reason = "the freedesktop lookup reads XDG_DATA_HOME from the environment at call time"
)]
fn listing_pictures_are_built_with_the_row_at_the_largest_step() {
    crate::test_support::in_own_process(
        "entry_icon::tests::listing_pictures_are_built_with_the_row_at_the_largest_step",
        &[],
        || {
            let data = tempfile::tempdir().expect("data dir");
            let theme = data.path().join("icons/ListingTheme");
            let icons = theme.join("scalable/mimetypes");
            std::fs::create_dir_all(&icons).expect("theme dirs");
            std::fs::write(
                theme.join("index.theme"),
                "[Icon Theme]\nName=ListingTheme\nDirectories=scalable/mimetypes\n\n\
                 [scalable/mimetypes]\nSize=64\nType=Scalable\nMinSize=8\nMaxSize=512\n",
            )
            .expect("index.theme");
            std::fs::write(
                icons.join("application-pdf.svg"),
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="16" height="16" fill="#ff0000"/></svg>"##,
            )
            .expect("theme icon");
            // SAFETY: this test process owns its environment, and the lookup reads it at call time.
            unsafe {
                std::env::set_var("XDG_DATA_HOME", data.path());
            }
            // SAFETY: as above, for the system data directories this process searches.
            unsafe {
                std::env::set_var("XDG_DATA_DIRS", "/usr/share");
            }
            assert!(super::set_themed_icons("ListingTheme", true));

            let report = entry("report.pdf", EntryKind::File, MV::Known(true));
            let names = super::themed_names(&report);
            let picture = super::themed_picture_names(&names).expect("picture");
            let (width, height, rgba) = picture.to_rgba().expect("rgba");
            assert_eq!((width, height), (256, 256), "the largest tile step");
            let middle = ((height / 2 * width + width / 2) * 4) as usize;
            assert!(
                rgba[middle] > 200 && rgba[middle + 1] < 60 && rgba[middle + 2] < 60,
                "the theme's red icon: {:?}",
                &rgba[middle..middle + 4]
            );
            let again = super::themed_picture_names(&names).expect("picture");
            assert!(
                std::rc::Rc::ptr_eq(&picture, &again),
                "the raster is cached"
            );

            super::set_themed_icons("", true);
            assert!(super::themed_names_if_enabled(&report).is_none());
        },
    );
}

#[test]
fn custom_pictures_load_png_and_svg_and_reject_other_files() {
    let folder = tempfile::tempdir().expect("folder");
    let png = folder.path().join("mark.png");
    let mut bytes = Vec::new();
    image::RgbaImage::from_pixel(32, 32, image::Rgba([255, 0, 0, 255]))
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .expect("png");
    std::fs::write(&png, bytes).expect("png file");
    let svg = folder.path().join("mark.svg");
    std::fs::write(
        &svg,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="16" height="16" fill="#ff0000"/></svg>"##,
    )
    .expect("svg file");
    let text = folder.path().join("notes.txt");
    std::fs::write(&text, "notes").expect("text file");

    assert!(super::is_custom_image(&png) && super::is_custom_image(&svg));
    assert!(!super::is_custom_image(&text));
    assert!(!super::is_custom_image(std::path::Path::new(
        "relative.png"
    )));

    for (path, what) in [(&png, "png"), (&svg, "svg")] {
        let (width, height, rgba) = super::custom_picture(path)
            .unwrap_or_else(|| panic!("{what} picture"))
            .to_rgba()
            .expect("rgba");
        assert!(width > 0 && height > 0);
        let middle = ((height / 2 * width + width / 2) * 4) as usize;
        assert!(
            rgba[middle] > 200 && rgba[middle + 1] < 60 && rgba[middle + 2] < 60,
            "{what} is red: {:?}",
            &rgba[middle..middle + 4]
        );
    }
    assert!(super::custom_picture(&text).is_none());
}

#[test]
fn follow_system_icon_theme_ignores_non_gnome_desktops() {
    crate::test_support::in_own_process(
        "entry_icon::tests::follow_system_icon_theme_ignores_non_gnome_desktops",
        &[("XDG_CURRENT_DESKTOP", std::ffi::OsStr::new("KDE"))],
        || {
            assert_eq!(
                super::system_icon_theme(),
                None,
                "KDE's theme comes from kdeglobals, not the GNOME GSettings key"
            );
        },
    );
}

#[test]
#[expect(
    unsafe_code,
    reason = "the freedesktop lookup reads XDG_DATA_HOME from the environment at call time"
)]
fn the_chosen_themes_own_name_beats_a_parent_themes_icon() {
    crate::test_support::in_own_process(
        "entry_icon::tests::the_chosen_themes_own_name_beats_a_parent_themes_icon",
        &[],
        || {
            let data = tempfile::tempdir().expect("data dir");
            let system = tempfile::tempdir().expect("system dir");
            let icons = data.path().join("icons");
            let child = icons.join("ChildTheme/mimetypes/scalable");
            let parent = icons.join("ParentTheme/mimetypes/scalable");
            std::fs::create_dir_all(&child).expect("child dirs");
            std::fs::create_dir_all(&parent).expect("parent dirs");
            let index = "Directories=mimetypes/scalable\n\n\
                         [mimetypes/scalable]\nSize=64\nType=Scalable\nMinSize=8\nMaxSize=512\n";
            std::fs::write(
                icons.join("ChildTheme/index.theme"),
                format!("[Icon Theme]\nName=ChildTheme\nInherits=ParentTheme\n{index}"),
            )
            .expect("child index");
            std::fs::write(
                icons.join("ParentTheme/index.theme"),
                format!("[Icon Theme]\nName=ParentTheme\n{index}"),
            )
            .expect("parent index");
            let square = |fill: &str| {
                format!(
                    r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="16" height="16" fill="{fill}"/></svg>"##
                )
            };
            std::fs::write(child.join("text-x-script.svg"), square("#00ff00")).expect("child icon");
            std::fs::write(parent.join("text-x-shellscript.svg"), square("#0000ff"))
                .expect("parent icon");
            // SAFETY: this test process owns its environment, and the lookup reads it at call time.
            unsafe {
                std::env::set_var("XDG_DATA_HOME", data.path());
            }
            // SAFETY: as above, for the system data directories this process searches.
            unsafe {
                std::env::set_var("XDG_DATA_DIRS", system.path());
            }
            assert!(super::set_themed_icons("ChildTheme", true));

            // GIO asks for a shell's two names in this order; only the second is the child's.
            let names = std::rc::Rc::new(vec![
                "text-x-shellscript".to_owned(),
                "text-x-script".to_owned(),
            ]);
            let names = super::themed::own_first(names);
            assert_eq!(
                names.as_slice(),
                ["text-x-script", "text-x-shellscript"],
                "the chosen theme's own name comes first"
            );
            let picture = super::themed_picture_names(&names).expect("picture");
            let (width, height, rgba) = picture.to_rgba().expect("rgba");
            let middle = ((height / 2 * width + width / 2) * 4) as usize;
            assert!(
                rgba[middle + 1] > 200 && rgba[middle] < 60 && rgba[middle + 2] < 60,
                "the child theme's green icon, not the parent's: {:?}",
                &rgba[middle..middle + 4]
            );

            super::set_themed_icons("", true);
        },
    );
}
