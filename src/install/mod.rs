//! Puts items into a game, or into an ordinary folder, and takes them out.

pub mod add;
pub mod record;
pub mod remove;

use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use crate::config::Config;
use crate::error::{Error, Result};
use crate::games::trs2004::Trs2004;
use crate::id::{ItemId, VersionId};
use crate::library::new_item;
use record::Record;

const RECORD: &str = "tcm-installed.json";
/// Unpacking happens here first. It is on the same disk as the game, so moving
/// a finished folder into place takes no time and cannot stop halfway.
const TEMPORARY: &str = "tcm-temporary";

/// Where items go.
#[derive(Clone, Debug, PartialEq)]
pub enum Destination {
    Game(Trs2004),
    /// For people without a game on this computer.
    Folder(PathBuf),
}

impl Destination {
    pub fn items(&self) -> PathBuf {
        match self {
            Destination::Game(game) => game.downloads(),
            Destination::Folder(folder) => folder.clone(),
        }
    }

    pub fn record(&self) -> PathBuf {
        self.root().join(RECORD)
    }

    fn temporary(&self) -> PathBuf {
        self.root().join(TEMPORARY)
    }

    fn root(&self) -> &Path {
        match self {
            Destination::Game(game) => &game.folder,
            Destination::Folder(folder) => folder,
        }
    }

    pub fn is_game_running(&self) -> Result<bool> {
        match self {
            Destination::Game(game) => game.is_running(),
            Destination::Folder(_) => Ok(false),
        }
    }

    fn look_for_new_items(&self) -> Result<()> {
        match self {
            Destination::Game(game) => game.look_for_new_items(),
            Destination::Folder(_) => Ok(()),
        }
    }
}

/// An item that is in the game now.
#[derive(Clone, Debug, PartialEq)]
pub struct Present {
    pub id: VersionId,
    pub needs: Vec<ItemId>,
    pub replaces: Vec<ItemId>,
    /// `false` if it was there already or came from somewhere else.
    pub by_app: bool,
}

/// What is in a game or folder at this moment.
#[derive(Clone, Debug, Default)]
pub struct Installed {
    pub record: Record,
    /// Everything that is there, by folder name.
    pub present: HashMap<String, Present>,
    /// The same folders by id.
    by_id: HashMap<ItemId, String>,
}

impl Installed {
    /// Reads the game's folder. If an earlier install was cut short, this
    /// finishes it first.
    pub fn read(destination: &Destination) -> Result<Installed> {
        let mut record = Record::read(&destination.record())?;
        if record.unfinished.is_some() {
            add::finish(destination, &mut record)?;
        }
        remove_folder(&destination.temporary())?;

        let mut installed = Installed::default();
        let items = destination.items();
        if items.is_dir() {
            for entry in fs::read_dir(&items)? {
                let path = entry?.path();
                let name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                let present = match record.folders.get(&name) {
                    Some(folder) => Some(Present {
                        id: folder.id,
                        needs: folder.needs.clone(),
                        replaces: folder.replaces.clone(),
                        by_app: true,
                    }),
                    None => read_present(&path, &name),
                };
                if let Some(present) = present {
                    installed.by_id.insert(present.id.id, name.clone());
                    installed.present.insert(name, present);
                }
            }
        }
        // Someone may have deleted folders by hand.
        record
            .folders
            .retain(|name, _| installed.present.contains_key(name));
        record
            .wanted
            .retain(|wanted| installed.by_id.contains_key(&wanted.id));
        installed.record = record;
        Ok(installed)
    }

    pub fn has(&self, id: ItemId) -> bool {
        self.by_id.contains_key(&id)
    }

    pub fn ids(&self) -> impl Iterator<Item = ItemId> {
        self.by_id.keys().copied()
    }

    /// Whether the user asked for this item, and it did not just come along.
    pub fn is_wanted(&self, id: ItemId) -> bool {
        self.record.wanted.iter().any(|wanted| wanted.id == id)
    }
}

fn read_present(folder: &Path, name: &str) -> Option<Present> {
    let config = Config::parse(&fs::read(folder.join("config.txt")).ok()?);
    let id = VersionId::parse(config.value("kuid")).or_else(|| VersionId::parse(name))?;
    let needs = new_item::needs(&config, id.id);
    Some(Present {
        id,
        needs: needs.into_iter().map(|need| need.id).collect(),
        replaces: new_item::replaces(&config),
        by_app: false,
    })
}

fn remove_folder(folder: &Path) -> Result<()> {
    if folder.exists() {
        try_again(|| fs::remove_dir_all(folder))?;
    }
    Ok(())
}

/// An empty folder on the same disk as the game. This is the first thing that
/// gets written there, so it also shows whether that is allowed.
fn make_temporary(destination: &Destination) -> Result<PathBuf> {
    let temporary = destination.temporary();
    remove_folder(&temporary)?;
    fs::create_dir_all(&temporary).map_err(|error| match error.kind() {
        ErrorKind::PermissionDenied => Error::GameProtected(destination.root().to_path_buf()),
        _ => Error::Io(error),
    })?;
    Ok(temporary)
}

/// Virus scanners hold on to new files for a moment, which makes Windows
/// refuse to move or delete them.
fn try_again(action: impl Fn() -> std::io::Result<()>) -> Result<()> {
    for _ in 0..30 {
        if action().is_ok() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(100));
    }
    Ok(action()?)
}
