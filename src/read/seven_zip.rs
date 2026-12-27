//! Runs 7-Zip, which opens the archives. It stays a separate program, because
//! its RAR code has a licence condition that does not fit the GPL.

use std::fs;
use std::io::{self, Read};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread::{self, JoinHandle};

use crate::error::{Error, Result};

/// Without this, Windows opens an empty black window for every archive. The
/// number is from Microsoft's list of "process creation flags".
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// One file in an archive.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// Its place in the list of files.
    pub position: usize,
    /// Always with "/" between the parts.
    pub path: String,
    pub size: u64,
    checksum: Option<u32>,
}

/// The library keeps entries as lines of text, because listing a large archive
/// again takes several seconds.
impl Entry {
    pub fn to_line(&self) -> String {
        let checksum = self.checksum.map_or("-".to_string(), |sum| sum.to_string());
        format!("{} {} {checksum} {}", self.position, self.size, self.path)
    }

    pub fn from_line(line: &str) -> Option<Entry> {
        let mut parts = line.splitn(4, ' ');
        Some(Entry {
            position: parts.next()?.parse().ok()?,
            size: parts.next()?.parse().ok()?,
            checksum: parts.next()?.parse().ok(),
            path: parts.next()?.to_string(),
        })
    }
}

/// Lists the files in the order in which `Stream` delivers them.
pub fn list(archive: &Path) -> Result<Vec<Entry>> {
    let output = start(&["l", "-slt", "-ba", "-sccUTF-8"], archive)?.wait_with_output()?;
    let entries = parse_listing(&String::from_utf8_lossy(&output.stdout))?;
    // An archive that is cut off can still have readable files at the start.
    // `Stream::finish` reports the damage in that case.
    if entries.is_empty() && !output.status.success() {
        return Err(archive_error(&output.stderr));
    }
    Ok(entries)
}

/// The contents of all files in an archive, one after the other. 7-Zip sends
/// them as one long stream, so each file has to be read or skipped in turn.
pub struct Stream {
    process: Child,
    output: ChildStdout,
    messages: JoinHandle<Vec<u8>>,
    /// The file with the names of the wanted entries.
    list: Option<PathBuf>,
}

impl Stream {
    pub fn open(archive: &Path) -> Result<Stream> {
        Stream::start(&[], archive, None)
    }

    /// Delivers only these entries.
    pub fn open_some(archive: &Path, entries: &[Entry]) -> Result<Stream> {
        // In a file, because a command line has a limited length.
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let name = format!("tcm-{}-{number}.txt", std::process::id());
        let list = std::env::temp_dir().join(name);
        let paths: Vec<&str> = entries.iter().map(|entry| entry.path.as_str()).collect();
        fs::write(&list, paths.join("\n"))?;
        let include = format!("-i@{}", list.display());
        Stream::start(&["-spd", "-scsUTF-8", &include], archive, Some(list))
    }

    fn start(arguments: &[&str], archive: &Path, list: Option<PathBuf>) -> Result<Stream> {
        let arguments = [&["e", "-so", "-bd"], arguments].concat();
        let mut process = start(&arguments, archive)?;
        let output = process.stdout.take().expect("stdout is piped");
        let mut errors = process.stderr.take().expect("stderr is piped");
        // Read in the background: 7-Zip stops and waits if nobody takes its
        // messages.
        let messages = thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = errors.read_to_end(&mut bytes);
            bytes
        });
        Ok(Stream {
            process,
            output,
            messages,
            list,
        })
    }

    /// Returns `None` if the file is damaged.
    pub fn read(&mut self, entry: &Entry) -> io::Result<Option<Vec<u8>>> {
        let mut bytes = Vec::new();
        self.output
            .by_ref()
            .take(entry.size)
            .read_to_end(&mut bytes)?;
        let intact = bytes.len() as u64 == entry.size
            && entry
                .checksum
                .is_none_or(|checksum| checksum == crc32fast::hash(&bytes));
        Ok(intact.then_some(bytes))
    }

    pub fn skip(&mut self, entry: &Entry) -> io::Result<()> {
        io::copy(&mut self.output.by_ref().take(entry.size), &mut io::sink())?;
        Ok(())
    }

    /// Gives up before the end.
    pub fn stop(mut self) -> Result<()> {
        self.process.kill()?;
        let _ = self.finish();
        Ok(())
    }

    /// Reports what 7-Zip had to complain about.
    pub fn finish(mut self) -> Result<()> {
        drop(self.output);
        let messages = self.messages.join().unwrap_or_default();
        if let Some(list) = self.list {
            let _ = fs::remove_file(list);
        }
        if self.process.wait()?.success() {
            Ok(())
        } else {
            Err(archive_error(&messages))
        }
    }
}

fn start(arguments: &[&str], archive: &Path) -> Result<Child> {
    for program in programs() {
        let mut command = Command::new(program);
        #[cfg(windows)]
        command.creation_flags(CREATE_NO_WINDOW);
        let result = command
            .args(arguments)
            // Any password will do. Without one, 7-Zip asks and waits.
            .arg("-pnone")
            .arg("--")
            .arg(archive)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn();
        match result {
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            result => return Ok(result?),
        }
    }
    Err(Error::SevenZipMissing)
}

/// Where 7-Zip can be, best place first. "7z.exe" is the name on Windows,
/// "7zz" on Linux and Mac. A name without a folder is looked up by the system.
fn programs() -> Vec<PathBuf> {
    let mut folders = Vec::new();
    if let Ok(app) = std::env::current_exe() {
        folders.push(app.with_file_name("7-zip"));
    }
    if cfg!(debug_assertions) {
        // During development the app runs from `target`, not from here.
        folders.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("7-zip"));
    }
    folders.push(PathBuf::from(r"C:\Program Files\7-Zip"));

    let mut programs = Vec::new();
    for folder in folders {
        programs.push(folder.join("7z.exe"));
        programs.push(folder.join("7zz"));
    }
    programs.push(PathBuf::from("7zz"));
    programs.push(PathBuf::from("7z"));
    programs
}

/// 7-Zip prints a block of "Name = value" lines per file, with an empty line
/// after each block.
fn parse_listing(listing: &str) -> Result<Vec<Entry>> {
    let mut entries = Vec::new();
    for block in listing.replace("\r\n", "\n").split("\n\n") {
        let field = |name: &str| {
            block
                .lines()
                .find_map(|line| line.strip_prefix(name)?.strip_prefix(" = "))
        };
        let Some(path) = field("Path") else { continue };
        // Depending on the archive type, only one of the two is there.
        let attributes = field("Attributes").unwrap_or_default();
        if field("Folder") == Some("+") || attributes.contains('D') {
            continue;
        }
        if field("Encrypted") == Some("+") {
            return Err(Error::PasswordNeeded);
        }
        let size = field("Size").and_then(|size| size.parse().ok());
        entries.push(Entry {
            position: entries.len(),
            path: path.replace('\\', "/"),
            size: size.ok_or(Error::Damaged("the size of a file in it is unknown"))?,
            checksum: field("CRC").and_then(|crc| u32::from_str_radix(crc, 16).ok()),
        });
    }
    Ok(entries)
}

/// Keeps the first line that says what is wrong.
fn archive_error(messages: &[u8]) -> Error {
    let messages = String::from_utf8_lossy(messages);
    let message = messages
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && *line != "ERRORS:")
        .unwrap_or("no reason given");
    Error::Archive(message.to_string())
}
