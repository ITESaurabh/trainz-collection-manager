//! Finds everything an item needs, and what is missing.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use crate::id::ItemId;
use crate::library::item::{Item, Purpose};
use crate::repairs::Repairs;

/// The items that come with TRS2004.
const BUILT_IN: &str = include_str!("../data/trs2004/built-in.txt");

/// Where a needed item can be had.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    /// Position in the list of items.
    InCollection(usize),
    InGame,
    Nowhere,
}

pub struct BuiltIn {
    pub version: u8,
    pub kind: String,
    pub name: String,
}

pub struct Catalogue {
    pub items: Vec<Item>,
    pub built_in: HashMap<ItemId, BuiltIn>,
    /// The newest version of every id.
    newest: HashMap<ItemId, usize>,
    /// What else is in the game at the moment, from whatever source.
    in_downloads: RefCell<HashSet<ItemId>>,
    /// Which item takes the place of an older one.
    replaced_by: HashMap<ItemId, Found>,
}

/// The result for one item, or for several that are installed together.
#[derive(Default, Debug, PartialEq)]
pub struct Parts {
    /// Positions in the list of items, without the items themselves.
    pub items: Vec<usize>,
    /// Ids that could not be found, and what they were for.
    pub missing: Vec<(ItemId, Purpose)>,
}

impl Catalogue {
    pub fn new(items: Vec<Item>) -> Catalogue {
        let mut catalogue = Catalogue {
            newest: HashMap::new(),
            built_in: HashMap::new(),
            in_downloads: RefCell::default(),
            replaced_by: HashMap::new(),
            items,
        };
        for (position, item) in catalogue.items.iter().enumerate() {
            let newest = catalogue.newest.entry(item.id.id).or_insert(position);
            let current = &catalogue.items[*newest];
            // Of two copies of the same version, take the smaller one.
            let is_better = item.id.version > current.id.version
                || (item.id.version == current.id.version && item.size < current.size);
            if is_better {
                *newest = position;
            }
        }
        for (position, item) in catalogue.items.iter().enumerate() {
            for old in &item.replaces {
                let found = Found::InCollection(position);
                catalogue.replaced_by.entry(*old).or_insert(found);
            }
        }
        catalogue.add_built_in();
        catalogue
    }

    fn add_built_in(&mut self) {
        for line in BUILT_IN.lines().filter(|line| !line.starts_with('#')) {
            let mut fields = line.split('|').map(str::trim);
            let Some(id) = fields.next().and_then(ItemId::parse) else {
                continue;
            };
            let version = fields.next().and_then(|text| text.parse().ok());
            let item = BuiltIn {
                version: version.unwrap_or(0),
                kind: fields.next().unwrap_or_default().to_string(),
                name: fields.next().unwrap_or_default().to_string(),
            };
            self.built_in.insert(id, item);
            let replaces = fields.next().unwrap_or_default();
            for old in replaces.split_whitespace().filter_map(ItemId::parse) {
                self.replaced_by.entry(old).or_insert(Found::InGame);
            }
        }
    }

    /// Items that are in the game are not missing, even if the collection does
    /// not have them.
    pub fn set_downloads(&self, ids: impl Iterator<Item = ItemId>) {
        *self.in_downloads.borrow_mut() = ids.collect();
    }

    /// The newest version wins. If the id is not there at all, an item that
    /// replaces it will do.
    pub fn find(&self, id: ItemId) -> Found {
        let mut id = id;
        let mut seen = HashSet::new();
        // Replacements can be replaced as well, sometimes in a circle.
        while seen.insert(id) {
            let in_game = self.built_in.get(&id);
            if let Some(&position) = self.newest.get(&id) {
                let version = self.items[position].id.version;
                if in_game.is_none_or(|built_in| built_in.version < version) {
                    return Found::InCollection(position);
                }
            }
            if in_game.is_some() || self.in_downloads.borrow().contains(&id) {
                return Found::InGame;
            }
            match self.replaced_by.get(&id) {
                Some(Found::InCollection(position)) => id = self.items[*position].id.id,
                Some(other) => return *other,
                None => return Found::Nowhere,
            }
        }
        Found::Nowhere
    }

    /// Whether this is the copy the app shows and installs: not an older
    /// version, and not something the game has already.
    pub fn is_shown(&self, position: usize) -> bool {
        let id = self.items[position].id.id;
        self.find(id) == Found::InCollection(position)
    }

    /// Everything these items need, and everything those parts need in turn.
    /// Where a repair is known, the replacement counts instead.
    pub fn parts_of(&self, wanted: &[usize], repairs: &Repairs) -> Parts {
        let mut parts = Parts::default();
        let mut seen: HashSet<usize> = wanted.iter().copied().collect();
        let mut missing = HashMap::new();
        let mut to_check: Vec<usize> = wanted.to_vec();
        while let Some(position) = to_check.pop() {
            let item = &self.items[position];
            let repairs = repairs.needed(item, self);
            for need in &item.needs {
                let repair = repairs.iter().find(|repair| repair.missing == need.id);
                let id = repair.map_or(need.id, |repair| repair.replacement.id);
                match self.find(id) {
                    Found::InCollection(part) if seen.insert(part) => {
                        parts.items.push(part);
                        to_check.push(part);
                    }
                    Found::InCollection(_) | Found::InGame => {}
                    Found::Nowhere => {
                        missing.entry(need.id).or_insert(need.purpose);
                    }
                }
            }
        }
        parts
            .items
            .sort_by_key(|&position| &self.items[position].sort_text);
        parts.missing = missing.into_iter().collect();
        parts.missing.sort();
        parts
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::id::VersionId;
    use crate::library::describe::Section;
    use crate::library::item::Need;

    fn id(number: i64) -> ItemId {
        ItemId { user: 1, number }
    }

    fn item(number: i64, version: u8, needs: &[i64], replaces: &[i64]) -> Item {
        let need = |&number: &i64| Need {
            id: id(number),
            purpose: Purpose::Other,
        };
        Item {
            key: 0,
            id: VersionId {
                id: id(number),
                version,
            },
            name: String::new(),
            author: String::new(),
            section: Section::Scenery,
            kind: String::new(),
            country: String::new(),
            period: String::new(),
            family: String::new(),
            build: 0.0,
            size: 1,
            unpacked_size: 1,
            needs: needs.iter().map(need).collect(),
            replaces: replaces.iter().map(|&number| id(number)).collect(),
            search_text: String::new(),
            sort_text: String::new(),
        }
    }

    #[test]
    fn parts_of_parts_are_found() {
        let catalogue = Catalogue::new(vec![
            item(10, 0, &[20, 99], &[]),
            item(20, 0, &[30, 10], &[]), // needs item 10 back
            item(30, 0, &[], &[]),
        ]);
        let parts = catalogue.parts_of(&[0], &Repairs::default());
        assert_eq!(parts.items.len(), 2);
        assert_eq!(parts.missing, [(id(99), Purpose::Other)]);
    }

    #[test]
    fn the_newest_version_and_replacements_are_used() {
        let catalogue = Catalogue::new(vec![
            item(10, 1, &[], &[]),
            item(10, 2, &[], &[]),
            item(20, 0, &[], &[5, 21]),
            item(21, 0, &[], &[]),
        ]);
        assert_eq!(catalogue.find(id(10)), Found::InCollection(1));
        assert!(!catalogue.is_shown(0));
        assert_eq!(catalogue.find(id(5)), Found::InCollection(2));
        assert_eq!(catalogue.find(id(21)), Found::InCollection(3));
        assert_eq!(catalogue.find(id(6)), Found::Nowhere);
    }

    #[test]
    fn items_that_replace_each_other_do_not_hang() {
        let mut first = item(10, 0, &[], &[7]);
        first.replaces.push(id(8));
        let catalogue = Catalogue::new(vec![first, item(11, 0, &[], &[10])]);
        assert_eq!(catalogue.find(id(8)), Found::InCollection(0));
    }

    #[test]
    fn items_of_the_game_are_known() {
        let catalogue = Catalogue::new(Vec::new());
        assert!(catalogue.built_in.len() > 2000);
        let (&any, _) = catalogue.built_in.iter().next().unwrap();
        assert_eq!(catalogue.find(any), Found::InGame);

        let other = id(12345);
        assert_eq!(catalogue.find(other), Found::Nowhere);
        catalogue.set_downloads([other].into_iter());
        assert_eq!(catalogue.find(other), Found::InGame);
    }
}
