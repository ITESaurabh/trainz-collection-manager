//! Takes an item out of the game, with the parts that nothing else needs.

use std::collections::{HashMap, HashSet};
use std::fs;

use super::record::{FolderState, Record};
use super::{Destination, Installed, remove_folder, try_again};
use crate::error::{Error, Result};
use crate::id::ItemId;

/// What removing an item would do. Making a plan changes nothing.
#[derive(Debug, Default, PartialEq)]
pub struct Removal {
    /// Folder names, including the item itself.
    pub folders: Vec<String>,
    /// Parts that stay, because another item uses them.
    pub staying: usize,
    /// The name of one item that still needs them.
    pub needed_by: String,
}

impl Removal {
    pub fn new(installed: &Installed, id: ItemId) -> Removal {
        let record = &installed.record;
        let others = record.wanted.iter().filter(|wanted| wanted.id != id);
        // Items that did not come from this app are never removed, and neither
        // is what they need.
        let own = installed.present.values().filter(|item| !item.by_app);
        let roots: Vec<ItemId> = others
            .map(|wanted| wanted.id)
            .chain(own.map(|item| item.id.id))
            .collect();

        let here = Graph::new(installed);
        let needed = here.everything_needed_by(&roots);
        let mut removal = Removal::default();
        for name in here.everything_needed_by(&[id]) {
            if !record.folders.contains_key(name) {
                continue;
            }
            if needed.contains(name) {
                removal.staying += 1;
            } else {
                removal.folders.push(name.to_string());
            }
        }
        removal.folders.sort();
        if removal.staying > 0 {
            let of_item = here.everything_needed_by(&[id]);
            let user = roots.iter().find(|&&root| {
                let of_root = here.everything_needed_by(&[root]);
                of_root.intersection(&of_item).next().is_some()
            });
            removal.needed_by = user.map_or(String::new(), |user| installed.name_of(*user));
        }
        removal
    }

    /// Folders in which somebody changed something after the install.
    pub fn changed(&self, destination: &Destination, record: &Record) -> Vec<String> {
        let is_changed = |name: &&String| {
            let now = FolderState::of(&destination.items().join(name));
            let then = record.folders.get(*name).map(|folder| folder.state);
            now.ok() != then
        };
        self.folders.iter().filter(is_changed).cloned().collect()
    }

    pub fn run(&self, destination: &Destination, id: ItemId) -> Result<()> {
        if destination.is_game_running()? {
            return Err(Error::GameRunning);
        }
        let mut record = Record::read(&destination.record())?;
        let temporary = destination.temporary();
        remove_folder(&temporary)?;
        fs::create_dir_all(&temporary)?;
        // Moving is all or nothing for each folder. Deleting is not.
        for name in &self.folders {
            let from = destination.items().join(name);
            if record.folders.contains_key(name) && from.exists() {
                try_again(|| fs::rename(&from, temporary.join(name)))?;
            }
        }
        for name in &self.folders {
            record.folders.remove(name);
        }
        record.wanted.retain(|wanted| wanted.id != id);
        record.write(&destination.record())?;
        remove_folder(&temporary)?;
        destination.look_for_new_items()
    }
}

/// Which folder needs which other folders.
struct Graph<'a> {
    installed: &'a Installed,
    replaced_by: HashMap<ItemId, &'a str>,
}

impl<'a> Graph<'a> {
    fn new(installed: &'a Installed) -> Graph<'a> {
        let mut replaced_by = HashMap::new();
        for (name, item) in &installed.present {
            for old in &item.replaces {
                replaced_by.insert(*old, name.as_str());
            }
        }
        Graph {
            installed,
            replaced_by,
        }
    }

    fn folder_of(&self, id: ItemId) -> Option<&'a str> {
        let direct = self.installed.by_id.get(&id).map(String::as_str);
        direct.or_else(|| self.replaced_by.get(&id).copied())
    }

    /// Folder names, including those of the items themselves.
    fn everything_needed_by(&self, ids: &[ItemId]) -> HashSet<&'a str> {
        let mut found = HashSet::new();
        let mut to_check: Vec<ItemId> = ids.to_vec();
        while let Some(id) = to_check.pop() {
            if let Some(name) = self.folder_of(id)
                && found.insert(name)
            {
                to_check.extend(&self.installed.present[name].needs);
            }
        }
        found
    }
}

impl Installed {
    pub fn name_of(&self, id: ItemId) -> String {
        let folder = self.by_id.get(&id);
        let recorded = folder.and_then(|name| self.record.folders.get(name));
        match (recorded, folder) {
            (Some(recorded), _) => recorded.name.clone(),
            (None, Some(folder)) => folder.clone(),
            (None, None) => id.to_string(),
        }
    }
}
