//! `tcm-installed.json`: what the app put in a game. It is kept in the folder
//! of the game, so a fresh copy of the app still knows.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::id::{ItemId, VersionId};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Record {
    /// What the user asked for. Everything else came along as a part.
    pub wanted: Vec<VersionId>,
    /// The folders the app added, by name. Only these may be removed again.
    pub folders: BTreeMap<String, Folder>,
    /// Folders that are being moved into the game right now.
    pub unfinished: Option<Unfinished>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Folder {
    pub id: VersionId,
    pub name: String,
    pub needs: Vec<ItemId>,
    pub replaces: Vec<ItemId>,
    /// Tells whether somebody changed the files later.
    pub state: FolderState,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FolderState {
    pub files: u64,
    pub size: u64,
    pub modified: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Unfinished {
    pub wanted: VersionId,
    pub folders: BTreeMap<String, Folder>,
}

impl Record {
    pub fn read(path: &Path) -> Result<Record> {
        if !path.exists() {
            return Ok(Record::default());
        }
        let text = fs::read_to_string(path)?;
        serde_json::from_str(&text)
            .map_err(|error| Error::BadFile(path.to_path_buf(), error.to_string()))
    }

    pub fn write(&self, path: &Path) -> Result<()> {
        let text = serde_json::to_string_pretty(self)
            .map_err(|error| Error::BadFile(path.to_path_buf(), error.to_string()))?;
        // Written next to it first: half a record would be worse than an old one.
        let new = path.with_extension("new");
        fs::write(&new, text)?;
        fs::rename(&new, path)?;
        Ok(())
    }
}

impl FolderState {
    pub fn of(folder: &Path) -> Result<FolderState> {
        let mut state = FolderState::default();
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            let info = entry.metadata()?;
            if info.is_dir() {
                let inside = FolderState::of(&entry.path())?;
                state.files += inside.files;
                state.size += inside.size;
                state.modified = state.modified.max(inside.modified);
            } else {
                state.files += 1;
                state.size += info.len();
                state.modified = state.modified.max(crate::read::seconds(&info));
            }
        }
        Ok(state)
    }
}
