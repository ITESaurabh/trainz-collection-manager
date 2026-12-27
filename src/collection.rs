//! An opened collection, ready for browsing: which items are shown, which
//! belong together, and what can be said about each of them.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;

use crate::error::Result;
use crate::id::ItemId;
use crate::library::Library;
use crate::library::describe::Section;
use crate::library::item::{Item, Purpose};
use crate::library::lists::{self, List};
use crate::library::pictures::Photos;
use crate::parts::{Catalogue, Found};
use crate::repairs::Repairs;
use crate::tested::{Outcome, Tested};

/// TRS2004 itself has build number 2.4. Items for later games often fail.
const NEWEST_BUILD: f32 = 2.4;

pub struct Collection {
    pub library: Rc<Library>,
    pub catalogue: Catalogue,
    pub repairs: Repairs,
    pub tested: Tested,
    pub photos: Photos,
    /// Can change while everything else stays the same.
    pub lists: RefCell<Vec<List>>,
    /// Positions of the items to browse, sorted by name.
    pub shown: Vec<usize>,
    /// The items of every family, sorted by name.
    families: HashMap<String, Vec<usize>>,
    /// The route of each scenario, and the other way round.
    routes: HashMap<usize, Route>,
    jobs: HashMap<usize, Vec<usize>>,
}

/// Where a scenario takes place.
#[derive(Clone, Debug, PartialEq)]
pub enum Route {
    InCollection(usize),
    /// The name of a route that comes with the game.
    InGame(String),
}

impl Collection {
    pub fn open(folder: &Path) -> Result<Collection> {
        Collection::load(Rc::new(Library::open(folder)?))
    }

    /// Reads everything again, for example after a scan.
    pub fn load(library: Rc<Library>) -> Result<Collection> {
        let items = library.database.items()?;
        Collection::new(library, items)
    }

    pub fn new(library: Rc<Library>, items: Vec<Item>) -> Result<Collection> {
        let catalogue = Catalogue::new(items);
        let mut collection = Collection {
            repairs: Repairs::read(&library.folder.repairs())?,
            tested: Tested::read(&library.folder.tested())?,
            photos: Photos::find(&library.folder.pictures()),
            lists: RefCell::new(lists::read_all(&library.folder.lists())?),
            shown: Vec::new(),
            families: HashMap::new(),
            routes: HashMap::new(),
            jobs: HashMap::new(),
            catalogue,
            library,
        };
        collection.find_shown();
        collection.find_routes();
        Ok(collection)
    }

    fn find_shown(&mut self) {
        let items = &self.catalogue.items;
        self.shown = (0..items.len())
            .filter(|&position| self.catalogue.is_shown(position))
            .filter(|&position| self.tested.of(items[position].id) != Some(Outcome::LeftOut))
            .collect();
        self.shown
            .sort_by(|&a, &b| items[a].sort_text.cmp(&items[b].sort_text));
        for &position in &self.shown {
            let family = &items[position].family;
            if !family.is_empty() {
                self.families
                    .entry(family.clone())
                    .or_default()
                    .push(position);
            }
        }
    }

    fn find_routes(&mut self) {
        for &position in &self.shown {
            if self.item(position).section != Section::Scenarios {
                continue;
            }
            if let Some(route) = self.look_for_route(position) {
                if let Route::InCollection(route) = route {
                    self.jobs.entry(route).or_default().push(position);
                }
                self.routes.insert(position, route);
            }
        }
    }

    fn look_for_route(&self, scenario: usize) -> Option<Route> {
        self.item(scenario)
            .needs
            .iter()
            .find_map(|need| match self.catalogue.find(need.id) {
                Found::InCollection(position) if self.item(position).section == Section::Routes => {
                    Some(Route::InCollection(position))
                }
                Found::InGame => {
                    let built_in = self.catalogue.built_in.get(&need.id)?;
                    let name = built_in.name.replace('_', " ");
                    (built_in.kind == "map").then_some(Route::InGame(name))
                }
                _ => None,
            })
    }

    pub fn item(&self, position: usize) -> &Item {
        &self.catalogue.items[position]
    }

    pub fn position_of(&self, id: ItemId) -> Option<usize> {
        match self.catalogue.find(id) {
            Found::InCollection(position) => Some(position),
            _ => None,
        }
    }

    /// All versions of a train, including itself. Empty if it is the only one.
    pub fn versions(&self, position: usize) -> &[usize] {
        let family = self.families.get(&self.item(position).family);
        match family {
            Some(family) if family.len() > 1 => family,
            _ => &[],
        }
    }

    pub fn route(&self, scenario: usize) -> Option<&Route> {
        self.routes.get(&scenario)
    }

    pub fn route_name(&self, scenario: usize) -> &str {
        match self.route(scenario) {
            Some(Route::InCollection(route)) => &self.item(*route).name,
            Some(Route::InGame(name)) => name,
            None => "",
        }
    }

    pub fn jobs(&self, route: usize) -> &[usize] {
        self.jobs.get(&route).map_or(&[], Vec::as_slice)
    }

    /// The needs of an item that cannot be had, and how many needs it has.
    pub fn missing(&self, position: usize) -> (Vec<(ItemId, Purpose)>, usize) {
        let item = self.item(position);
        let repairs = self.repairs.needed(item, &self.catalogue);
        let missing = item
            .needs
            .iter()
            .filter(|need| self.catalogue.find(need.id) == Found::Nowhere)
            .filter(|need| !repairs.iter().any(|repair| repair.missing == need.id))
            .map(|need| (need.id, need.purpose));
        (missing.collect(), item.needs.len())
    }

    /// Never says "not tested", because most collections have no `tested.txt`.
    pub fn tested_text(&self, position: usize) -> &'static str {
        let item = self.item(position);
        if self.tested.of(item.id) == Some(Outcome::Works) {
            return "Works in TRS2004, tested in the game.";
        }
        let parts = self.catalogue.parts_of(&[position], &self.repairs);
        let is_repaired = !self.repaired_text(position).is_empty();
        if item.needs.is_empty() || !parts.missing.is_empty() || is_repaired {
            return "";
        }
        "All dependencies found."
    }

    pub fn warnings(&self, position: usize) -> Vec<String> {
        let mut warnings = Vec::new();
        let item = self.item(position);
        let (missing, total) = self.missing(position);
        if item.section == Section::Trains {
            let mut lacks: Vec<&str> = missing.iter().map(|(_, purpose)| purpose.text()).collect();
            lacks.retain(|text| !text.is_empty());
            lacks.dedup();
            if !lacks.is_empty() {
                let lacks = join(&lacks);
                warnings.push(format!(
                    "Missing dependencies: {lacks}. TRS2004 will not show this train."
                ));
            }
        } else if !missing.is_empty() {
            let result = match item.section {
                Section::Routes => ", so expect some gaps",
                _ => "",
            };
            warnings.push(format!(
                "Missing {} of {total} dependencies{result}.",
                missing.len()
            ));
        }
        let works = self.tested.of(item.id) == Some(Outcome::Works);
        if item.build > NEWEST_BUILD + 0.01 && !works {
            warnings.push(format!(
                "Trainz build {} is newer than TRS2004 (2.4), so it may not work.",
                item.build
            ));
        }
        warnings
    }

    /// "Repaired: missing horn replaced with one from a similar train."
    pub fn repaired_text(&self, position: usize) -> String {
        let item = self.item(position);
        let mut repairs = self.repairs.needed(item, &self.catalogue);
        repairs.extend(self.repairs.already_made(item));
        let mut parts: Vec<&str> = repairs
            .iter()
            .map(|repair| repair.purpose().text())
            .collect();
        parts.sort();
        parts.dedup();
        parts.retain(|part| !part.is_empty());
        if parts.is_empty() {
            return String::new();
        }
        let ones = if parts.len() == 1 { "one" } else { "ones" };
        format!(
            "Repaired: missing {} replaced with {ones} from a similar train.",
            join(&parts)
        )
    }
}

/// "wheels, cab and horn"
fn join(words: &[&str]) -> String {
    match words {
        [] => String::new(),
        [one] => one.to_string(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}
