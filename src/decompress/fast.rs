//! Methods 1 to 6: quick to unpack, used for small files. Single bits say what
//! comes next, everything else is whole bytes.

use super::output::Output;
use crate::error::{Error, Result};

/// Repeats are at least this long, so the format stores the length minus 3.
const SHORTEST_REPEAT: usize = 3;

pub fn decompress(body: &[u8], window: u8, output: &mut Output) -> Result<()> {
    // How many of the 16 bits of a repeat are its distance. Window 0 stores
    // distance and length apart from each other instead.
    let distance_bits = match window {
        0 => None,
        1 => Some(12),
        2 => Some(14),
        _ => return Err(Error::Damaged("unknown window size")),
    };
    let mut input = Input::new(body);

    while !output.is_full() {
        if input.flag()? == 0 {
            if distance_bits.is_none() || input.flag()? == 0 {
                output.push(input.byte()?)?;
            } else {
                let length = input.byte()? as usize + SHORTEST_REPEAT;
                output.push_all(input.bytes(length)?)?;
            }
            continue;
        }

        let (distance, short_length, longest_short) = match distance_bits {
            None => {
                let length = input.flag()? | input.flag()? << 1 | input.flag()? << 2;
                (None, length as usize, 7)
            }
            Some(bits) => {
                let pair = u16::from_le_bytes([input.byte()?, input.byte()?]) as usize;
                (
                    Some(pair & ((1 << bits) - 1)),
                    pair >> bits,
                    (1 << (16 - bits)) - 1,
                )
            }
        };
        // The highest short length means: the real one is in the next byte.
        let length = if short_length == longest_short {
            input.byte()? as usize
        } else {
            short_length
        };
        let distance = match distance {
            Some(distance) => distance,
            None => input.byte()? as usize,
        };
        output.repeat(distance, length + SHORTEST_REPEAT)?;
    }
    Ok(())
}

struct Input<'a> {
    rest: &'a [u8],
    flags: u32,
    flags_left: u32,
}

impl<'a> Input<'a> {
    fn new(rest: &'a [u8]) -> Input<'a> {
        Input {
            rest,
            flags: 0,
            flags_left: 0,
        }
    }

    fn bytes(&mut self, count: usize) -> Result<&'a [u8]> {
        if count > self.rest.len() {
            return Err(Error::Damaged("a file inside it ends too early"));
        }
        let (bytes, rest) = self.rest.split_at(count);
        self.rest = rest;
        Ok(bytes)
    }

    fn byte(&mut self) -> Result<u8> {
        Ok(self.bytes(1)?[0])
    }

    /// Flags come in groups of 32, stored between the other bytes at the
    /// point where the first of them is needed.
    fn flag(&mut self) -> Result<u32> {
        if self.flags_left == 0 {
            let group = self.bytes(4)?;
            self.flags = u32::from_le_bytes([group[0], group[1], group[2], group[3]]);
            self.flags_left = 32;
        }
        let flag = self.flags & 1;
        self.flags >>= 1;
        self.flags_left -= 1;
        Ok(flag)
    }
}
