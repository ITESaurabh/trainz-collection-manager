//! What the app keeps in memory for every item. The rest, such as the long
//! description, stays in the database until it is needed.

use super::describe::Section;
use crate::id::{ItemId, VersionId};

pub struct Item {
    /// Its row in the database.
    pub key: i64,
    pub id: VersionId,
    pub name: String,
    pub author: String,
    pub section: Section,
    pub kind: String,
    pub country: String,
    pub period: String,
    /// Trains with the same family are repaints of each other. Empty if there
    /// is no family.
    pub family: String,
    /// The game version it was made for, 0 if unknown.
    pub build: f32,
    /// Size in bytes as it is stored, and after unpacking.
    pub size: u64,
    pub unpacked_size: u64,
    pub needs: Vec<Need>,
    /// Older items this one takes the place of.
    pub replaces: Vec<ItemId>,
    /// Everything the search looks at, in lower case.
    pub search_text: String,
    pub sort_text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Need {
    pub id: ItemId,
    pub purpose: Purpose,
}

/// What a needed item is for. TRS2004 does not show a train at all if one of
/// these is missing, except for `Other`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Purpose {
    /// A reskin has no model of its own, only new paint for another one.
    Model,
    Wheels,
    Cab,
    EngineSound,
    Horn,
    EngineSpecs,
    Other,
}

impl Purpose {
    pub fn of_setting(name: &str) -> Purpose {
        let name = name.to_lowercase();
        match name.as_str() {
            "alias" => Purpose::Model,
            "interior" => Purpose::Cab,
            "enginesound" => Purpose::EngineSound,
            "hornsound" => Purpose::Horn,
            "enginespec" => Purpose::EngineSpecs,
            _ if name.starts_with("bogey") => Purpose::Wheels,
            _ => Purpose::Other,
        }
    }

    /// How it is written in the database, and shown on the screen.
    pub fn text(self) -> &'static str {
        match self {
            Purpose::Model => "3D model",
            Purpose::Wheels => "wheels",
            Purpose::Cab => "cab",
            Purpose::EngineSound => "engine sound",
            Purpose::Horn => "horn",
            Purpose::EngineSpecs => "engine specs",
            Purpose::Other => "",
        }
    }

    pub fn from_text(text: &str) -> Purpose {
        let all = [
            Purpose::Model,
            Purpose::Wheels,
            Purpose::Cab,
            Purpose::EngineSound,
            Purpose::Horn,
            Purpose::EngineSpecs,
        ];
        let found = all.into_iter().find(|purpose| purpose.text() == text);
        found.unwrap_or(Purpose::Other)
    }
}

/// Text that sorts "Class 9" before "Class 10", and names that start with a
/// letter before all others.
pub fn sort_text(name: &str) -> String {
    let starts_with_letter = name.starts_with(|c: char| c.is_alphabetic());
    let mut result = if starts_with_letter { "0" } else { "1" }.to_string();
    let mut digits = String::new();
    for c in name.to_lowercase().chars().chain([' ']) {
        if c.is_ascii_digit() {
            digits.push(c);
            continue;
        }
        if !digits.is_empty() {
            result += &format!("{digits:0>9}");
            digits.clear();
        }
        result.push(c);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_sort_by_value() {
        let mut names = ["9F", "Class 10", "class 9", "Class 9 blue"];
        names.sort_by_key(|name| sort_text(name));
        assert_eq!(names, ["class 9", "Class 9 blue", "Class 10", "9F"]);
    }
}
