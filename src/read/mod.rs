//! Finds and reads addons: .cdp files and open addon folders.

pub mod cdp;

mod config_text;
mod folder;
mod seven_zip;
mod tags;

use std::fs;
use std::path::Path;

use crate::addon::Addon;
use crate::error::Result;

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
    }
    Ok(())
}

fn is_cdp(path: &Path) -> bool {
    has_extension(path, "cdp")
}

fn has_extension(path: &Path, extension: &str) -> bool {
    path.extension()
        .is_some_and(|found| found.eq_ignore_ascii_case(extension))
}
