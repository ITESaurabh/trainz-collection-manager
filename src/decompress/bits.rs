//! Reads single bits, lowest bit of each byte first.

use crate::error::{Error, Result};

pub struct BitReader<'a> {
    data: &'a [u8],
    position: usize,
}

impl<'a> BitReader<'a> {
    pub fn new(data: &'a [u8]) -> BitReader<'a> {
        BitReader { data, position: 0 }
    }

    pub fn bit(&mut self) -> Result<usize> {
        let Some(byte) = self.data.get(self.position / 8) else {
            return Err(Error::Damaged("a file inside it ends too early"));
        };
        let bit = byte >> (self.position % 8) & 1;
        self.position += 1;
        Ok(bit as usize)
    }

    pub fn number(&mut self, bit_count: u32) -> Result<usize> {
        let mut number = 0;
        for place in 0..bit_count {
            number |= self.bit()? << place;
        }
        Ok(number)
    }
}
