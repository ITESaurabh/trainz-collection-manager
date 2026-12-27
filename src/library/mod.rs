//! A collection and what the app knows about it.
//!
//! Everything the app writes goes into `_tcm-data` inside the collection. The
//! addon files themselves are only read.

pub mod database;
pub mod describe;
pub mod item;
pub mod lists;
pub mod new_item;
pub mod pictures;
pub mod scan;

use std::fs::{self, File};
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use database::Database;

pub const DATA_FOLDER: &str = "_tcm-data";
/// Where files go that are added through the app.
pub const ADDED_FOLDER: &str = "added";

const README: &str = "\
This folder belongs to Trainz Collection Manager. It makes the collection open
quickly on any computer.

library.db   What is in your addon files. Safe to delete, the app makes it again.
pictures     Photos, named after the KUID, such as 1234_5.webp. You can add
             your own as .webp, .jpg or .png. For a route, 1234_5_map.webp is the
             picture of its map.
lists        Your lists. The app cannot make these again.
repairs.txt  Replacements for missing dependencies, if you have such a file.
tested.txt   Which items are known to work, if you have such a file.
";

/// The places where the data of a collection is kept.
#[derive(Clone, Debug, PartialEq)]
pub struct DataFolder {
    pub collection: PathBuf,
}

impl DataFolder {
    pub fn path(&self) -> PathBuf {
        self.collection.join(DATA_FOLDER)
    }

    pub fn database(&self) -> PathBuf {
        self.path().join("library.db")
    }

    pub fn pictures(&self) -> PathBuf {
        self.path().join("pictures")
    }

    pub fn lists(&self) -> PathBuf {
        self.path().join("lists")
    }

    pub fn repairs(&self) -> PathBuf {
        self.path().join("repairs.txt")
    }

    pub fn tested(&self) -> PathBuf {
        self.path().join("tested.txt")
    }

    /// A path as it is saved: inside the collection and always with "/", so
    /// that it works with another drive letter and on another system.
    pub fn relative(&self, path: &Path) -> String {
        let inside = path.strip_prefix(&self.collection).unwrap_or(path);
        inside.to_string_lossy().replace('\\', "/")
    }
}

/// An opened collection.
pub struct Library {
    pub folder: DataFolder,
    pub database: Database,
    /// Why nothing can be changed. `None` if everything works.
    pub read_only: Option<Error>,
    /// Held as long as the app may write, so that a second computer cannot.
    _lock: Option<File>,
}

impl Library {
    /// Opens a collection. The first time, this creates the data folder.
    pub fn open(collection: &Path) -> Result<Library> {
        if !collection.is_dir() {
            return Err(Error::CollectionMissing(collection.to_path_buf()));
        }
        let folder = DataFolder {
            collection: collection.to_path_buf(),
        };
        let (lock, reason) = match prepare(&folder) {
            Ok(lock) => match Database::open(&folder.database()) {
                Ok(database) => {
                    return Ok(Library {
                        folder,
                        database,
                        read_only: None,
                        _lock: Some(lock),
                    });
                }
                Err(Error::NewerData) => (Some(lock), Error::NewerData),
                Err(error) => return Err(error),
            },
            Err(error) => (None, error),
        };
        // Browsing is still possible if the data is there.
        if !folder.database().exists() {
            return Err(reason);
        }
        Ok(Library {
            database: Database::open_read_only(&folder.database())?,
            folder,
            read_only: Some(reason),
            _lock: lock,
        })
    }

    /// Whether this folder was opened as a collection before.
    pub fn was_scanned(collection: &Path) -> bool {
        collection.join(DATA_FOLDER).join("library.db").exists()
    }
}

fn prepare(folder: &DataFolder) -> Result<File> {
    let not_writable = |_| Error::NotWritable(folder.collection.clone());
    fs::create_dir_all(folder.pictures()).map_err(not_writable)?;
    fs::create_dir_all(folder.lists()).map_err(not_writable)?;
    let lock = File::create(folder.path().join("in-use")).map_err(not_writable)?;
    if lock.try_lock().is_err() {
        return Err(Error::InUse);
    }
    fs::write(
        folder.path().join("README.txt"),
        README.replace('\n', "\r\n"),
    )
    .map_err(not_writable)?;
    Ok(lock)
}
