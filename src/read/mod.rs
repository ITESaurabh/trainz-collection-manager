//! Finds and reads addons: .cdp files, open addon folders, and archives that
//! hold either of them.

pub mod cdp;

mod archive;
mod config_text;
mod folder;
mod seven_zip;
mod tags;

use std::fs;
use std::path::Path;

use crate::addon::Addon;
use crate::error::Result;

/// 7-Zip opens more types than these. Each one added here needs a test,
/// because some do not store the size of the files in them.
const ARCHIVE_TYPES: [&str; 3] = ["7z", "rar", "zip"];

/// Called once for every addon found, and once for every file that could not
/// be read. The text says where it is.
pub type Visit<'v> = dyn FnMut(&str, Result<Addon>) + 'v;

/// Reads everything below `path`. Addons are handed over one at a time,
/// because a whole collection does not fit in memory.
pub fn for_each_addon(path: &Path, visit: &mut Visit) {
    if let Err(error) = look_into(path, visit) {
        visit(&path.display().to_string(), Err(error));
    }
}

fn look_into(path: &Path, visit: &mut Visit) -> Result<()> {
    let place = path.display().to_string();
    if fs::metadata(path)?.is_dir() {
        let entries = folder::entries(path)?;
        if let Some(config) = folder::find_config(&entries) {
            visit(&place, folder::read(path, config));
        } else {
            for entry in entries {
                for_each_addon(&entry, visit);
            }
        }
    } else if is_cdp(path) {
        cdp::visit_addons(&fs::read(path)?, &place, visit);
    } else if is_archive(path) {
        archive::read(path, visit)?;
    }
    Ok(())
}

fn is_cdp(path: &Path) -> bool {
    has_extension(path, "cdp")
}

fn is_archive(path: &Path) -> bool {
    ARCHIVE_TYPES.iter().any(|kind| has_extension(path, kind)) && !is_later_part(path)
}

/// Of "x.part1.rar", "x.part2.rar" and so on, only the first gets opened.
/// 7-Zip finds the others by itself.
fn is_later_part(path: &Path) -> bool {
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    name.to_lowercase()
        .rsplit_once(".part")
        .and_then(|(_, number)| number.parse::<u32>().ok())
        .is_some_and(|number| number != 1)
}

fn has_extension(path: &Path, extension: &str) -> bool {
    path.extension()
        .is_some_and(|found| found.eq_ignore_ascii_case(extension))
}
