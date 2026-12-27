//! Finds a picture for an item. The best one there is wins:
//! 1. a photo in `_tcm-data/pictures`, named after the id: `1234_5.webp`
//! 2. the picture a .cdp file carries
//! 3. a .jpg among the files of the addon

use std::collections::HashMap;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageReader, Limits};

use crate::addon::Addon;
use crate::error::Result;
use crate::id::ItemId;

/// Size of the small pictures in the database.
const SMALL_WIDTH: u32 = 300;
const SMALL_HEIGHT: u32 = 200;

/// Files that are larger than this are textures, not pictures of the item.
const LARGEST_PICTURE_FILE: u64 = 3_000_000;

const PHOTO_TYPES: [&str; 4] = ["webp", "jpg", "jpeg", "png"];

/// The small picture for an addon without a photo.
pub fn from_addon(addon: &Addon) -> Option<Vec<u8>> {
    if let Some(picture) = addon.thumbnail
        && picture.starts_with(&[0xFF, 0xD8])
    {
        return Some(shrink(picture));
    }
    let mut files: Vec<_> = addon
        .files
        .iter()
        .filter(|file| file.path.to_lowercase().ends_with(".jpg"))
        .filter(|file| file.size() < LARGEST_PICTURE_FILE)
        .collect();
    // Previews are usually called that, or are not in a subfolder.
    files.sort_by_key(|file| {
        let path = file.path.to_lowercase();
        let is_preview = ["preview", "thumb", "screenshot"]
            .iter()
            .any(|word| path.contains(word));
        (!is_preview, path.matches('/').count(), path)
    });
    let picture = decode(&files.first()?.read().ok()?)?;
    make_small(&picture)
}

/// The photos of a collection: file name without extension, and path.
pub struct Photos(HashMap<String, PathBuf>);

impl Photos {
    pub fn find(folder: &Path) -> Photos {
        let mut photos = HashMap::new();
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            let extension = path
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            if let Some(name) = path.file_stem()
                && PHOTO_TYPES.contains(&extension.as_str())
            {
                photos.insert(name.to_string_lossy().into_owned(), path);
            }
        }
        Photos(photos)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn of(&self, id: ItemId) -> Option<&Path> {
        let name = format!("{}_{}", id.user, id.number);
        self.0.get(&name).map(PathBuf::as_path)
    }

    /// Routes can have a picture of their map as well.
    pub fn map_of(&self, id: ItemId) -> Option<&Path> {
        let name = format!("{}_{}_map", id.user, id.number);
        self.0.get(&name).map(PathBuf::as_path)
    }
}

/// Date of a photo in seconds, at least 1, because 0 means "no photo".
pub fn photo_date(path: &Path) -> i64 {
    let modified = fs::metadata(path).and_then(|info| info.modified()).ok();
    let since_1970 = modified.and_then(|time| time.duration_since(UNIX_EPOCH).ok());
    since_1970.map_or(1, |time| time.as_secs().max(1) as i64)
}

pub fn load(path: &Path) -> Result<Option<DynamicImage>> {
    Ok(decode(&fs::read(path)?))
}

/// `None` if it is not a picture, or too large to be a sensible one.
pub fn decode(bytes: &[u8]) -> Option<DynamicImage> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(12_000);
    limits.max_image_height = Some(12_000);
    reader.limits(limits);
    reader.decode().ok()
}

/// The pictures in addons are small already, but saved at a needlessly high
/// quality. In a large collection that adds up to hundreds of megabytes.
fn shrink(jpeg: &[u8]) -> Vec<u8> {
    let Some(picture) = decode(jpeg) else {
        return jpeg.to_vec();
    };
    let smaller = write_jpeg(&picture.thumbnail(SMALL_WIDTH, SMALL_HEIGHT));
    smaller
        .filter(|new| new.len() < jpeg.len())
        .unwrap_or(jpeg.to_vec())
}

pub fn make_small(picture: &DynamicImage) -> Option<Vec<u8>> {
    let small = picture.resize_to_fill(SMALL_WIDTH, SMALL_HEIGHT, FilterType::Triangle);
    write_jpeg(&small)
}

fn write_jpeg(picture: &DynamicImage) -> Option<Vec<u8>> {
    let mut jpeg = Vec::new();
    let encoder = JpegEncoder::new_with_quality(&mut jpeg, 75);
    picture.to_rgb8().write_with_encoder(encoder).ok()?;
    Some(jpeg)
}
