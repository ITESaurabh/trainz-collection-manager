//! Your own lists of items. Each one is a text file, so you can send it to a
//! friend or change it by hand:
//!
//! ```text
//! <kuid:1234:5>  Class 24 green
//! ```

use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::id::VersionId;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct List {
    pub name: String,
    pub lines: Vec<Line>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub id: VersionId,
    /// Only for people who read the file, and for items you do not have.
    pub name: String,
}

impl List {
    pub fn contains(&self, id: VersionId) -> bool {
        self.lines.iter().any(|line| line.id.id == id.id)
    }

    /// Adds the item, or takes it off if it was on the list.
    pub fn toggle(&mut self, id: VersionId, name: &str) {
        if self.contains(id) {
            self.lines.retain(|line| line.id.id != id.id);
        } else {
            self.lines.push(Line {
                id,
                name: name.to_string(),
            });
        }
    }

    pub fn read(path: &Path) -> Result<List> {
        let text = crate::text::for_display(&fs::read(path)?);
        let lines = text.lines().filter_map(|line| {
            let (id, name) = line.split_once('>')?;
            Some(Line {
                id: VersionId::parse(id)?,
                name: name.trim().to_string(),
            })
        });
        Ok(List {
            name: path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            lines: lines.collect(),
        })
    }

    pub fn write(&self, path: &Path) -> Result<()> {
        let lines = self
            .lines
            .iter()
            .map(|line| format!("{}  {}\r\n", line.id, line.name));
        // Written next to it first, so that a full disk does not cost the list.
        let new = path.with_extension("new");
        fs::write(&new, lines.collect::<String>())?;
        fs::rename(&new, path)?;
        Ok(())
    }
}

/// All lists in a folder, sorted by name.
pub fn read_all(folder: &Path) -> Result<Vec<List>> {
    let mut lists = Vec::new();
    if folder.exists() {
        for entry in fs::read_dir(folder)? {
            let path = entry?.path();
            if path.extension().is_some_and(|extension| extension == "txt") {
                lists.push(List::read(&path)?);
            }
        }
    }
    lists.sort_by_key(|list| list.name.to_lowercase());
    Ok(lists)
}

/// Where a list is kept. The name becomes a file name, so some characters are
/// not possible.
pub fn path_of(folder: &Path, name: &str) -> Result<PathBuf> {
    let forbidden = ['/', '\\', ':', '*', '?', '"', '<', '>', '|'];
    if name.trim().is_empty() || name.starts_with('.') || name.contains(forbidden) {
        return Err(Error::BadListName);
    }
    Ok(folder.join(format!("{}.txt", name.trim())))
}
