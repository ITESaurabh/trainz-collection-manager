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
