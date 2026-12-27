//! Finds and reads addons: .cdp files, open addon folders, and archives that
//! hold either of them.

pub mod archive;
pub mod cdp;
pub mod seven_zip;

mod config_text;
pub mod folder;
mod tags;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::addon::Addon;
use crate::error::{Error, Result};
use seven_zip::Entry;

/// 7-Zip opens more types than these. Each one added here needs a test,
/// because some do not store the size of the files in them.
const ARCHIVE_TYPES: [&str; 3] = ["7z", "rar", "zip"];

/// One file or folder that holds addons.
pub struct Source {
    pub path: PathBuf,
    pub kind: SourceKind,
    /// Size and date tell whether it changed since the last time.
    pub size: u64,
    pub modified: i64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SourceKind {
    Cdp,
    Folder,
    Archive,
}

/// Where in a source an addon was found.
pub struct Place<'a> {
    /// Path inside the archive. Empty if the source is not an archive.
    pub in_archive: &'a str,
    /// The files in the archive that make up the addon.
    pub entries: &'a [Entry],
    /// How much of the source has been read, from 0 to 1.
    pub done: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Next {
    Continue,
    Stop,
}

/// Called once for every addon found, and once for every one that could not
/// be read. Addons are handed over one at a time, because a whole collection
/// does not fit in memory.
pub type Visit<'v> = dyn FnMut(&Place, Result<Addon>) -> Next + 'v;

/// Called every now and then while 7-Zip opens an archive, with how far it is
/// in percent.
pub type Opening<'o> = dyn Fn(u32) -> Next + 'o;

/// Everything below a folder that can hold addons, sorted by path.
#[derive(Default)]
pub struct Sources {
    pub found: Vec<Source>,
    /// Folders that could not be opened.
    pub problems: Vec<(PathBuf, Error)>,
}

/// `skip` is for the folder with the app's own data.
pub fn find_sources(path: &Path, skip: &str) -> Sources {
    let mut sources = Sources::default();
    if let Err(error) = look_into(path, skip, &mut sources) {
        sources.problems.push((path.to_path_buf(), error));
    }
    sources
}

fn look_into(path: &Path, skip: &str, sources: &mut Sources) -> Result<()> {
    let info = fs::metadata(path)?;
    if info.is_dir() {
        let entries = folder::entries(path)?;
        if folder::find_config(&entries).is_some() {
            sources.found.push(folder::as_source(path)?);
            return Ok(());
        }
        for entry in entries {
            if entry.file_name().is_some_and(|name| name == skip) {
                continue;
            }
            if let Err(error) = look_into(&entry, skip, sources) {
                sources.problems.push((entry, error));
            }
        }
    } else if let Some(kind) = kind_of_file(path) {
        sources.found.push(Source {
            path: path.to_path_buf(),
            kind,
            size: info.len(),
            modified: seconds(&info),
        });
    }
    Ok(())
}

impl Source {
    pub fn read(&self, opening: &Opening, visit: &mut Visit) {
        let result = match self.kind {
            SourceKind::Cdp => fs::read(&self.path).map_err(Error::Io).map(|bytes| {
                cdp::visit_addons(&bytes, &Place::outside_archive(), visit);
            }),
            SourceKind::Folder => folder::read(&self.path).map(|addon| {
                visit(&Place::outside_archive(), Ok(addon));
            }),
            SourceKind::Archive => archive::read(&self.path, opening, visit),
        };
        if let Err(error) = result {
            visit(&Place::outside_archive(), Err(error));
        }
    }
}

impl Place<'_> {
    pub fn outside_archive() -> Place<'static> {
        Place {
            in_archive: "",
            entries: &[],
            done: 1.0,
        }
    }
}

/// Seconds since 1970, or 0 if the disk does not keep dates.
pub fn seconds(info: &fs::Metadata) -> i64 {
    let modified = info.modified().ok();
    modified
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |time| time.as_secs() as i64)
}

fn kind_of_file(path: &Path) -> Option<SourceKind> {
    if is_cdp(path) {
        Some(SourceKind::Cdp)
    } else if is_archive(path) {
        Some(SourceKind::Archive)
    } else {
        None
    }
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
