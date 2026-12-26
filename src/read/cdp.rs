//! Reads .cdp files. One file can hold several addons.
//!
//! The file starts with "ACS$", two numbers we do not need, and the size of
//! the rest. After that comes a tree of tags; the addons are in "assets".

use std::collections::HashSet;

use super::Visit;
use super::config_text;
use super::tags::{Tag, Value, read_tags};
use crate::addon::{Addon, AddonFile, Contents};
use crate::error::{Error, Result};
use crate::text;

const HEADER_SIZE: usize = 16;

pub(super) fn visit_addons(bytes: &[u8], place: &str, visit: &mut Visit) {
    match read(bytes) {
        Ok(addons) => {
            for addon in addons {
                visit(place, Ok(addon));
            }
        }
        Err(error) => visit(place, Err(error)),
    }
}

pub fn read(bytes: &[u8]) -> Result<Vec<Addon<'_>>> {
    if bytes.len() < HEADER_SIZE || !bytes.starts_with(b"ACS$") {
        return Err(Error::NotACdp);
    }
    let body_size = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]) as usize;
    let Some(body) = bytes[HEADER_SIZE..].get(..body_size) else {
        return Err(Error::CutOff {
            expected: HEADER_SIZE + body_size,
            found: bytes.len(),
        });
    };

    // Some packs repeat the same addons. The first copy is enough.
    let mut seen = HashSet::new();
    let mut addons = Vec::new();
    for tag in read_tags(body)? {
        if let (b"assets", Value::Group(assets)) = (tag.name, tag.value) {
            for asset in assets {
                if seen.insert(asset.name) {
                    addons.push(read_asset(asset)?);
                }
            }
        }
    }
    if addons.is_empty() {
        return Err(Error::Damaged("there is no addon inside"));
    }
    Ok(addons)
}

fn read_asset(asset: Tag) -> Result<Addon> {
    let Value::Group(tags) = asset.value else {
        return Err(Error::Damaged("an addon inside it is empty"));
    };
    let config_text = config_text::write(&tags);
    let mut files = Vec::new();
    for tag in tags {
        if let (b"files", Value::Group(entries)) = (tag.name, tag.value) {
            collect_files(entries, "", &mut files)?;
        }
    }
    Addon::new(folder_name(asset.name), config_text, files)
}

/// The game names its folders "kuid 1234 5" for "<kuid:1234:5>".
fn folder_name(id: &[u8]) -> String {
    text::from_windows(id)
        .trim_matches(['<', '>'])
        .replace(':', " ")
}

fn collect_files<'a>(
    tags: Vec<Tag<'a>>,
    folder: &str,
    files: &mut Vec<AddonFile<'a>>,
) -> Result<()> {
    for tag in tags {
        let path = format!("{folder}{}", text::from_windows(tag.name));
        match tag.value {
            Value::Group(entries) => collect_files(entries, &format!("{path}/"), files)?,
            Value::Binary(data) => files.push(AddonFile {
                path,
                contents: Contents::Compressed(data),
            }),
            _ => return Err(Error::Damaged("a file inside it has no contents")),
        }
    }
    Ok(())
}
