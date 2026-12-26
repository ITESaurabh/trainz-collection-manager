//! Everything the app knows about Trainz Railroad Simulator 2004.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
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

    /// Windows may silently redirect what an old game writes in this folder.
    pub fn is_in_program_files(&self) -> bool {
        let folder = self.folder.to_string_lossy().to_lowercase();
        folder.contains("program files")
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

    /// The game only looks for new items when its list of them is gone.
    pub fn look_for_new_items(&self) -> Result<()> {
        let list = self
            .folder
            .join("Cache")
            .join("world_cache_dispatcher.chump");
        match fs::remove_file(&list) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error.into()),
            _ => {}
        }
        let settings = self.folder.join("Settings").join("caching.txt");
        if settings.exists() {
            let text = crate::text::for_display(&fs::read(&settings)?);
            fs::write(&settings, switch_off_list(&text))?;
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

/// Sets `world_cache_Dispatcher` to 0 and leaves the other lines as they are.
fn switch_off_list(settings: &str) -> String {
    let change = |line: &str| {
        let is_it = line
            .trim_start()
            .to_lowercase()
            .starts_with("world_cache_dispatcher");
        match line.rfind('1') {
            Some(at) if is_it => format!("{}0{}", &line[..at], &line[at + 1..]),
            _ => line.to_string(),
        }
    };
    settings.split_inclusive('\n').map(change).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_setting_changes() {
        let before = "world_cache_USA 1\r\nworld_cache_Dispatcher 1\r\ncache_trains 1";
        let after = "world_cache_USA 1\r\nworld_cache_Dispatcher 0\r\ncache_trains 1";
        assert_eq!(switch_off_list(before), after);
        assert_eq!(switch_off_list(after), after);
    }
}
