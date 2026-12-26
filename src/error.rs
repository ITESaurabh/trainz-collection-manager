//! Everything that can go wrong, and the text the user sees for it.

use std::fmt;
use std::io;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    Damaged(&'static str),
    TooLarge,
    UnsafeName(String),
    Io(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::Damaged(what) => write!(f, "The file is damaged: {what}."),
            Error::TooLarge => write!(
                f,
                "Refused: it claims to hold more data than a Trainz addon can have."
            ),
            Error::UnsafeName(name) => write!(
                f,
                "Refused: it contains the file name \"{name}\", which could end up outside the addon's own folder."
            ),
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
