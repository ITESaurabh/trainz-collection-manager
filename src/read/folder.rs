//! Reads addons that are already open folders with a config.txt.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::addon::{Addon, AddonFile, Contents};
use crate::error::Result;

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

pub fn read(folder: &Path, config: &Path) -> Result<Addon<'static>> {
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
