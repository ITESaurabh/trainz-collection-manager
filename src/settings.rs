//! What the app remembers on this computer. Everything about a collection
//! itself is kept inside the collection, see `library`.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)] // settings that an older version did not have yet
pub struct Settings {
    pub collections: Vec<PathBuf>,
    pub collection: Option<PathBuf>,
    pub games: Vec<PathBuf>,
    pub target: Target,
    /// Where items go without a game.
    pub save_folder: Option<PathBuf>,
    /// For example "wine TRS2004.exe". Not used on Windows.
    pub start_command: String,
    /// Positions in the lists of sizes below.
    pub text_size: usize,
    pub tile_size: usize,
    pub grouped: bool,
    pub as_list: bool,
    /// Height of the details above the items. 0 for the normal height.
    pub details_height: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Target {
    /// The user has not chosen yet.
    #[default]
    Undecided,
    Game(PathBuf),
    SaveFolder,
}

/// Normal, large, larger.
pub const TEXT_SIZES: [f32; 3] = [1.0, 1.12, 1.25];
/// Width of the pictures: small, medium, large.
pub const TILE_SIZES: [f32; 3] = [122.0, 152.0, 215.0];

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            collections: Vec::new(),
            collection: None,
            games: Vec::new(),
            target: Target::Undecided,
            save_folder: None,
            start_command: String::new(),
            text_size: 0,
            tile_size: 1,
            grouped: true,
            as_list: false,
            details_height: 0.0,
        }
    }
}

impl Settings {
    /// Unreadable settings are not worth stopping for, so the app then starts
    /// as if it were new.
    pub fn read() -> Settings {
        let text = path().and_then(|path| fs::read_to_string(path).ok());
        text.and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn write(&self) -> Result<()> {
        let Some(path) = path() else { return Ok(()) };
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let text = serde_json::to_string_pretty(self)
            .map_err(|error| Error::BadFile(path.clone(), error.to_string()))?;
        Ok(fs::write(path, text)?)
    }
}

/// The usual place for settings on each system.
fn path() -> Option<PathBuf> {
    let variable = |name| std::env::var_os(name).map(PathBuf::from);
    let folder = if cfg!(windows) {
        variable("APPDATA")?
    } else if cfg!(target_os = "macos") {
        variable("HOME")?.join("Library/Application Support")
    } else {
        variable("XDG_CONFIG_HOME").or_else(|| Some(variable("HOME")?.join(".config")))?
    };
    Some(
        folder
            .join("Trainz Collection Manager")
            .join("settings.json"),
    )
}
