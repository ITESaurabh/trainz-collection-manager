//! Writes an addon to disk as an open folder.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::addon::Addon;
use crate::error::{Error, Result};

/// Creates the addon's folder inside `parent` and returns its path. A folder
/// that is already there is never changed.
pub fn unpack(addon: &Addon, parent: &Path) -> Result<PathBuf> {
    let folder = parent.join(&addon.folder_name);
    fs::create_dir_all(parent)?;
    fs::create_dir(&folder).map_err(|error| match error.kind() {
        ErrorKind::AlreadyExists => Error::AlreadyThere(folder.clone()),
        _ => Error::Io(error),
    })?;
    if let Err(error) = write_files(addon, &folder) {
        // Half an addon looks like a whole one to the game.
        fs::remove_dir_all(&folder)?;
        return Err(error);
    }
    Ok(folder)
}

fn write_files(addon: &Addon, folder: &Path) -> Result<()> {
    fs::write(folder.join("config.txt"), &addon.config_text)?;
    for file in &addon.files {
        let path = folder.join(&file.path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, file.read()?)?;
    }
    Ok(())
}
