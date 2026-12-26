//! Known replacements for parts that nobody has any more.
//!
//! TRS2004 does not show a train when its cab, sound, horn or engine specs are
//! missing. `repairs.txt` in `_tcm-data` lists what to use instead, one repair
//! per line. The addon files stay as they are, only the installed copy changes:
//!
//! ```text
//! 1234:5 | hornsound | <kuid:1234:6> | <kuid:1234:7>
//! ```
//!
//! That is: the item, the setting in its config.txt, the missing part, and the
//! part to use.

use std::collections::HashMap;
use std::path::Path;

use crate::error::Result;
use crate::id::{ItemId, VersionId};
use crate::library::item::{Item, Purpose};
use crate::parts::{Catalogue, Found};

#[derive(Clone, Debug, PartialEq)]
pub struct Repair {
    pub setting: String,
    pub missing: ItemId,
    pub replacement: VersionId,
}

#[derive(Default)]
pub struct Repairs(HashMap<ItemId, Vec<Repair>>);

impl Repairs {
    /// A collection without the file has no repairs.
    pub fn read(path: &Path) -> Result<Repairs> {
        if !path.exists() {
            return Ok(Repairs::default());
        }
        Ok(Repairs::parse(&std::fs::read_to_string(path)?))
    }

    fn parse(text: &str) -> Repairs {
        let mut repairs: HashMap<ItemId, Vec<Repair>> = HashMap::new();
        for line in text.lines().filter(|line| !line.starts_with('#')) {
            let fields: Vec<&str> = line.split('|').map(str::trim).collect();
            let [item, setting, missing, replacement] = fields[..] else {
                continue;
            };
            let (Some(item), Some(missing), Some(replacement)) = (
                ItemId::parse(item),
                VersionId::parse(missing),
                VersionId::parse(replacement),
            ) else {
                continue;
            };
            repairs.entry(item).or_default().push(Repair {
                setting: setting.to_lowercase(),
                missing: missing.id,
                replacement,
            });
        }
        Repairs(repairs)
    }

    /// The repairs an item still needs: it has the fault, the part is really
    /// missing, and the replacement is there.
    pub fn needed(&self, item: &Item, catalogue: &Catalogue) -> Vec<Repair> {
        let known = self.0.get(&item.id.id).into_iter().flatten();
        known
            .filter(|repair| item.needs.iter().any(|need| need.id == repair.missing))
            .filter(|repair| catalogue.find(repair.missing) == Found::Nowhere)
            .filter(|repair| catalogue.find(repair.replacement.id) != Found::Nowhere)
            .cloned()
            .collect()
    }

    /// The repairs that were already made in the addon file itself.
    pub fn already_made(&self, item: &Item) -> Vec<Repair> {
        let known = self.0.get(&item.id.id).into_iter().flatten();
        known
            .filter(|repair| {
                let uses = |id| item.needs.iter().any(|need| need.id == id);
                uses(repair.replacement.id) && !uses(repair.missing)
            })
            .cloned()
            .collect()
    }
}

impl Repair {
    pub fn purpose(&self) -> Purpose {
        Purpose::of_setting(&self.setting)
    }
}

/// Changes the ids in a config.txt. Everything else keeps its exact bytes,
/// because the text can be in any alphabet.
pub fn apply(config_text: &[u8], repairs: &[Repair]) -> Vec<u8> {
    let lines = config_text.split_inclusive(|&byte| byte == b'\n');
    let mut result = Vec::with_capacity(config_text.len());
    for line in lines {
        let repair = repairs
            .iter()
            .find(|repair| is_line_of(line, &repair.setting));
        let start = line.iter().position(|&byte| byte == b'<');
        let end = line.iter().position(|&byte| byte == b'>');
        if let (Some(repair), Some(start), Some(end)) = (repair, start, end)
            && start < end
        {
            result.extend(&line[..start]);
            result.extend(repair.replacement.to_string().as_bytes());
            result.extend(&line[end + 1..]);
        } else {
            result.extend(line);
        }
    }
    result
}

fn is_line_of(line: &[u8], setting: &str) -> bool {
    let line = line.trim_ascii_start();
    let Some((name, rest)) = line.split_at_checked(setting.len()) else {
        return false;
    };
    let ends_here = rest.first().is_some_and(u8::is_ascii_whitespace);
    name.eq_ignore_ascii_case(setting.as_bytes()) && ends_here
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_faulty_line_changes() {
        let repairs = Repairs::parse(
            "# comment\n1:2 | HornSound | <kuid:1:6> | <kuid2:1:7:3>\nnonsense | x\n",
        );
        let list = &repairs.0[&ItemId { user: 1, number: 2 }];
        let config = b"name \"\xFF <x>\"\r\nhornsound\t<KUID:1:6>\r\nhornsound-2 <kuid:1:6>\r\n";
        let expected =
            b"name \"\xFF <x>\"\r\nhornsound\t<kuid2:1:7:3>\r\nhornsound-2 <kuid:1:6>\r\n";
        assert_eq!(apply(config, list), expected);
    }
}
