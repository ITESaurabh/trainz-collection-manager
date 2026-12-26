//! Methods 7 and up: smaller files, slower to unpack. Two frequency trees give
//! the most common values the shortest codes.

use super::bits::BitReader;
use super::frequency_tree::FrequencyTree;
use super::output::Output;
use crate::error::{Error, Result};

/// The first tree holds the 256 plain bytes, the end mark, and 16 groups of
/// repeat lengths.
const VALUE_COUNT: usize = 0x111;
const END_MARK: usize = 0x110;
const FIRST_LENGTH_GROUP: usize = 0x100;

/// For each group: the shortest length in it, and how many extra bits follow
/// to pick one from the group.
const LENGTH_GROUPS: [(usize, u32); 16] = [
    (3, 0),
    (4, 0),
    (5, 0),
    (6, 0),
    (7, 0),
    (8, 1),
    (10, 1),
    (12, 2),
    (16, 2),
    (20, 3),
    (28, 3),
    (36, 4),
    (52, 4),
    (68, 5),
    (100, 5),
    (132, 7),
];

pub fn decompress(body: &[u8], window: u8, output: &mut Output) -> Result<()> {
    // A distance is a value from the second tree, followed by a few plain bits.
    let (distance_values, plain_bits) = match window {
        0 => (16, 4),
        1 => (64, 6),
        2 => (64, 8),
        _ => return Err(Error::Damaged("unknown window size")),
    };
    let mut bits = BitReader::new(body);
    let mut values = FrequencyTree::new(VALUE_COUNT);
    let mut distances = FrequencyTree::new(distance_values);

    loop {
        let value = values.read(&mut bits)?;
        match value {
            0..FIRST_LENGTH_GROUP => output.push(value as u8)?,
            FIRST_LENGTH_GROUP..END_MARK => {
                let (shortest, extra_bits) = LENGTH_GROUPS[value - FIRST_LENGTH_GROUP];
                let length = shortest + bits.number(extra_bits)?;
                let upper_part = distances.read(&mut bits)?;
                let distance = upper_part << plain_bits | bits.number(plain_bits)?;
                output.repeat(distance, length)?;
            }
            END_MARK => return Ok(()),
            _ => return Err(Error::Damaged("unknown code in a file inside it")),
        }
    }
}
