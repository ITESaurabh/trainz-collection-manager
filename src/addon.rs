//! One addon in memory, no matter where it was read from.

use std::path::PathBuf;

use crate::decompress::{decompress, unpacked_size};
use crate::error::{Error, Result};

/// The largest file or addon we accept. Real addons stay below this.
pub const MAX_SIZE: u64 = 1_000_000_000;

/// The `'a` means: an addon from a .cdp file points into the bytes of that
/// file, so those bytes have to stay in memory as long as the addon is used.
pub struct Addon<'a> {
    /// For example "kuid2 1234 5 6".
    pub folder_name: String,
    /// The contents of config.txt, which describes the addon.
    pub config_text: Vec<u8>,
    /// All other files.
    pub files: Vec<AddonFile<'a>>,
    /// The picture a .cdp file carries for the game's download page.
    pub thumbnail: Option<&'a [u8]>,
}

pub struct AddonFile<'a> {
    /// Path inside the addon folder, always with "/" between the parts.
    pub path: String,
    pub contents: Contents<'a>,
}

pub enum Contents<'a> {
    Compressed(&'a [u8]),
    OnDisk(PathBuf),
    InMemory(Vec<u8>),
}

impl<'a> Addon<'a> {
    /// Every reader creates addons through here, so the names in an `Addon`
    /// are always safe to use as paths.
    pub fn new(
        folder_name: String,
        config_text: Vec<u8>,
        files: Vec<AddonFile<'a>>,
    ) -> Result<Addon<'a>> {
        check_name(&folder_name)?;
        for file in &files {
            for part in file.path.split('/') {
                check_name(part)?;
            }
        }
        Ok(Addon {
            folder_name,
            config_text,
            files,
            thumbnail: None,
        })
    }
}

impl AddonFile<'_> {
    /// Size on the disk once it is unpacked.
    pub fn size(&self) -> u64 {
        match &self.contents {
            Contents::Compressed(data) => unpacked_size(data),
            Contents::OnDisk(path) => std::fs::metadata(path).map_or(0, |info| info.len()),
            Contents::InMemory(data) => data.len() as u64,
        }
    }

    /// Size as it is stored now.
    pub fn stored_size(&self) -> u64 {
        match &self.contents {
            Contents::Compressed(data) => data.len() as u64,
            _ => self.size(),
        }
    }

    pub fn read(&self) -> Result<Vec<u8>> {
        match &self.contents {
            Contents::Compressed(data) => decompress(data),
            Contents::OnDisk(path) => Ok(std::fs::read(path)?),
            Contents::InMemory(data) => Ok(data.clone()),
        }
    }
}

/// Refuses names that lead out of the folder ("..", "C:") and the ":" that
/// makes Windows write to a hidden stream of another file.
fn check_name(name: &str) -> Result<()> {
    // Windows ignores dots and spaces at the end, so ".. " is ".." as well.
    let only_dots = name.trim_end_matches(['.', ' ']).is_empty();
    if only_dots || name.contains(['/', '\\', ':', '\0']) {
        return Err(Error::UnsafeName(name.to_string()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn addon_with_file(path: &str) -> Result<Addon<'static>> {
        let file = AddonFile {
            path: path.to_string(),
            contents: Contents::InMemory(Vec::new()),
        };
        Addon::new("kuid 1 2".to_string(), Vec::new(), vec![file])
    }

    #[test]
    fn names_that_lead_out_of_the_folder_are_refused() {
        for path in [
            "",
            "..",
            "../x",
            "a/../../x",
            "a/.. /x",
            "/etc/x",
            "C:/x",
            "a\\..\\x",
            "x.txt:hidden",
        ] {
            assert!(addon_with_file(path).is_err(), "{path:?} was accepted");
        }
        for path in ["x.tga", "body/x.tga", "..x", "a..b/x."] {
            assert!(addon_with_file(path).is_ok(), "{path:?} was refused");
        }
    }
}
