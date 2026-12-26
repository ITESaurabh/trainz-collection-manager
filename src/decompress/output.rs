//! Collects the unpacked bytes and refuses anything that does not fit.

use crate::error::{Error, Result};

pub struct Output {
    bytes: Vec<u8>,
    expected_size: usize,
}

impl Output {
    pub fn new(expected_size: usize) -> Output {
        Output {
            bytes: Vec::with_capacity(expected_size),
            expected_size,
        }
    }

    pub fn is_full(&self) -> bool {
        self.bytes.len() >= self.expected_size
    }

    pub fn push(&mut self, byte: u8) -> Result<()> {
        self.push_all(&[byte])
    }

    pub fn push_all(&mut self, bytes: &[u8]) -> Result<()> {
        self.check_room(bytes.len())?;
        self.bytes.extend_from_slice(bytes);
        Ok(())
    }

    /// Repeats `length` bytes, starting `distance` bytes back.
    pub fn repeat(&mut self, distance: usize, length: usize) -> Result<()> {
        self.check_room(length)?;
        if distance == 0 || distance > self.bytes.len() {
            return Err(Error::Damaged("a repeat points outside the data"));
        }
        // One byte at a time, because a repeat may include bytes that it has
        // just written itself.
        let start = self.bytes.len() - distance;
        for position in start..start + length {
            self.bytes.push(self.bytes[position]);
        }
        Ok(())
    }

    pub fn finish(self) -> Result<Vec<u8>> {
        if self.is_full() {
            Ok(self.bytes)
        } else {
            Err(Error::Damaged("a file inside it is shorter than stated"))
        }
    }

    fn check_room(&self, length: usize) -> Result<()> {
        if self.bytes.len() + length > self.expected_size {
            return Err(Error::Damaged("a file inside it is longer than stated"));
        }
        Ok(())
    }
}
