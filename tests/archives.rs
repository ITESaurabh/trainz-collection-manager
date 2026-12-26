//! The archives in `tests/archives` hold two made-up addons: `packed.cdp` and
//! the open folder `stuff/kuid 1 2`. These tests need 7-Zip, see README.md.

use std::path::Path;

use tcm::config::Config;
use tcm::read::for_each_addon;

/// Reads an archive, and returns one line for every addon or problem.
fn read(archive: &str) -> Vec<String> {
    let path = Path::new("tests/archives").join(archive);
    let mut lines = Vec::new();
    for_each_addon(&path, &mut |_, found| {
        lines.push(match found {
            Ok(addon) => {
                let title = Config::parse(&addon.config_text).title().to_string();
                let mut line = format!("{}, {title}", addon.folder_name);
                for file in &addon.files {
                    let size = file.read().unwrap().len();
                    line += &format!(", {} {size}", file.path);
                }
                line
            }
            Err(error) => error.to_string(),
        });
    });
    lines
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
