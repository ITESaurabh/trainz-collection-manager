//! Unpacks the files inside a .cdp.
//!
//! There is no public description of this format. The code follows what the
//! game's own acsCompDll.dll does.
//!
//! A compressed file starts with its unpacked size (4 bytes) and one byte that
//! holds the method in the lower half and the window size in the upper half.
//! All methods work the same way: the data is a mix of plain bytes and
//! "repeat LENGTH bytes from DISTANCE bytes ago".

mod bits;
mod fast;
mod frequency_tree;
mod output;
mod small;

use crate::addon::MAX_SIZE;
use crate::error::{Error, Result};
use output::Output;

const HEADER_SIZE: usize = 5;

/// The best the format can do is 259 bytes from 13 bits, a factor of 160. A
/// file that claims more than that is lying about its size.
const BEST_FACTOR: usize = 160;

/// The size stated in the header, without unpacking anything.
pub fn unpacked_size(data: &[u8]) -> u64 {
    match data.first_chunk() {
        Some(size) if data.len() >= HEADER_SIZE => u32::from_le_bytes(*size).into(),
        _ => 0,
    }
}

pub fn decompress(data: &[u8]) -> Result<Vec<u8>> {
    // Empty files are stored without a full header.
    if data.len() < HEADER_SIZE {
        return Ok(Vec::new());
    }
    let (header, body) = data.split_at(HEADER_SIZE);
    let size = u32::from_le_bytes([header[0], header[1], header[2], header[3]]) as usize;
    let method = header[4] & 0x0F;
    let window = (header[4] >> 4) & 0x03;

    if size as u64 > MAX_SIZE || size > data.len() * BEST_FACTOR {
        return Err(Error::TooLarge);
    }
    let mut output = Output::new(size);
    match method {
        0 => output.push_all(body)?,
        1..=6 => fast::decompress(body, window, &mut output)?,
        _ => small::decompress(body, window, &mut output)?,
    }
    output.finish()
}
