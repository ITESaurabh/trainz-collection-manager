//! Finds the addons in an archive: .cdp files and open addon folders.
//!
//! Nothing is unpacked to disk. The archive is read from start to end, and the
//! files of an addon folder are kept until the last one has arrived.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use super::folder::is_config;
use super::seven_zip::{self, Entry};
use super::{Next, Opening, Place, Visit, cdp, is_cdp};
use crate::addon::{Addon, AddonFile, Contents, MAX_SIZE};
use crate::error::{Error, Result};

/// One addon folder in the archive, or a single .cdp file.
#[derive(Default)]
struct Group {
    entries: Vec<Entry>,
    size: u64,
    /// What has arrived so far, in the order of `entries`.
    contents: Vec<Vec<u8>>,
    damaged: bool,
}

/// Reads all addons.
pub fn read(archive: &Path, opening: &Opening, visit: &mut Visit) -> Result<()> {
    // The list comes second, because 7-Zip does not tell how far it is with
    // that. It is quick by then: the system still has what 7-Zip needs from
    // the disk in memory.
    let stream = seven_zip::Stream::open(archive, opening)?;
    let entries = match seven_zip::list(archive, &|_| opening(100)) {
        Ok(entries) => entries,
        Err(error) => {
            let _ = stream.stop();
            return Err(error);
        }
    };
    let addon_folders = find_addon_folders(&entries);

    let mut groups: HashMap<String, Group> = HashMap::new();
    for entry in &entries {
        if let Some(path) = group_path(&entry.path, &addon_folders) {
            let group = groups.entry(path.to_string()).or_default();
            group.size += entry.size;
            group.entries.push(entry.clone());
        }
    }
    read_stream(archive, &entries, stream, groups, visit)
}

/// Reads only some addons. `wanted` holds their path in the archive and their
/// entries, as `Place` gave them when the whole archive was read.
pub fn read_some(
    archive: &Path,
    wanted: Vec<(String, Vec<Entry>)>,
    opening: &Opening,
    visit: &mut Visit,
) -> Result<()> {
    let mut groups: HashMap<String, Group> = HashMap::new();
    for (path, entries) in wanted {
        let size = entries.iter().map(|entry| entry.size).sum();
        groups.insert(
            path,
            Group {
                entries,
                size,
                ..Group::default()
            },
        );
    }
    let mut entries: Vec<Entry> = groups
        .values()
        .flat_map(|group| group.entries.clone())
        .collect();
    // 7-Zip delivers files in the order of the archive, whatever we ask for.
    entries.sort_by_key(|entry| entry.position);
    let stream = seven_zip::Stream::open_some(archive, &entries, opening)?;
    read_stream(archive, &entries, stream, groups, visit)
}

fn read_stream(
    archive: &Path,
    entries: &[Entry],
    mut stream: seven_zip::Stream,
    mut groups: HashMap<String, Group>,
    visit: &mut Visit,
) -> Result<()> {
    let group_of_entry: HashMap<usize, String> = groups
        .iter()
        .flat_map(|(path, group)| {
            let positions = group.entries.iter().map(|entry| entry.position);
            positions.map(|position| (position, path.clone()))
        })
        .collect();
    let total_size: u64 = entries.iter().map(|entry| entry.size).sum();
    let mut size_done = 0;

    // ponytail: in a damaged .zip, all files after the bad one are reported as
    // damaged too. Restarting 7-Zip after the bad file would save them.
    for entry in entries {
        size_done += entry.size;
        let Some(path) = group_of_entry.get(&entry.position) else {
            stream.skip(entry)?;
            continue;
        };
        let group = groups.entry(path.clone()).or_default();
        if group.size > MAX_SIZE {
            stream.skip(entry)?;
            group.contents.push(Vec::new());
        } else {
            let contents = stream.read(entry)?;
            group.damaged |= contents.is_none();
            group.contents.push(contents.unwrap_or_default());
        }

        if group.contents.len() == group.entries.len() {
            let group = groups.remove(path).unwrap_or_default();
            let done = size_done as f32 / total_size.max(1) as f32;
            if hand_over(archive, path, group, done, visit) == Next::Stop {
                return stream.stop();
            }
        }
    }
    stream.finish()
}

fn hand_over(archive: &Path, path: &str, group: Group, done: f32, visit: &mut Visit) -> Next {
    let entries = group.entries;
    let place = Place {
        in_archive: path,
        entries: &entries,
        done,
    };
    if group.size > MAX_SIZE {
        visit(&place, Err(Error::TooLarge))
    } else if group.damaged {
        let problem = Error::Damaged("it is in a broken part of the archive");
        visit(&place, Err(problem))
    } else if is_single_file(path, &entries) {
        cdp::visit_addons(&group.contents[0], &place, visit)
    } else {
        let addon = make_addon(archive, path, &entries, group.contents);
        visit(&place, addon)
    }
}

fn is_single_file(path: &str, entries: &[Entry]) -> bool {
    entries.len() == 1 && entries[0].path == path
}

fn make_addon(
    archive: &Path,
    folder: &str,
    entries: &[Entry],
    contents: Vec<Vec<u8>>,
) -> Result<Addon<'static>> {
    let mut config_text = Vec::new();
    let mut files = Vec::new();
    for (entry, contents) in entries.iter().zip(contents) {
        let path = entry.path[folder.len()..].trim_start_matches('/');
        if is_config(path) {
            config_text = contents;
        } else {
            files.push(AddonFile {
                path: path.to_string(),
                contents: Contents::InMemory(contents),
            });
        }
    }
    // Some archives hold the files of one addon without a folder around them.
    let folder_name = match folder.rsplit('/').next() {
        None | Some("") => archive.file_stem().unwrap_or_default().to_string_lossy(),
        Some(name) => name.into(),
    };
    Addon::new(folder_name.into_owned(), config_text, files)
}

/// All folders with a config.txt directly in them.
fn find_addon_folders(entries: &[Entry]) -> HashSet<&str> {
    entries
        .iter()
        .map(|entry| entry.path.rsplit_once('/').unwrap_or(("", &entry.path)))
        .filter(|(_, file_name)| is_config(file_name))
        .map(|(folder, _)| folder)
        .collect()
}

/// The addon folder a file belongs to, or the file itself if it is a .cdp.
/// `None` if it does not belong to an addon.
fn group_path<'p>(path: &'p str, addon_folders: &HashSet<&str>) -> Option<&'p str> {
    if addon_folders.contains("") {
        return Some("");
    }
    // From the outside in, because an addon may have a config.txt further down.
    for (position, _) in path.match_indices('/') {
        if addon_folders.contains(&path[..position]) {
            return Some(&path[..position]);
        }
    }
    is_cdp(Path::new(path)).then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_assigned_to_their_addon() {
        let folders = HashSet::from(["a/kuid 1 2", "a/kuid 1 2/inner"]);
        for (path, expected) in [
            ("a/kuid 1 2/config.txt", Some("a/kuid 1 2")),
            ("a/kuid 1 2/inner/x.im", Some("a/kuid 1 2")),
            ("a/kuid 1 20/x.im", None),
            ("a/x.CDP", Some("a/x.CDP")),
            ("a/readme.txt", None),
        ] {
            assert_eq!(group_path(path, &folders), expected);
        }
        let everything = HashSet::from([""]);
        assert_eq!(group_path("b/x.im", &everything), Some(""));
    }
}
