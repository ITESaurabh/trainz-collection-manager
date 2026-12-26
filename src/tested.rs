//! Which items are known to work in the game. The app cannot find that out by
//! itself, so it reads `tested.txt` in `_tcm-data`, if there is one:
//!
//! ```text
//! 1234:5 | 0 | works
//! 1234:6 | 2 | left out | Crashes the game
//! ```
//!
//! That is: the item, its version, the result, and a remark. Items that are
//! "left out" are not shown, but still used when another item needs them.

use std::collections::HashMap;
use std::path::Path;

use crate::error::Result;
use crate::id::{ItemId, VersionId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Works,
    LeftOut,
}

#[derive(Default)]
pub struct Tested(HashMap<VersionId, Outcome>);

impl Tested {
    pub fn read(path: &Path) -> Result<Tested> {
        if !path.exists() {
            return Ok(Tested::default());
        }
        Ok(Tested::parse(&std::fs::read_to_string(path)?))
    }

    fn parse(text: &str) -> Tested {
        let mut results = HashMap::new();
        for line in text.lines().filter(|line| !line.starts_with('#')) {
            let fields: Vec<&str> = line.split('|').map(str::trim).collect();
            let [id, version, outcome, ..] = fields[..] else {
                continue;
            };
            let outcome = match outcome {
                "works" => Outcome::Works,
                "left out" => Outcome::LeftOut,
                _ => continue,
            };
            if let (Some(id), Ok(version)) = (ItemId::parse(id), version.parse()) {
                results.insert(VersionId { id, version }, outcome);
            }
        }
        Tested(results)
    }

    pub fn of(&self, id: VersionId) -> Option<Outcome> {
        self.0.get(&id).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn results_are_read() {
        let tested = Tested::parse("# x\n1:2 | 0 | works\n1:3 | 4 | left out | why\n1:4 | 0\n");
        let outcome = |text| tested.of(VersionId::parse(text).unwrap());
        assert_eq!(outcome("<kuid:1:2>"), Some(Outcome::Works));
        assert_eq!(outcome("<kuid2:1:3:4>"), Some(Outcome::LeftOut));
        assert_eq!(outcome("<kuid:1:3>"), None);
        assert_eq!(outcome("<kuid:1:4>"), None);
    }
}
