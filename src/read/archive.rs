//! Finds the addons in an archive: .cdp files and open addon folders.
//!
//! Nothing is unpacked to disk. The archive is read once from start to end,
//! and the files of an addon folder are kept until the last one has arrived.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use super::folder::is_config;
use super::seven_zip::{self, Entry};
use super::{Visit, cdp, is_cdp};
use crate::addon::{Addon, AddonFile, Contents, MAX_SIZE};
use crate::error::{Error, Result};

/// What has arrived so far of one addon folder, or of a single .cdp file.
#[derive(Default)]
struct Group {
    /// Path inside the addon folder, and the contents.
    files: Vec<(String, Vec<u8>)>,
    files_missing: usize,
    size: u64,
    damaged: bool,
}

pub fn read(archive: &Path, visit: &mut Visit) -> Result<()> {
    let entries = seven_zip::list(archive)?;
    let addon_folders = find_addon_folders(&entries);

    let mut groups: HashMap<&str, Group> = HashMap::new();
    for entry in &entries {
        if let Some((group_path, _)) = split_path(&entry.path, &addon_folders) {
            let group = groups.entry(group_path).or_default();
            group.files_missing += 1;
            group.size += entry.size;
        }
    }

    // ponytail: in a damaged .zip, all files after the bad one are reported as
    // damaged too. Restarting 7-Zip after the bad file would save them.
    let mut stream = seven_zip::Stream::open(archive)?;
    for entry in &entries {
        let split = split_path(&entry.path, &addon_folders);
        let Some((group_path, file_path)) = split else {
            stream.skip(entry)?;
            continue;
        };
        let group = groups.entry(group_path).or_default();
        if group.size > MAX_SIZE {
            stream.skip(entry)?;
        } else if let Some(contents) = stream.read(entry)? {
            group.files.push((file_path.to_string(), contents));
        } else {
            group.damaged = true;
        }

        group.files_missing -= 1;
        if group.files_missing == 0 {
            let group = groups.remove(group_path).unwrap_or_default();
            hand_over(archive, group_path, group, visit);
        }
    }
    stream.finish()
}

fn hand_over(archive: &Path, group_path: &str, group: Group, visit: &mut Visit) {
    let place = archive.join(group_path).display().to_string();
    if group.size > MAX_SIZE {
        visit(&place, Err(Error::TooLarge));
    } else if group.damaged {
        visit(
            &place,
            Err(Error::Damaged("it is in a broken part of the archive")),
        );
    } else if is_cdp(Path::new(group_path)) {
        for (_, contents) in &group.files {
            cdp::visit_addons(contents, &place, visit);
        }
    } else {
        visit(&place, read_folder(archive, group_path, group));
    }
}

fn read_folder(archive: &Path, folder: &str, group: Group) -> Result<Addon<'static>> {
    let mut config_text = Vec::new();
    let mut files = Vec::new();
    for (path, contents) in group.files {
        if is_config(&path) {
            config_text = contents;
        } else {
            let contents = Contents::InMemory(contents);
            files.push(AddonFile { path, contents });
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

/// Splits a path into the addon it belongs to and the path inside that addon.
/// `None` if the file does not belong to an addon.
fn split_path<'p>(path: &'p str, addon_folders: &HashSet<&str>) -> Option<(&'p str, &'p str)> {
    if addon_folders.contains("") {
        return Some(("", path));
    }
    // From the outside in, because an addon may have a config.txt further down.
    for (position, _) in path.match_indices('/') {
        if addon_folders.contains(&path[..position]) {
            return Some((&path[..position], &path[position + 1..]));
        }
    }
    is_cdp(Path::new(path)).then_some((path, ""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_assigned_to_their_addon() {
        let folders = HashSet::from(["a/kuid 1 2", "a/kuid 1 2/inner"]);
        for (path, expected) in [
            ("a/kuid 1 2/config.txt", Some(("a/kuid 1 2", "config.txt"))),
            ("a/kuid 1 2/inner/x.im", Some(("a/kuid 1 2", "inner/x.im"))),
            ("a/kuid 1 20/x.im", None),
            ("a/x.CDP", Some(("a/x.CDP", ""))),
            ("a/readme.txt", None),
        ] {
            assert_eq!(split_path(path, &folders), expected);
        }
        let everything = HashSet::from([""]);
        assert_eq!(split_path("b/x.im", &everything), Some(("", "b/x.im")));
    }
}
