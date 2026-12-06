// SPDX-License-Identifier: MIT

//! Folder icons that show up to four of the pictures and videos inside them.
//!
//! Only the children are drawn, on a transparent canvas: the tile keeps its own folder icon
//! (bundled or from the chosen theme) underneath, so the preview matches every theme.

use std::{
    hash::{DefaultHasher, Hash, Hasher},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

use image::{Rgba, RgbaImage};
use strata_fs::adapters::thumbnail_cache;
use strata_preview::sandbox::Cancellation;

use super::{Made, Outcome, kind, persist};

/// The most pictures and videos a folder icon shows.
pub(super) const MAX_TILES: usize = 4;

/// Only the first entries are looked at, so a huge folder cannot stall a preview.
const MAX_SCANNED_ENTRIES: usize = 500;

/// The tilt stays small enough to read the pictures at tile sizes.
const MAX_TILT_DEGREES: i32 = 8;

/// The smallest canvas a collage is composed on before it is filtered down to the tile's step.
const DETAIL_PX: u32 = 256;

/// A photo's border, as folder previews draw it on light and dark themes alike.
const FRAME: [u8; 4] = [248, 248, 248, 225];

/// Renders the overlay for `folder`'s tile at `edge` pixels square.
pub(super) async fn render(
    folder: PathBuf,
    show_hidden: bool,
    edge: u32,
    cancellation: Cancellation,
) -> Made {
    if edge < 16 {
        return Outcome::Failed.into();
    }
    gio::spawn_blocking(move || compose(&folder, show_hidden, edge, &cancellation))
        .await
        .unwrap_or_else(|_| Outcome::Failed.into())
}

fn compose(folder: &Path, show_hidden: bool, edge: u32, cancellation: &Cancellation) -> Made {
    let mut shown: Vec<(PathBuf, RgbaImage)> = Vec::new();
    for path in preview_children(folder, show_hidden) {
        match child_image(&path, cancellation) {
            ChildImage::Image(image) => shown.push((path, image)),
            ChildImage::Missing => {}
            ChildImage::Stopped => return Outcome::Stopped.into(),
        }
    }
    if cancellation.is_cancelled() {
        return Outcome::Stopped.into();
    }
    if shown.is_empty() {
        return Outcome::Failed.into();
    }
    // The collage is drawn shrunk inside the folder icon, so compose it larger than the tile's
    // step and filter it down: each child picture then keeps smooth edges and legible detail
    // instead of the few pixels a small tile would leave it.
    let detail = edge.max(DETAIL_PX);
    let (width, height, rgba) = overlay(detail, &shown);
    if detail == edge {
        return Outcome::Overlay {
            width,
            height,
            rgba,
        }
        .into();
    }
    let Some(detail) = RgbaImage::from_raw(width, height, rgba) else {
        return Outcome::Failed.into();
    };
    let shaded =
        image::imageops::resize(&detail, edge, edge, image::imageops::FilterType::Lanczos3);
    Outcome::Overlay {
        width: edge,
        height: edge,
        rgba: shaded.into_raw(),
    }
    .into()
}

/// The folder's first top-level pictures and videos by name, skipping links and empty files.
pub(super) fn preview_children(folder: &Path, show_hidden: bool) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut chosen: Vec<PathBuf> = entries
        .take(MAX_SCANNED_ENTRIES)
        .filter_map(Result::ok)
        .filter(|entry| show_hidden || !entry.file_name().as_encoded_bytes().starts_with(b"."))
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|entry| entry.path())
        .filter(|path| kind::folder_previewable(path))
        .filter(|path| std::fs::symlink_metadata(path).is_ok_and(|metadata| metadata.len() > 0))
        .collect();
    chosen.sort_by(|left, right| left.file_name().cmp(&right.file_name()));
    chosen.truncate(MAX_TILES);
    chosen
}

/// What reading one child gave.
enum ChildImage {
    Image(RgbaImage),
    /// The child isn't previewable now; the rest of the folder still is.
    Missing,
    /// A file operation holds the child: the preview waits for the fence to lift.
    Stopped,
}

/// A child's picture, from the shared cache or rendered in the sandbox.
fn child_image(path: &Path, cancellation: &Cancellation) -> ChildImage {
    if cancellation.is_cancelled() {
        return ChildImage::Stopped;
    }
    let modified = std::fs::metadata(path).ok().map(|meta| meta.mtime());
    let cached = modified.and_then(|mtime| thumbnail_cache::lookup(path, mtime));
    let png = match cached {
        Some(png) => png,
        None => {
            let Some(kind) = kind::of(path) else {
                return ChildImage::Missing;
            };
            match kind::render(path, kind, cancellation) {
                Ok(rendered) => {
                    if let Some(mtime) = modified {
                        persist::enqueue(path.to_path_buf(), mtime, rendered.png.clone());
                    }
                    rendered.png
                }
                Err(error) if error == strata_core::file_activity::HELD_FOR_OPERATION => {
                    return ChildImage::Stopped;
                }
                Err(_) => return ChildImage::Missing,
            }
        }
    };
    if cancellation.is_cancelled() {
        return ChildImage::Stopped;
    }
    match image::load_from_memory_with_format(&png, image::ImageFormat::Png) {
        Ok(image) => ChildImage::Image(image.into_rgba8()),
        Err(_) => ChildImage::Missing,
    }
}

/// Draws `children` over a transparent `edge × edge` canvas.
fn overlay(edge: u32, children: &[(PathBuf, RgbaImage)]) -> (u32, u32, Vec<u8>) {
    let mut canvas = RgbaImage::new(edge, edge);
    let rects = tile_rects(edge, children.len());
    for ((path, image), rect) in children.iter().zip(rects) {
        draw_tile(&mut canvas, image, rect, tilt(path));
    }
    (edge, edge, canvas.into_raw())
}

/// The folder body's area, split into one tile or a 2×2 grid.
fn tile_rects(edge: u32, count: usize) -> Vec<Rect> {
    let side = edge as f32;
    let area = Rect {
        x: (side * 0.16).round(),
        y: (side * 0.39).round(),
        w: (side * 0.68).round(),
        h: (side * 0.38).round(),
    };
    if count == 1 {
        return vec![area];
    }
    let gap = (side * 0.012).round().max(1.0);
    let (tile_w, tile_h) = ((area.w - gap) / 2.0, (area.h - gap) / 2.0);
    (0..count.min(MAX_TILES))
        .map(|index| {
            let (column, row) = ((index % 2) as f32, (index / 2) as f32);
            Rect {
                x: area.x + column * (tile_w + gap),
                y: area.y + row * (tile_h + gap),
                w: tile_w,
                h: tile_h,
            }
        })
        .collect()
}

#[derive(Clone, Copy, Debug)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

/// Draws one tilted, framed picture centred in `rect`.
fn draw_tile(canvas: &mut RgbaImage, image: &RgbaImage, rect: Rect, tilt: f32) {
    let (w, h) = (rect.w.round() as u32, rect.h.round() as u32);
    if w < 4 || h < 4 {
        return;
    }
    let border = (rect.w / 24.0).round().clamp(1.0, 2.0) as u32;
    let (fit_w, fit_h) = fit(
        image.width(),
        image.height(),
        w.saturating_sub(2 * border),
        h.saturating_sub(2 * border),
    );
    if fit_w == 0 || fit_h == 0 {
        return;
    }
    let fitted =
        image::imageops::resize(image, fit_w, fit_h, image::imageops::FilterType::Lanczos3);
    let (outer_w, outer_h) = (fit_w + 2 * border, fit_h + 2 * border);
    let mut tile = RgbaImage::new(w, h);
    let left = ((w - outer_w) / 2) as i64;
    let top = ((h - outer_h) / 2) as i64;
    // A soft shadow under the picture, then its border.
    fill(
        &mut tile,
        left + 1,
        top + 2,
        outer_w,
        outer_h,
        Rgba([0, 0, 0, 48]),
    );
    fill(&mut tile, left, top, outer_w, outer_h, Rgba(FRAME));
    image::imageops::overlay(
        &mut tile,
        &fitted,
        left + border as i64,
        top + border as i64,
    );
    blit_rotated(canvas, &tile, rect, tilt);
}

fn fill(image: &mut RgbaImage, x: i64, y: i64, w: u32, h: u32, color: Rgba<u8>) {
    for row in y.max(0)..(y + i64::from(h)).min(i64::from(image.height())) {
        for column in x.max(0)..(x + i64::from(w)).min(i64::from(image.width())) {
            image.put_pixel(column as u32, row as u32, color);
        }
    }
}

/// Copies `tile` into `canvas` centred in `rect`, rotated by `tilt` degrees with bilinear
/// sampling, so a tilted miniature's edges stay smooth.
fn blit_rotated(canvas: &mut RgbaImage, tile: &RgbaImage, rect: Rect, tilt: f32) {
    let (center_x, center_y) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
    let (sin, cos) = tilt.to_radians().sin_cos();
    let (half_w, half_h) = (tile.width() as f32 / 2.0, tile.height() as f32 / 2.0);
    // Every destination the rotated tile can reach, sampled back into the tile: filling the
    // destination rather than splatting sources leaves no holes at fractional offsets.
    let span_x = (tile.width() as f32 * cos.abs() + tile.height() as f32 * sin.abs()).ceil();
    let span_y = (tile.width() as f32 * sin.abs() + tile.height() as f32 * cos.abs()).ceil();
    let left = (center_x - span_x / 2.0).floor() as i64;
    let top = (center_y - span_y / 2.0).floor() as i64;
    for dy in 0..span_y as i64 {
        for dx in 0..span_x as i64 {
            let (target_x, target_y) = (left + dx, top + dy);
            if target_x < 0
                || target_y < 0
                || target_x >= i64::from(canvas.width())
                || target_y >= i64::from(canvas.height())
            {
                continue;
            }
            let (x, y) = (
                target_x as f32 + 0.5 - center_x,
                target_y as f32 + 0.5 - center_y,
            );
            let source_x = x * cos + y * sin + half_w;
            let source_y = -x * sin + y * cos + half_h;
            let Some(pixel) = sample_bilinear(tile, source_x, source_y) else {
                continue;
            };
            if pixel[3] > 0 {
                canvas.put_pixel(target_x as u32, target_y as u32, pixel);
            }
        }
    }
}

/// The pixel at `(x, y)` in `tile`, interpolated bilinearly from premultiplied neighbours so
/// transparent corners do not darken the edges.
fn sample_bilinear(tile: &RgbaImage, x: f32, y: f32) -> Option<Rgba<u8>> {
    let (width, height) = (tile.width(), tile.height());
    let (floor_x, floor_y) = (x.floor(), y.floor());
    let (frac_x, frac_y) = (x - floor_x, y - floor_y);
    let (floor_x, floor_y) = (floor_x as i64, floor_y as i64);
    let mut rgb = [0.0_f32; 3];
    let mut alpha = 0.0_f32;
    for (dx, dy, weight) in [
        (0, 0, (1.0 - frac_x) * (1.0 - frac_y)),
        (1, 0, frac_x * (1.0 - frac_y)),
        (0, 1, (1.0 - frac_x) * frac_y),
        (1, 1, frac_x * frac_y),
    ] {
        let (source_x, source_y) = (floor_x + dx, floor_y + dy);
        if weight <= 0.0
            || source_x < 0
            || source_y < 0
            || source_x >= i64::from(width)
            || source_y >= i64::from(height)
        {
            continue;
        }
        let pixel = tile.get_pixel(source_x as u32, source_y as u32);
        let coverage = f32::from(pixel[3]) / 255.0;
        for (channel, value) in rgb.iter_mut().zip(&pixel.0[..3]) {
            *channel += f32::from(*value) * coverage * weight;
        }
        alpha += coverage * weight;
    }
    if alpha <= 0.0 {
        return None;
    }
    let channel = |value: f32| (value / alpha).round().clamp(0.0, 255.0) as u8;
    let alpha = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
    Some(Rgba([
        channel(rgb[0]),
        channel(rgb[1]),
        channel(rgb[2]),
        alpha,
    ]))
}

/// `width × height` scaled to fit `box_w × box_h`, keeping its aspect ratio.
fn fit(width: u32, height: u32, box_w: u32, box_h: u32) -> (u32, u32) {
    if width == 0 || height == 0 || box_w == 0 || box_h == 0 {
        return (0, 0);
    }
    let scale = (box_w as f32 / width as f32).min(box_h as f32 / height as f32);
    (
        ((width as f32 * scale).round() as u32).max(1),
        ((height as f32 * scale).round() as u32).max(1),
    )
}

/// A stable tilt of −8°…+8° per file, so a folder looks the same on every visit.
fn tilt(path: &Path) -> f32 {
    let mut hasher = DefaultHasher::new();
    path.hash(&mut hasher);
    (hasher.finish() % (2 * MAX_TILT_DEGREES as u64 + 1)) as f32 - MAX_TILT_DEGREES as f32
}

#[cfg(test)]
mod tests;
