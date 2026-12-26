//! Everything that can go wrong, and the text the user sees for it.

use std::fmt;
use std::io;
use std::path::PathBuf;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    NotACdp,
    CutOff {
        expected: usize,
        found: usize,
    },
    Damaged(&'static str),
    TooLarge,
    UnsafeName(String),
    AlreadyThere(PathBuf),
    SevenZipMissing,
    PasswordNeeded,
    /// Holds the message from 7-Zip.
    Archive(String),
    NotWritable(PathBuf),
    InUse,
    NewerData,
    CollectionMissing(PathBuf),
    BadListName,
    NotAGame(PathBuf),
    GameRunning,
    GameProtected(PathBuf),
    ProgramsUnknown,
    NoRoom {
        needed: u64,
        free: u64,
    },
    NotInSource,
    Cancelled,
    /// Holds what is wrong with a settings file or the installed list.
    BadFile(PathBuf, String),
    /// Holds the message from SQLite.
    Database(String),
    Io(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::NotACdp => write!(f, "This is not a Trainz addon file."),
            Error::CutOff { expected, found } => write!(
                f,
                "The file is cut off: it should be {expected} bytes long, but only {found} are there."
            ),
            Error::Damaged(what) => write!(f, "The file is damaged: {what}."),
            Error::TooLarge => write!(
                f,
                "Refused: it claims to hold more data than a Trainz addon can have."
            ),
            Error::UnsafeName(name) => write!(
                f,
                "Refused: it contains the file name \"{name}\", which could end up outside the addon's own folder."
            ),
            Error::AlreadyThere(path) => write!(f, "{} already exists.", path.display()),
            Error::SevenZipMissing => {
                write!(f, "7-Zip is needed to open archives, but it was not found.")
            }
            Error::PasswordNeeded => write!(f, "The archive is protected with a password."),
            Error::Archive(message) => {
                write!(
                    f,
                    "The archive could not be read completely. 7-Zip says: {message}"
                )
            }
            Error::NotWritable(folder) => write!(
                f,
                "Nothing can be saved in {}. Copy the collection to a drive you can write to.",
                folder.display()
            ),
            Error::InUse => write!(
                f,
                "This collection is open in another window or on another computer. You can browse it, but not change anything."
            ),
            Error::NewerData => write!(
                f,
                "This collection was opened with a newer version of the app. You can browse it, but not change anything."
            ),
            Error::CollectionMissing(folder) => write!(f, "{} is not there.", folder.display()),
            Error::BadListName => write!(
                f,
                "A list needs a name that can be a file name, without / \\ : * ? \" < > |"
            ),
            Error::NotAGame(folder) => write!(f, "TRS2004 is not in {}.", folder.display()),
            Error::GameRunning => write!(f, "TRS2004 is running. Close it first."),
            Error::GameProtected(folder) => write!(
                f,
                "Windows does not allow changes in {}. Move the game to another folder, such as C:\\Games.",
                folder.display()
            ),
            Error::ProgramsUnknown => write!(
                f,
                "The app cannot find out whether TRS2004 is running, so it will not change anything."
            ),
            Error::NoRoom { needed, free } => write!(
                f,
                "There is not enough room on the disk: {} MB needed, {} MB free.",
                needed / 1_000_000,
                free / 1_000_000
            ),
            Error::NotInSource => write!(
                f,
                "An addon file has changed since it was scanned. Scan the collection again."
            ),
            Error::Cancelled => write!(f, "Cancelled."),
            Error::BadFile(path, reason) => {
                write!(f, "{} cannot be read: {reason}", path.display())
            }
            Error::Database(message) => {
                write!(f, "The library could not be read or saved: {message}")
            }
            Error::Io(error) => write!(f, "{error}"),
        }
    }
}

/// Lets `?` turn a failed file operation into our own error.
impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Error::Io(error)
    }
}
