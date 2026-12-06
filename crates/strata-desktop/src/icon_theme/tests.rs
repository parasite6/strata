// SPDX-License-Identifier: MIT

use std::path::Path;

use super::{InstalledTheme, display_name, installed_in};

fn write(path: &Path, contents: &str) {
    std::fs::create_dir_all(path.parent().expect("parent")).expect("theme directory");
    std::fs::write(path, contents).expect("theme file");
}

fn theme(root: &Path, id: &str, index: &str) {
    write(&root.join(id).join("index.theme"), index);
}

#[test]
fn only_icon_themes_with_directories_are_listed() {
    let dir = tempfile::tempdir().expect("temp dir");
    let cases = [
        (
            "[Icon Theme]\nName=Kora\nDirectories=scalable/places\n",
            Some("Kora"),
        ),
        ("[Icon Theme]\nName=Cursors\nInherits=Adwaita\n", None),
        (
            "[Icon Theme]\nName=Hidden\nHidden=true\nDirectories=a\n",
            None,
        ),
        ("not a key file", None),
    ];
    for (contents, expected) in cases {
        let index = dir.path().join("index.theme");
        std::fs::write(&index, contents).expect("index");
        assert_eq!(
            display_name(&index).as_deref(),
            expected,
            "{contents}"
        );
    }
}

#[test]
fn installed_themes_skip_cursors_and_hicolor_and_sort_by_name() {
    let first = tempfile::tempdir().expect("first root");
    let second = tempfile::tempdir().expect("second root");
    theme(
        first.path(),
        "zzz",
        "[Icon Theme]\nName=Zeta\nDirectories=scalable\n",
    );
    theme(
        first.path(),
        "aaa",
        "[Icon Theme]\nName=alpha\nDirectories=scalable\n",
    );
    theme(
        first.path(),
        "pointers",
        "[Icon Theme]\nName=Cursors\nInherits=Adwaita\n",
    );
    theme(
        first.path(),
        "hicolor",
        "[Icon Theme]\nName=Hicolor\nDirectories=16x16\n",
    );
    theme(
        second.path(),
        "aaa",
        "[Icon Theme]\nName=Shadowed Copy\nDirectories=scalable\n",
    );
    theme(
        second.path(),
        "beta",
        "[Icon Theme]\nName=Beta\nDirectories=scalable\n",
    );
    let themes = installed_in(&[first.path().to_path_buf(), second.path().to_path_buf()]);
    assert_eq!(
        themes,
        [
            InstalledTheme {
                id: "aaa".into(),
                name: "alpha".into(),
            },
            InstalledTheme {
                id: "beta".into(),
                name: "Beta".into(),
            },
            InstalledTheme {
                id: "zzz".into(),
                name: "Zeta".into(),
            },
        ]
    );
    assert_eq!(InstalledTheme::label(&themes, "beta"), Some("Beta"));
    assert_eq!(InstalledTheme::label(&themes, "gone"), None);
}
