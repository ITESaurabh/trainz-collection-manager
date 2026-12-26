//! Reads addons that are already open folders with a config.txt.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::{Source, SourceKind, seconds};
use crate::addon::{Addon, AddonFile, Contents};
use crate::error::{Error, Result};

pub fn is_config(file_name: &str) -> bool {
    file_name.eq_ignore_ascii_case("config.txt")
}

/// What is directly inside a folder, sorted by name so that every run gives
/// the same order.
pub fn entries(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut paths = fs::read_dir(folder)?
        .map(|entry| Ok(entry?.path()))
        .collect::<io::Result<Vec<_>>>()?;
    paths.sort();
    Ok(paths)
}

pub fn find_config(entries: &[PathBuf]) -> Option<&PathBuf> {
    entries.iter().find(|path| is_config(&name_of(path)))
}

/// Its size is that of all files together, and its date that of the newest.
pub fn as_source(folder: &Path) -> Result<Source> {
    let mut files = Vec::new();
    collect_files(folder, "", &mut files)?;
    let mut source = Source {
        path: folder.to_path_buf(),
        kind: SourceKind::Folder,
        size: 0,
        modified: 0,
    };
    for file in files {
        if let Contents::OnDisk(path) = &file.contents {
            let info = fs::metadata(path)?;
            source.size += info.len();
            source.modified = source.modified.max(seconds(&info));
        }
    }
    Ok(source)
}

pub fn read(folder: &Path) -> Result<Addon<'static>> {
    let entries = entries(folder)?;
    let config = find_config(&entries).ok_or(Error::NotACdp)?;
    let config_text = fs::read(config)?;
    let mut files = Vec::new();
    collect_files(folder, "", &mut files)?;
    files.retain(|file| !is_config(&file.path));
    Addon::new(name_of(folder), config_text, files)
}

fn collect_files(folder: &Path, prefix: &str, files: &mut Vec<AddonFile>) -> Result<()> {
    for entry in entries(folder)? {
        let path = format!("{prefix}{}", name_of(&entry));
        // Links are not followed, because they can lead out of the folder.
        let kind = entry.symlink_metadata()?;
        if kind.is_dir() {
            collect_files(&entry, &format!("{path}/"), files)?;
        } else if kind.is_file() {
            files.push(AddonFile {
                path,
                contents: Contents::OnDisk(entry),
            });
        }
    }
    Ok(())
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
