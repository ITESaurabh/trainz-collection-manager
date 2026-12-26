//! The number that identifies an item in every Trainz game, such as
//! `<kuid:1234:5>`, or `<kuid2:1234:5:6>` for its sixth new version.

use std::fmt;

use serde::{Deserialize, Serialize};

// In saved files, ids are texts such as "1234:5" and "<kuid2:1234:5:6>".

/// An id without its version. Items refer to each other like this, because
/// any version will do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub struct ItemId {
    pub user: i32,
    pub number: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub struct VersionId {
    pub id: ItemId,
    pub version: u8,
}

impl ItemId {
    /// Reads "1234:5".
    pub fn parse(text: &str) -> Option<ItemId> {
        let (user, number) = text.trim().split_once(':')?;
        Some(ItemId {
            user: user.parse().ok()?,
            number: number.parse().ok()?,
        })
    }
}

impl VersionId {
    /// Reads "<kuid2:1234:5:6>" and also "kuid2 1234 5 6", the form used for
    /// folder names.
    pub fn parse(text: &str) -> Option<VersionId> {
        let text = text.trim().trim_matches(['<', '>', '"']).to_lowercase();
        let numbers = text.strip_prefix("kuid2").or(text.strip_prefix("kuid"))?;
        let mut numbers = numbers.split([':', ' ']).filter(|part| !part.is_empty());
        let user = numbers.next()?.parse().ok()?;
        let number = numbers.next()?.parse().ok()?;
        let version = numbers
            .next()
            .map_or(Some(0), |version| version.parse().ok())?;
        Some(VersionId {
            id: ItemId { user, number },
            version,
        })
    }

    /// All ids in a text, in the form with "<" and ">".
    pub fn find_all(text: &str) -> impl Iterator<Item = VersionId> {
        text.split('<')
            .skip(1)
            .filter_map(|rest| VersionId::parse(rest.split_once('>')?.0))
    }

    /// The name the game gives to the folder of this item.
    pub fn folder_name(&self) -> String {
        self.to_string().trim_matches(['<', '>']).replace(':', " ")
    }
}

impl fmt::Display for VersionId {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let ItemId { user, number } = self.id;
        match self.version {
            0 => write!(f, "<kuid:{user}:{number}>"),
            version => write!(f, "<kuid2:{user}:{number}:{version}>"),
        }
    }
}

impl fmt::Display for ItemId {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}:{}", self.user, self.number)
    }
}

impl From<ItemId> for String {
    fn from(id: ItemId) -> String {
        id.to_string()
    }
}

impl From<VersionId> for String {
    fn from(id: VersionId) -> String {
        id.to_string()
    }
}

impl TryFrom<String> for ItemId {
    type Error = String;

    fn try_from(text: String) -> Result<ItemId, String> {
        ItemId::parse(&text).ok_or(format!("{text} is not a Trainz id"))
    }
}

impl TryFrom<String> for VersionId {
    type Error = String;

    fn try_from(text: String) -> Result<VersionId, String> {
        VersionId::parse(&text).ok_or(format!("{text} is not a Trainz id"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_read_and_written() {
        for text in ["<kuid:1234:5>", "<kuid2:1234:5:6>", "<kuid:-1:5>"] {
            assert_eq!(VersionId::parse(text).unwrap().to_string(), text);
        }
        let with_version = VersionId::parse("KUID2 1234 5 6").unwrap();
        assert_eq!(with_version.folder_name(), "kuid2 1234 5 6");
        for text in ["", "kuid", "<kuid:1>", "<kuid:a:b>", "1234:5"] {
            assert_eq!(VersionId::parse(text), None, "{text}");
        }
        let found: Vec<_> =
            VersionId::find_all("a <KUID:1:2> b <x> <kuid2:3:4:5> <kuid:6").collect();
        assert_eq!(found.len(), 2);
    }
}
