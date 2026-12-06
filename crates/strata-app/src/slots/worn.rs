// SPDX-License-Identifier: MIT

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
};

use rune::Color;
use strata_components::{
    contract::{EntryGlyph, EntryId, OwnedGlyph},
    controls::color_picker::Srgba,
    sidebar::RowIcon,
    tabs::TabIcon,
};
use strata_core::model::{FolderColorValue, Location};
use strata_desktop::settings::{Preferences, custom_emoji, is_icon_choice};

use super::Ids;

/// A colour of the Customize bar as `rune` draws it.
pub(crate) fn color_of(value: &FolderColorValue) -> Option<Color> {
    Srgba::parse_hex(value.hex()).map(Srgba::to_color)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SavedGlyph {
    Icon(Box<str>),
    Emoji(Box<str>),
    /// A chosen PNG or SVG image, saved as `image:/absolute/path`.
    Image(PathBuf),
}

impl SavedGlyph {
    /// Parses a saved `custom_icons` value when it names a bundled icon, emoji or image.
    pub(crate) fn parse(raw: &str) -> Option<Self> {
        if let Some(path) = raw.strip_prefix(strata_desktop::settings::IMAGE_PREFIX) {
            let path = Path::new(path);
            return crate::entry_icon::is_custom_image(path)
                .then(|| Self::Image(path.to_path_buf()));
        }
        if let Some(emoji) = custom_emoji(raw) {
            return Some(Self::Emoji(emoji.into()));
        }
        is_icon_choice(raw).then(|| Self::Icon(raw.into()))
    }

    pub(crate) fn as_entry(&self) -> Option<EntryGlyph<'_>> {
        match self {
            Self::Icon(name) => Some(EntryGlyph::Icon(name)),
            Self::Emoji(emoji) => Some(EntryGlyph::Emoji(emoji)),
            Self::Image(_) => None,
        }
    }

    pub(crate) fn into_owned_glyph(self) -> Option<OwnedGlyph> {
        match self {
            Self::Icon(name) => Some(OwnedGlyph::Icon(name.into_string())),
            Self::Emoji(emoji) => Some(OwnedGlyph::Emoji(emoji.into_string())),
            Self::Image(_) => None,
        }
    }

    pub(crate) fn to_row_icon(&self) -> Option<RowIcon> {
        match self {
            Self::Icon(name) => Some(RowIcon::Catalog(name.to_string())),
            Self::Emoji(emoji) => Some(RowIcon::Emoji(emoji.to_string())),
            Self::Image(path) => crate::entry_icon::custom_picture(path)
                .map(|pixels| RowIcon::Picture(pixels.as_ref().clone())),
        }
    }

    pub(crate) fn to_tab_icon(&self) -> Option<TabIcon> {
        match self {
            Self::Icon(name) => Some(TabIcon::Catalog(name.to_string())),
            Self::Emoji(emoji) => Some(TabIcon::Emoji(emoji.to_string())),
            Self::Image(path) => crate::entry_icon::custom_picture(path)
                .map(|pixels| TabIcon::Picture(pixels.as_ref().clone())),
        }
    }

    /// The prepared image for the Customize preview, if this is one.
    pub(crate) fn picture(&self) -> Option<Rc<rune::Pixels>> {
        match self {
            Self::Image(path) => crate::entry_icon::custom_picture(path),
            _ => None,
        }
    }
}

/// What `settings` saves for `path`: its colour and its icon or emoji, if any.
pub(crate) fn path_customization(
    settings: &Preferences,
    path: &Path,
) -> (Option<Color>, Option<SavedGlyph>) {
    let color = settings.item_color(path).as_ref().and_then(color_of);
    let glyph = settings.item_icon(path).and_then(SavedGlyph::parse);
    (color, glyph)
}

#[derive(Default)]
struct WornItem {
    color: Option<Color>,
    glyph: Option<SavedGlyph>,
    picture: Option<Rc<rune::Pixels>>,
}

#[derive(Default)]
pub(crate) struct Worn {
    version: u64,
    stl_thumbnails: bool,
    folder_previews: bool,
    by_id: HashMap<EntryId, WornItem>,
}

impl Worn {
    pub(crate) fn empty() -> Rc<Self> {
        Rc::new(Self::default())
    }

    pub(crate) fn from_preferences(settings: &Preferences, ids: &Ids, version: u64) -> Rc<Self> {
        let mut by_id: HashMap<EntryId, WornItem> = HashMap::new();
        for (path, raw) in &settings.folder_colors {
            let Some(color) = FolderColorValue::parse(raw).and_then(|value| color_of(&value))
            else {
                continue;
            };
            let id = ids.of(&Location::local(Path::new(path)));
            by_id.entry(id).or_default().color = Some(color);
        }
        for (path, raw) in &settings.custom_icons {
            let Some(glyph) = SavedGlyph::parse(raw) else {
                continue;
            };
            let id = ids.of(&Location::local(Path::new(path)));
            let item = by_id.entry(id).or_default();
            match glyph {
                SavedGlyph::Image(path) => {
                    item.picture = crate::entry_icon::custom_picture_large(&path);
                }
                glyph => item.glyph = Some(glyph),
            }
        }
        Rc::new(Self {
            version,
            stl_thumbnails: settings.stl_thumbnails,
            folder_previews: settings.show_thumbnails && settings.folder_previews,
            by_id,
        })
    }

    pub(crate) fn version(&self) -> u64 {
        self.version
    }

    pub(crate) fn stl_thumbnails(&self) -> bool {
        self.stl_thumbnails
    }

    /// Whether Icons view draws children on folder tiles.
    pub(crate) fn folder_previews(&self) -> bool {
        self.folder_previews
    }

    pub(crate) fn get(&self, id: EntryId) -> Option<(Option<Color>, Option<EntryGlyph<'_>>)> {
        let item = self.by_id.get(&id)?;
        Some((
            item.color,
            item.glyph.as_ref().and_then(SavedGlyph::as_entry),
        ))
    }

    /// The large picture a chosen image icon draws at in the browsing views.
    pub(crate) fn custom_picture(&self, id: EntryId) -> Option<&Rc<rune::Pixels>> {
        self.by_id.get(&id)?.picture.as_ref()
    }

    pub(crate) fn collect_ids(&self, out: &mut impl Extend<EntryId>) {
        out.extend(self.by_id.keys().copied());
    }
}
