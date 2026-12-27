//! Installing. The work is split so that nothing breaks if it stops halfway:
//!
//! 1. Unpack everything into a temporary folder and repair it there.
//! 2. Write down which folders are about to be added.
//! 3. Move the finished folders into the game.
//!
//! After step 2, `finish` can complete the job, also the next time the app
//! starts. Before it, the game was not touched yet.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use super::record::{Folder, FolderState, Record, Unfinished};
use super::{Destination, Installed, make_temporary, remove_folder, try_again};
use crate::addon::Addon;
use crate::config::Config;
use crate::error::{Error, Result};
use crate::id::{ItemId, VersionId};
use crate::library::database::Database;
use crate::library::new_item::addon_id;
use crate::parts::{Catalogue, Found, Parts};
use crate::read::{Next, Opening, archive, cdp, folder, seven_zip::Entry};
use crate::repairs::{self, Repair, Repairs};
use crate::unpack::unpack;

/// What the app is doing with an item, for the bar at the top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    FindingParts,
    /// How far 7-Zip is with that, in percent.
    Opening(u32),
    Unpacking,
    Repairing,
    Copying,
}

/// What an install would do. Making a plan changes nothing.
pub struct Plan {
    /// Positions in the catalogue of everything that has to be copied.
    pub to_copy: Vec<usize>,
    pub parts: Parts,
    pub size: u64,
    pub unpacked_size: u64,
}

impl Plan {
    pub fn new(
        catalogue: &Catalogue,
        repairs: &Repairs,
        installed: &Installed,
        wanted: &[usize],
    ) -> Plan {
        let parts = catalogue.parts_of(wanted, repairs);
        let mut to_copy: Vec<usize> = wanted.iter().chain(&parts.items).copied().collect();
        to_copy.retain(|&position| !installed.has(catalogue.items[position].id.id));
        let sum = |size: fn(&crate::library::item::Item) -> u64| {
            to_copy
                .iter()
                .map(|&position| size(&catalogue.items[position]))
                .sum()
        };
        Plan {
            size: sum(|item| item.size),
            unpacked_size: sum(|item| item.unpacked_size),
            to_copy,
            parts,
        }
    }
}

/// Everything needed to install one item, so that it can run on its own while
/// the user goes on browsing.
pub struct Job {
    pub wanted: VersionId,
    pub destination: Destination,
    items: Vec<JobItem>,
    unpacked_size: u64,
}

struct JobItem {
    id: VersionId,
    name: String,
    needs: Vec<ItemId>,
    replaces: Vec<ItemId>,
    repairs: Vec<Repair>,
    file: PathBuf,
    place: String,
    entries: Vec<Entry>,
}

impl Job {
    pub fn new(
        plan: &Plan,
        wanted: VersionId,
        catalogue: &Catalogue,
        repairs: &Repairs,
        database: &Database,
        collection: &Path,
        destination: Destination,
    ) -> Result<Job> {
        let mut items = Vec::new();
        for &position in &plan.to_copy {
            let item = &catalogue.items[position];
            let details = database.details(item.key)?;
            let repairs = repairs.needed(item, catalogue);
            let need = |id: ItemId| {
                let repair = repairs.iter().find(|repair| repair.missing == id);
                repair.map_or(id, |repair| repair.replacement.id)
            };
            items.push(JobItem {
                id: item.id,
                name: item.name.clone(),
                needs: item.needs.iter().map(|need_| need(need_.id)).collect(),
                replaces: item.replaces.clone(),
                repairs,
                file: collection.join(details.file),
                place: details.place,
                entries: details.entries,
            });
        }
        Ok(Job {
            wanted,
            destination,
            items,
            unpacked_size: plan.unpacked_size,
        })
    }

    pub fn has_repairs(&self) -> bool {
        self.items.iter().any(|item| !item.repairs.is_empty())
    }

    /// Does the work. `report` gets the step and how far the job is, 0 to 1.
    pub fn run(self, report: &dyn Fn(Step, f32), cancelled: &AtomicBool) -> Result<()> {
        report(Step::FindingParts, 0.0);
        let destination = &self.destination;
        if destination.is_game_running()? {
            return Err(Error::GameRunning);
        }
        let temporary = make_temporary(destination)?;
        check_room(&temporary, self.unpacked_size)?;
        fs::create_dir_all(destination.items())?;
        let result = self.unpack_all(&temporary, report, cancelled);
        if result.is_err() {
            remove_folder(&temporary)?;
        }
        let folders = result?;

        report(Step::Copying, 0.95);
        let mut record = Record::read(&destination.record())?;
        record.unfinished = Some(Unfinished {
            wanted: self.wanted,
            folders,
        });
        record.write(&destination.record())?;
        finish(destination, &mut record)
    }

    /// Returns the folders that are ready to be moved.
    fn unpack_all(
        &self,
        temporary: &Path,
        report: &dyn Fn(Step, f32),
        cancelled: &AtomicBool,
    ) -> Result<BTreeMap<String, Folder>> {
        let mut folders = BTreeMap::new();
        let mut unpack_one = |item: &JobItem, addon: Addon| -> Result<()> {
            if cancelled.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            let done = folders.len() as f32 / self.items.len() as f32 * 0.9;
            let step = if item.repairs.is_empty() {
                Step::Unpacking
            } else {
                Step::Repairing
            };
            report(step, done);
            let (name, folder) = unpack_item(item, addon, temporary)?;
            // Folders that are already in the game are left alone.
            if self.destination.items().join(&name).exists() {
                remove_folder(&temporary.join(&name))?;
            } else {
                folders.insert(name, folder);
            }
            Ok(())
        };

        let mut done = vec![false; self.items.len()];
        for number in 0..self.items.len() {
            if done[number] {
                continue;
            }
            let item = &self.items[number];
            let ready = done.iter().filter(|&&done| done).count();
            let ready = ready as f32 / self.items.len() as f32 * 0.9;
            // Items from the same file are read together, because opening a
            // large archive takes longer than reading a few items from it.
            let same_file: Vec<usize> = (number..self.items.len())
                .filter(|&other| self.items[other].file == item.file)
                .collect();
            for &other in &same_file {
                done[other] = true;
            }
            let items: Vec<&JobItem> = same_file.iter().map(|&other| &self.items[other]).collect();
            let opening = |percent| {
                if cancelled.load(Ordering::Relaxed) {
                    return Next::Stop;
                }
                report(Step::Opening(percent), ready);
                Next::Continue
            };
            read_items(&items, &opening, &mut unpack_one)?;
        }
        Ok(folders)
    }
}

/// Reads items that are all in the same .cdp, folder or archive.
fn read_items(
    items: &[&JobItem],
    opening: &Opening,
    unpack_one: &mut dyn FnMut(&JobItem, Addon) -> Result<()>,
) -> Result<()> {
    let file = &items[0].file;
    let mut missing: Vec<&JobItem> = items.to_vec();
    let mut handle = |addon: Addon| -> Result<()> {
        let id = addon_id(&addon, &Config::parse(&addon.config_text));
        let position = missing.iter().position(|item| Some(item.id) == id);
        match position {
            Some(position) => unpack_one(missing.remove(position), addon),
            None => Ok(()), // a pack holds more than what we need
        }
    };

    if !items[0].place.is_empty() {
        let mut wanted: Vec<(String, Vec<Entry>)> = Vec::new();
        for item in items {
            if !wanted.iter().any(|(place, _)| *place == item.place) {
                wanted.push((item.place.clone(), item.entries.clone()));
            }
        }
        let mut result = Ok(());
        archive::read_some(file, wanted, opening, &mut |_, found| {
            result = found.and_then(&mut handle);
            if result.is_ok() {
                Next::Continue
            } else {
                Next::Stop
            }
        })?;
        result?;
    } else if file.is_dir() {
        handle(folder::read(file)?)?;
    } else {
        for addon in cdp::read(&fs::read(file)?)? {
            handle(addon)?;
        }
    }
    if missing.is_empty() {
        Ok(())
    } else {
        Err(Error::NotInSource)
    }
}

fn unpack_item(item: &JobItem, mut addon: Addon, temporary: &Path) -> Result<(String, Folder)> {
    addon.folder_name = item.id.folder_name();
    if !item.repairs.is_empty() {
        addon.config_text = repairs::apply(&addon.config_text, &item.repairs);
    }
    let folder = unpack(&addon, temporary)?;
    Ok((
        addon.folder_name,
        Folder {
            id: item.id,
            name: item.name.clone(),
            needs: item.needs.clone(),
            replaces: item.replaces.clone(),
            state: FolderState::of(&folder)?,
        },
    ))
}

/// Moves the folders of an unfinished install into the game and updates the
/// record. Folders that were moved before an interruption are fine as well.
pub fn finish(destination: &Destination, record: &mut Record) -> Result<()> {
    let Some(unfinished) = record.unfinished.take() else {
        return Ok(());
    };
    for (name, folder) in unfinished.folders {
        let from = destination.temporary().join(&name);
        let to = destination.items().join(&name);
        if from.exists() && !to.exists() {
            try_again(|| fs::rename(&from, &to))?;
        }
        if to.exists() {
            record.folders.insert(name, folder);
        }
    }
    if !record.wanted.contains(&unfinished.wanted) {
        record.wanted.push(unfinished.wanted);
    }
    record.write(&destination.record())?;
    remove_folder(&destination.temporary())?;
    destination.look_for_new_items()
}

/// Some room is left over, because a full disk also stops the game.
fn check_room(folder: &Path, size: u64) -> Result<()> {
    let needed = size + 100_000_000;
    let Ok(disks) = sysinfo::Disks::new_with_refreshed_list() else {
        return Ok(()); // a full disk is noticed while unpacking as well
    };
    let folder = fs::canonicalize(folder)?;
    let folder = folder.to_string_lossy().replace(r"\\?\", "");
    let disk = disks
        .iter()
        .filter(|disk| folder.starts_with(&*disk.mount_point().to_string_lossy()))
        .max_by_key(|disk| disk.mount_point().as_os_str().len());
    match disk {
        Some(disk) if disk.available_space() < needed => Err(Error::NoRoom {
            needed,
            free: disk.available_space(),
        }),
        _ => Ok(()),
    }
}

/// Why an item would not show up in the game after installing it.
pub fn missing_wheels(parts: &Parts, catalogue: &Catalogue, position: usize) -> bool {
    use crate::library::item::Purpose;
    let needs = &catalogue.items[position].needs;
    let own = |id| {
        needs
            .iter()
            .any(|need| need.id == id && need.purpose != Purpose::Other)
    };
    parts
        .missing
        .iter()
        .any(|(id, _)| own(*id) && catalogue.find(*id) == Found::Nowhere)
}
