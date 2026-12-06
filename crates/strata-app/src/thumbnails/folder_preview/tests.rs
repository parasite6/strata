// SPDX-License-Identifier: MIT

use std::path::{Path, PathBuf};

use strata_core::model::{EntryKind, FileEntry, Location, MetadataValue};

use super::{overlay, preview_children, tile_rects};
use crate::test_support::in_own_process;

fn write(folder: &Path, name: &str, bytes: &[u8]) {
    std::fs::write(folder.join(name), bytes).expect("test fixture");
}

fn names(paths: &[PathBuf]) -> Vec<String> {
    paths
        .iter()
        .map(|path| {
            path.file_name()
                .expect("test fixture")
                .to_string_lossy()
                .into_owned()
        })
        .collect()
}

#[test]
fn chooses_pictures_and_videos_by_name() {
    let folder = tempfile::tempdir().expect("test fixture");
    for name in ["c.png", "a.jpg", "b.mp4", "d.webp", "e.png"] {
        write(folder.path(), name, b"x");
    }
    assert_eq!(
        names(&preview_children(folder.path(), false)),
        ["a.jpg", "b.mp4", "c.png", "d.webp"]
    );
}

#[test]
fn audio_and_other_files_are_not_chosen() {
    let folder = tempfile::tempdir().expect("test fixture");
    for name in [
        "song.mp3",
        "track.flac",
        "notes.txt",
        "doc.pdf",
        "model.stl",
        "x.png",
    ] {
        write(folder.path(), name, b"x");
    }
    assert_eq!(names(&preview_children(folder.path(), false)), ["x.png"]);
}

#[test]
fn skips_symlinks_empty_files_and_folders() {
    let folder = tempfile::tempdir().expect("test fixture");
    write(folder.path(), "real.png", b"x");
    write(folder.path(), "empty.png", b"");
    std::os::unix::fs::symlink(
        folder.path().join("real.png"),
        folder.path().join("link.png"),
    )
    .expect("test fixture");
    std::fs::create_dir(folder.path().join("sub.png")).expect("test fixture");
    assert_eq!(names(&preview_children(folder.path(), false)), ["real.png"]);
}

#[test]
fn hidden_pictures_follow_show_hidden() {
    let folder = tempfile::tempdir().expect("test fixture");
    write(folder.path(), ".secret.png", b"x");
    write(folder.path(), "shown.png", b"x");
    assert_eq!(
        names(&preview_children(folder.path(), false)),
        ["shown.png"]
    );
    assert_eq!(
        names(&preview_children(folder.path(), true)),
        [".secret.png", "shown.png"]
    );
}

#[test]
fn unreadable_folder_yields_nothing() {
    let folder = tempfile::tempdir().expect("test fixture");
    assert!(preview_children(&folder.path().join("missing"), false).is_empty());
}

#[test]
fn bilinear_sampling_smooths_a_rotated_tiles_edge() {
    let mut tile = image::RgbaImage::from_pixel(4, 4, image::Rgba([0, 0, 0, 0]));
    for y in 0..4 {
        for x in 0..2 {
            tile.put_pixel(x, y, image::Rgba([200, 20, 20, 255]));
        }
    }
    let inside = super::sample_bilinear(&tile, 0.5, 1.5).expect("an opaque sample");
    assert_eq!(inside, image::Rgba([200, 20, 20, 255]));
    let edge = super::sample_bilinear(&tile, 1.5, 1.5).expect("a half-covered sample");
    assert!(
        edge[3] > 0 && edge[3] < 255,
        "half a tile pixel is covered, so the edge is partly transparent: {edge:?}"
    );
    assert!(super::sample_bilinear(&tile, 9.0, 9.0).is_none());
}

fn picture(color: [u8; 4]) -> image::RgbaImage {
    image::RgbaImage::from_pixel(40, 30, image::Rgba(color))
}

fn pixel_at(rgba: &[u8], edge: u32, x: u32, y: u32) -> [u8; 4] {
    let at = ((y * edge + x) * 4) as usize;
    [rgba[at], rgba[at + 1], rgba[at + 2], rgba[at + 3]]
}

#[test]
fn one_picture_fills_the_folder_body_leaving_the_background_transparent() {
    let (width, height, rgba) = overlay(96, &[("a.png".into(), picture([200, 20, 20, 255]))]);
    assert_eq!((width, height), (96, 96));
    assert_eq!(pixel_at(&rgba, 96, 4, 4), [0, 0, 0, 0]);
    assert_eq!(pixel_at(&rgba, 96, 48, 55), [200, 20, 20, 255]);
}

#[test]
fn four_pictures_take_the_four_quadrants() {
    let children: Vec<(PathBuf, image::RgbaImage)> = [
        ("a.png", [200, 0, 0, 255]),
        ("b.png", [0, 130, 0, 255]),
        ("c.png", [0, 0, 200, 255]),
        ("d.png", [220, 180, 0, 255]),
    ]
    .into_iter()
    .map(|(name, color)| (PathBuf::from(name), picture(color)))
    .collect();
    let (_, _, rgba) = overlay(128, &children);
    let rects = tile_rects(128, children.len());
    for ((_, image), rect) in children.iter().zip(&rects) {
        let x = (rect.x + rect.w / 2.0) as u32;
        let y = (rect.y + rect.h / 2.0) as u32;
        let expected = *image.get_pixel(0, 0);
        assert_eq!(pixel_at(&rgba, 128, x, y), expected.0);
    }
}

fn folder_entry(path: &Path) -> FileEntry {
    FileEntry {
        location: Location::local(path),
        native_name: path.file_name().unwrap_or_default().to_owned(),
        thumbnail_path: None,
        display_name: path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        kind: if path.is_dir() {
            EntryKind::Directory
        } else {
            EntryKind::File
        },
        recent_unix_seconds: MetadataValue::Unknown,
        is_hidden: false,
        mode: MetadataValue::Unknown,
        size: MetadataValue::Unknown,
        modified_unix_seconds: MetadataValue::Unknown,
        created_unix_seconds: MetadataValue::Unknown,
        image_dimensions: MetadataValue::Unknown,
        child_count: MetadataValue::Unknown,
        duration_seconds: MetadataValue::Unknown,
        listable: MetadataValue::Unknown,
        recent_uri: None,
    }
}

#[test]
fn folders_get_a_preview_key_for_each_hidden_setting_and_files_do_not() {
    let root = tempfile::tempdir().expect("test fixture");
    let folder = root.path().join("pictures");
    std::fs::create_dir(&folder).expect("test fixture");
    let (shown, hidden) = crate::thumbnails::folder_preview_keys(&folder_entry(&folder))
        .expect("a folder preview key");
    assert_ne!(shown, hidden);
    assert!(
        crate::thumbnails::folder_preview_keys(&folder_entry(&root.path().join("x.png"))).is_none()
    );
}

#[test]
fn a_folder_on_a_network_share_gets_no_preview() {
    in_own_process(
        "thumbnails::folder_preview::tests::a_folder_on_a_network_share_gets_no_preview",
        &[],
        || {
            let root = tempfile::tempdir().expect("test fixture");
            let folder = root.path().join("pictures");
            std::fs::create_dir(&folder).expect("test fixture");
            strata_fs::adapters::mount_watch::publish_for_isolated_test(Some(
                strata_fs::adapters::MountTable::parse(
                    format!(
                        "1 0 8:1 / / rw - ext4 /dev/root rw\n\
                     2 1 0:2 / {} rw - nfs4 server:/share rw\n",
                        root.path().display()
                    )
                    .as_bytes(),
                ),
            ));
            assert!(crate::thumbnails::folder_preview_keys(&folder_entry(&folder)).is_none());
            strata_fs::adapters::mount_watch::publish_for_isolated_test(None);
        },
    );
}
