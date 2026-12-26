//! The structure inside a .cdp file: a tree of named values, which Auran
//! called "tags".
//!
//! One tag is: length of what follows (4 bytes), length of the name (1 byte),
//! the name with a zero at the end, the type (1 byte), and the data. All
//! numbers are little-endian.

use crate::error::{Error, Result};

/// Real addons need fewer than 10 levels. Without a limit, a harmful file could
/// nest so many that the app runs out of stack and closes.
const MAX_DEPTH: usize = 50;

/// Names and texts stay bytes here, because config.txt needs them unchanged.
pub struct Tag<'a> {
    pub name: &'a [u8],
    pub value: Value<'a>,
}

pub enum Value<'a> {
    Group(Vec<Tag<'a>>),
    Integers(Vec<i32>),
    Decimals(Vec<f32>),
    Text(&'a [u8]),
    Binary(&'a [u8]),
    Id(i32, i32),
    /// A name without a value.
    Nothing,
}

pub fn read_tags(data: &[u8]) -> Result<Vec<Tag<'_>>> {
    read_level(data, 0)
}

fn read_level(mut data: &[u8], depth: usize) -> Result<Vec<Tag<'_>>> {
    if depth > MAX_DEPTH {
        return Err(Error::Damaged("it has too many levels"));
    }
    let mut tags = Vec::new();
    while !data.is_empty() {
        let (tag, rest) = split_first_tag(data).ok_or(Error::Damaged("a length is wrong"))?;
        data = rest;
        tags.push(read_tag(tag, depth)?);
    }
    Ok(tags)
}

/// Cuts off the first tag and returns it without its length, and what is left.
fn split_first_tag(data: &[u8]) -> Option<(&[u8], &[u8])> {
    let (length, rest) = data.split_first_chunk::<4>()?;
    rest.split_at_checked(u32::from_le_bytes(*length) as usize)
}

fn read_tag(tag: &[u8], depth: usize) -> Result<Tag<'_>> {
    let (name, kind, data) = split_name(tag).ok_or(Error::Damaged("a name is cut off"))?;
    let value = match (kind, data.len()) {
        (0, _) => Value::Group(read_level(data, depth + 1)?),
        (1, _) => Value::Integers(numbers(data, i32::from_le_bytes)),
        (2, _) => Value::Decimals(numbers(data, f32::from_le_bytes)),
        (3, _) => Value::Text(data),
        (4, _) => Value::Binary(data),
        (13, 8) => {
            let parts = numbers(data, i32::from_le_bytes);
            Value::Id(parts[0], parts[1])
        }
        _ => Value::Nothing,
    };
    Ok(Tag { name, value })
}

fn split_name(tag: &[u8]) -> Option<(&[u8], u8, &[u8])> {
    let (&name_length, rest) = tag.split_first()?;
    let (name, rest) = rest.split_at_checked(name_length as usize)?;
    let (_zero, name) = name.split_last()?;
    let (&kind, data) = rest.split_first()?;
    Some((name, kind, data))
}

fn numbers<T>(data: &[u8], convert: fn([u8; 4]) -> T) -> Vec<T> {
    let (parts, _incomplete) = data.as_chunks::<4>();
    parts.iter().map(|&part| convert(part)).collect()
}
