//! Everything the app knows about Trainz Railroad Simulator 2004.

use std::env;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use crate::error::{Error, Result};

const PROGRAM: &str = "TRS2004.exe";

#[derive(Clone, Debug, PartialEq)]
pub struct Trs2004 {
    pub folder: PathBuf,
}

impl Trs2004 {
    pub fn open(folder: &Path) -> Result<Trs2004> {
        let game = Trs2004 {
            folder: folder.to_path_buf(),
        };
        if folder.join(PROGRAM).is_file() && folder.join("World").is_dir() {
            Ok(game)
        } else {
            Err(Error::NotAGame(folder.to_path_buf()))
        }
    }

    /// Looks in the usual places, on all drives and in Wine.
    pub fn find_all() -> Vec<Trs2004> {
        let mut roots: Vec<PathBuf> = ('C'..='Z')
            .map(|drive| format!("{drive}:\\").into())
            .collect();
        if let Some(home) = std::env::home_dir() {
            roots.push(home.join(".wine/drive_c"));
            roots.push(home.join("Games"));
            roots.push(home);
        }
        const PLACES: [&[&str]; 7] = [
            &[],
            &["Games"],
            &["Auran"],
            &["Program Files"],
            &["Program Files", "Auran"],
            &["Program Files (x86)"],
            &["Program Files (x86)", "Auran"],
        ];
        let folders = roots.iter().flat_map(|root| {
            PLACES.map(|place| {
                let folder = place
                    .iter()
                    .fold(root.clone(), |path, part| path.join(part));
                folder.join("TRS2004")
            })
        });
        folders
            .filter_map(|folder| Trs2004::open(&folder).ok())
            .collect()
    }

    /// Where the game looks for addons.
    pub fn downloads(&self) -> PathBuf {
        self.folder
            .join("World")
            .join("dispatcher")
            .join("downloads")
    }

    /// In Program Files, only administrators may change files. This gives the
    /// user the same right in the game's folder, so Windows asks only once.
    pub fn allow_changes(&self) -> Result<()> {
        let protected = || Error::GameProtected(self.folder.clone());
        let variable = |name| env::var(name).map_err(|_| protected());
        let account = format!("{}\\{}", variable("USERDOMAIN")?, variable("USERNAME")?);
        // The full path, so that nothing else with this name gets the rights.
        let icacls = Path::new(&variable("SystemRoot")?).join(r"System32\icacls.exe");
        let status = runas::Command::new(icacls)
            .arg(&self.folder)
            .arg("/grant")
            // Change and delete, also in all folders inside.
            .arg(format!("{account}:(OI)(CI)M"))
            .show(false)
            .status()?;
        if status.success() {
            Ok(())
        } else {
            Err(protected())
        }
    }

    /// Any program from the game's folder counts, because its other tools
    /// change the same files.
    pub fn is_running(&self) -> Result<bool> {
        let mut system = System::new().map_err(|_| Error::ProgramsUnknown)?;
        let details = ProcessRefreshKind::nothing()
            .with_exe(UpdateKind::Always)
            .with_cmd(UpdateKind::Always);
        system.refresh_processes_specifics(ProcessesToUpdate::All, true, details);
        let found = system.processes().values().any(|process| {
            if let Some(program) = process.exe()
                && program.starts_with(&self.folder)
            {
                return true;
            }
            // In Wine the program is Wine itself, with the game as an argument.
            !cfg!(windows)
                && process.cmd().iter().any(|argument| {
                    let argument = argument.to_string_lossy().to_lowercase();
                    argument.ends_with("trs2004.exe") || argument.ends_with("trainz.exe")
                })
        });
        Ok(found)
    }

    /// The game keeps a list of its items, and only looks for new ones when
    /// that list is gone. It makes a new one by itself.
    pub fn look_for_new_items(&self) -> Result<()> {
        let list = self
            .folder
            .join("Cache")
            .join("world_cache_dispatcher.chump");
        let local = env::var_os("LOCALAPPDATA");
        let hidden = local.map(|local| hidden_copy(Path::new(&local), &list));
        for list in [Some(list), hidden].into_iter().flatten() {
            if let Err(error) = fs::remove_file(&list)
                && error.kind() != io::ErrorKind::NotFound
            {
                return Err(error.into());
            }
        }
        Ok(())
    }

    /// `command` is what the user entered, for example to use Wine.
    pub fn start(&self, command: &str) -> Result<()> {
        let mut process = if command.trim().is_empty() {
            Command::new(self.folder.join(PROGRAM))
        } else {
            let mut shell = Command::new("sh");
            shell.arg("-c").arg(command);
            shell
        };
        process.current_dir(&self.folder).spawn()?;
        Ok(())
    }
}

/// Where Windows puts a file that an old game may not write in Program Files.
/// The game reads this copy before the real one.
fn hidden_copy(local: &Path, file: &Path) -> PathBuf {
    let without_drive: PathBuf = file
        .components()
        .filter(|part| !matches!(part, Component::Prefix(_) | Component::RootDir))
        .collect();
    local.join("VirtualStore").join(without_drive)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn the_hidden_copy_has_no_drive() {
        let file = Path::new(r"C:\Program Files\TRS2004\Cache\x.chump");
        assert_eq!(
            hidden_copy(Path::new(r"C:\Local"), file),
            Path::new(r"C:\Local\VirtualStore\Program Files\TRS2004\Cache\x.chump")
        );
    }
}
