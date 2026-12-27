//! The archives in `tests/archives` hold two made-up addons: `packed.cdp` and
//! the open folder `stuff/kuid 1 2`. These tests need 7-Zip, see
//! CONTRIBUTING.md.

use std::path::Path;

use tcm::addon::Addon;
use tcm::config::Config;
use tcm::error::Result;
use tcm::read::seven_zip::Entry;
use tcm::read::{Next, archive, find_sources};

/// Reads an archive, and returns one line for every addon or problem.
fn read(archive: &str) -> Vec<String> {
    let path = Path::new("tests/archives").join(archive);
    let mut lines = Vec::new();
    find_sources(&path, "").found[0].read(&|_| Next::Continue, &mut |_, found| {
        lines.push(describe(found));
        Next::Continue
    });
    lines
}

fn describe(found: Result<Addon>) -> String {
    let addon = match found {
        Ok(addon) => addon,
        Err(error) => return error.to_string(),
    };
    let title = Config::parse(&addon.config_text).title().to_string();
    let mut line = format!("{}, {title}", addon.folder_name);
    for file in &addon.files {
        let size = file.read().unwrap().len();
        line += &format!(", {} {size}", file.path);
    }
    line
}

const PACKED: &str = "kuid 3 4, Packed";
const OPEN: &str = "kuid 1 2, Open, body/x.txt 553";
const DAMAGED: &str = "The archive could not be read completely. 7-Zip says: ";

#[test]
fn all_types_give_the_same_addons() {
    for archive in ["sample.zip", "sample.7z", "sample.rar"] {
        let mut addons = read(archive);
        addons.sort();
        assert_eq!(addons, [OPEN, PACKED], "{archive}");
    }
}

#[test]
fn an_addon_without_a_folder_is_named_after_the_archive() {
    assert_eq!(read("no-folder.zip"), ["no-folder, Open, body/x.txt 553"]);
}

#[test]
fn a_password_is_reported() {
    let problem = "The archive is protected with a password.";
    assert_eq!(read("locked.zip"), [problem]);
}

#[test]
fn damage_does_not_hide_the_intact_addons() {
    let lines = read("damaged.zip");
    assert_eq!(lines[0], PACKED);
    assert_eq!(
        lines[1],
        "The file is damaged: it is in a broken part of the archive."
    );
    assert!(lines[2].starts_with(DAMAGED), "{}", lines[2]);
    assert_eq!(lines.len(), 3);
}

#[test]
fn a_cut_off_archive_is_reported() {
    let lines = read("cut-off.rar");
    assert!(lines.last().unwrap().starts_with(DAMAGED), "{lines:?}");
}

#[test]
fn single_addons_can_be_read_again() {
    for name in ["sample.zip", "sample.7z", "sample.rar"] {
        let path = Path::new("tests/archives").join(name);
        let mut places = Vec::new();
        find_sources(&path, "").found[0].read(&|_| Next::Continue, &mut |place, _| {
            // The way through text is how the library stores them.
            let lines = place.entries.iter().map(|entry| entry.to_line());
            let entries = lines.map(|line| Entry::from_line(&line).unwrap());
            places.push((place.in_archive.to_string(), entries.collect::<Vec<_>>()));
            Next::Continue
        });
        for (place, expected) in [("packed.cdp", PACKED), ("stuff/kuid 1 2", OPEN)] {
            let wanted = places.iter().filter(|(path, _)| path == place).cloned();
            let mut lines = Vec::new();
            archive::read_some(
                &path,
                wanted.collect(),
                &|_| Next::Continue,
                &mut |_, found| {
                    lines.push(describe(found));
                    Next::Continue
                },
            )
            .unwrap();
            assert_eq!(lines, [expected], "{name}");
        }
    }
}
