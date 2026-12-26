//! Searching, filtering, sorting and grouping. Nothing here knows about the
//! window.

use std::collections::{BTreeMap, HashMap};

use crate::collection::Collection;
use crate::library::describe::Section;

/// What the user is looking at.
#[derive(Clone, Debug, PartialEq)]
pub enum View {
    Section(Section),
    Installed,
    /// The name of a list.
    List(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Name,
    Kind,
    Country,
    Period,
    Size,
}

impl Sort {
    /// In the order of the list on the screen.
    pub const ALL: [Sort; 5] = [
        Sort::Name,
        Sort::Kind,
        Sort::Country,
        Sort::Period,
        Sort::Size,
    ];
}

#[derive(Clone, Debug, PartialEq)]
pub struct Query {
    pub view: View,
    /// The type picked in the menu. Empty means all, here and below.
    pub kind: String,
    pub country: String,
    pub period: String,
    pub text: String,
    pub sort: Sort,
    pub grouped: bool,
}

impl Query {
    pub fn new(view: View) -> Query {
        Query {
            view,
            kind: String::new(),
            country: String::new(),
            period: String::new(),
            text: String::new(),
            sort: Sort::Name,
            grouped: true,
        }
    }

    pub fn has_filters(&self) -> bool {
        let filters = [&self.kind, &self.country, &self.period, &self.text];
        filters.iter().any(|filter| !filter.trim().is_empty())
    }

    /// Lists and the installed items hold a mix of trains, routes and others.
    pub fn is_mixed(&self) -> bool {
        !matches!(self.view, View::Section(_))
    }
}

/// All items of a view, before searching and filtering. `installed` holds the
/// positions of the installed items.
pub fn items_of(collection: &Collection, view: &View, installed: &[usize]) -> Vec<usize> {
    let all = collection.shown.iter().copied();
    match view {
        View::Section(section) => all
            .filter(|&position| collection.item(position).section == *section)
            .collect(),
        View::Installed => installed.to_vec(),
        View::List(name) => {
            let lists = collection.lists.borrow();
            let list = lists.iter().find(|list| list.name == *name);
            let lines = list.into_iter().flat_map(|list| &list.lines);
            lines
                .filter_map(|line| collection.position_of(line.id.id))
                .collect()
        }
    }
}

/// In a mixed view the types are the sections: "Trains", "Routes".
pub fn kind_of(collection: &Collection, position: usize, mixed: bool) -> &str {
    let item = collection.item(position);
    if mixed {
        section_name(item.section)
    } else {
        &item.kind
    }
}

pub fn section_name(section: Section) -> &'static str {
    match section {
        Section::Trains => "Trains",
        Section::Routes => "Routes",
        Section::Scenarios => "Scenarios",
        Section::Scenery => "Scenery",
        Section::Track => "Track",
        Section::Ground => "Ground and sky",
        Section::Parts => "Train parts",
    }
}

/// Types with the number of items, the largest first and "Other" last.
pub fn kinds(collection: &Collection, items: &[usize], mixed: bool) -> Vec<(String, usize)> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for &position in items {
        *counts
            .entry(kind_of(collection, position, mixed))
            .or_default() += 1;
    }
    let mut kinds: Vec<_> = counts
        .into_iter()
        .map(|(kind, count)| (kind.to_string(), count))
        .collect();
    kinds.sort_by_key(|(kind, count)| (kind == "Other", usize::MAX - count, kind.clone()));
    kinds
}

/// Items that match the search and all filters, in groups. A group is one item,
/// or all versions of a train that match.
pub fn find(collection: &Collection, items: &[usize], query: &Query) -> Vec<Vec<usize>> {
    let mixed = query.is_mixed();
    let words = words(&query.text);
    let fits = |filter: &str, value: &str| filter.is_empty() || filter == value;
    let mut found: Vec<usize> = items
        .iter()
        .copied()
        .filter(|&position| {
            let item = collection.item(position);
            fits(&query.kind, kind_of(collection, position, mixed))
                && fits(&query.country, &item.country)
                && fits(&query.period, &item.period)
                && matches(collection, position, &words)
        })
        .collect();
    sort(collection, &mut found, query);

    let is_trains = query.view == View::Section(Section::Trains);
    if !(is_trains && query.grouped && query.sort != Sort::Size) {
        return found.into_iter().map(|position| vec![position]).collect();
    }
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut group_of: HashMap<&str, usize> = HashMap::new();
    for position in found {
        let family = collection.item(position).family.as_str();
        match group_of.get(family) {
            Some(&group) if !family.is_empty() => groups[group].push(position),
            _ => {
                group_of.insert(family, groups.len());
                groups.push(vec![position]);
            }
        }
    }
    groups
}

pub fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

pub fn matches(collection: &Collection, position: usize, words: &[String]) -> bool {
    let item = collection.item(position);
    let route = collection.route_name(position).to_lowercase();
    words
        .iter()
        .all(|word| item.search_text.contains(word) || route.contains(word))
}

fn sort(collection: &Collection, found: &mut [usize], query: &Query) {
    let item = |position: usize| collection.item(position);
    // Unknown values go last.
    let text_or_last = |text: &str| (text.is_empty(), text.to_string());
    found.sort_by(|&a, &b| item(a).sort_text.cmp(&item(b).sort_text));
    match query.sort {
        Sort::Name => {}
        Sort::Kind => {
            found.sort_by_cached_key(|&a| kind_of(collection, a, query.is_mixed()).to_string())
        }
        Sort::Country => found.sort_by_cached_key(|&a| text_or_last(&item(a).country)),
        Sort::Period => found.sort_by_cached_key(|&a| text_or_last(&item(a).period)),
        Sort::Size => found.sort_by_key(|&a| u64::MAX - item(a).size),
    }
    // "class 2" should list Class 2 before Class 20.
    let phrase = query.text.trim().to_lowercase();
    if !phrase.is_empty() {
        found.sort_by_cached_key(|&a| !contains_phrase(&item(a).name.to_lowercase(), &phrase));
    }
}

/// Whether the text contains the phrase as whole words.
fn contains_phrase(text: &str, phrase: &str) -> bool {
    text.match_indices(phrase).any(|(start, _)| {
        let before = text[..start].chars().next_back();
        let after = text[start + phrase.len()..].chars().next();
        let ends_word = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
        ends_word(before) && ends_word(after)
    })
}

/// The values a filter offers, with the number of items: "Germany (24)".
pub fn choices<'a>(values: impl Iterator<Item = &'a str>) -> Vec<(String, usize)> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for value in values.filter(|value| !value.is_empty()) {
        *counts.entry(value).or_default() += 1;
    }
    counts
        .into_iter()
        .map(|(value, count)| (value.to_string(), count))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phrases_match_whole_words() {
        assert!(contains_phrase("br class 2 green", "class 2"));
        assert!(!contains_phrase("br class 20 green", "class 2"));
        assert!(contains_phrase("(class 2)", "class 2"));
    }

    #[test]
    fn choices_are_counted_and_sorted() {
        let values = ["b", "a", "", "b"];
        let expected = [("a".to_string(), 1), ("b".to_string(), 2)];
        assert_eq!(choices(values.into_iter()), expected);
    }
}
