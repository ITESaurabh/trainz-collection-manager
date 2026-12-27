//! Scanning a collection and browsing it.

mod common;

use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use tcm::browse::{self, Query, View};
use tcm::collection::Collection;
use tcm::error::Error;
use tcm::id::{ItemId, VersionId};
use tcm::library::Library;
use tcm::library::describe::Section;
use tcm::library::item::Purpose;
use tcm::library::lists::{self, List};
use tcm::library::scan::{Summary, scan};

fn update(collection: &Path) -> Summary {
    let library = Library::open(collection).unwrap();
    scan(&library.folder, &|_| {}, &AtomicBool::new(false)).unwrap()
}

#[test]
fn only_changes_are_read_again() {
    let folder = common::collection("only_changes");
    fs::copy("tests/sample.cdp", folder.join("sample.cdp")).unwrap();
    let first = update(&folder);
    assert_eq!((first.files_read, first.addons_read), (5, 6));
    assert_eq!(update(&folder), Summary::default());

    common::add_addon(&folder, "new", "kuid <kuid:100:5>\nkind \"scenery\"\n");
    fs::remove_file(folder.join("sample.cdp")).unwrap();
    let second = update(&folder);
    assert_eq!((second.files_read, second.files_gone), (1, 1));
    let library = Library::open(&folder).unwrap();
    assert_eq!(library.database.items().unwrap().len(), 5);
}

#[test]
fn a_collection_can_be_moved() {
    let folder = common::collection("moved_from");
    update(&folder);
    let new_place = common::folder("moved_to").join("collection");
    fs::rename(&folder, &new_place).unwrap();
    assert_eq!(update(&new_place), Summary::default());
}

#[test]
fn damaged_files_are_listed_and_the_rest_is_read() {
    let folder = common::collection("damaged");
    fs::write(folder.join("bad.cdp"), "nonsense").unwrap();
    assert_eq!(update(&folder).addons_read, 4);
    let library = Library::open(&folder).unwrap();
    let problems = library.database.problems().unwrap();
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].0, "bad.cdp");
}

#[test]
fn a_second_window_can_only_browse() {
    let folder = common::collection("second_window");
    update(&folder);
    let first = Library::open(&folder).unwrap();
    assert!(first.read_only.is_none());
    let second = Library::open(&folder).unwrap();
    assert!(matches!(second.read_only, Some(Error::InUse)));
    assert_eq!(second.database.items().unwrap().len(), 4);
}

#[test]
fn versions_share_a_card_and_search_finds_them() {
    let folder = common::collection("browse");
    update(&folder);
    let collection = Collection::open(&folder).unwrap();
    let view = View::Section(Section::Trains);
    let trains = browse::items_of(&collection, &view, &[]);
    let mut query = Query::new(view);

    let groups = browse::find(&collection, &trains, &query);
    assert_eq!((groups.len(), groups[0].len()), (1, 2));
    query.grouped = false;
    assert_eq!(browse::find(&collection, &trains, &query).len(), 2);
    query.text = "blue 24".to_string();
    let found = browse::find(&collection, &trains, &query);
    assert_eq!(found.len(), 1);
    assert_eq!(collection.item(found[0][0]).name, "Class 24 blue");

    // The horn is missing, and there is no repair for it here.
    let green = trains
        .iter()
        .find(|&&train| collection.item(train).name.ends_with("green"));
    let warnings = collection.warnings(*green.unwrap());
    assert!(
        warnings[0].starts_with("Missing dependencies: horn."),
        "{warnings:?}"
    );
}

#[test]
fn a_reskin_needs_the_model_it_paints() {
    let folder = common::collection("reskin");
    for (number, model) in [(3, "100:2"), (4, "100:97")] {
        common::add_addon(
            &folder,
            &format!("trains/kuid 100 {number}"),
            &format!(
                "kuid <kuid:100:{number}>\nkind \"traincar\"\nusername \"Reskin {number}\"\n\
                bogey <kuid:100:10>\nalias <kuid:{model}>\n"
            ),
        );
    }
    update(&folder);
    let collection = Collection::open(&folder).unwrap();
    let find = |number| {
        collection
            .position_of(ItemId { user: 100, number })
            .unwrap()
    };

    assert!(collection.warnings(find(3)).is_empty());
    assert_eq!(collection.tested_text(find(3)), "All dependencies found.");
    let warnings = collection.warnings(find(4));
    assert!(
        warnings[0].starts_with("Missing dependencies: mesh."),
        "{warnings:?}"
    );
    assert_eq!(collection.tested_text(find(4)), "");
}

#[test]
fn lists_are_text_files() {
    let folder = common::folder("lists");
    let mut list = List {
        name: "Steam".to_string(),
        lines: Vec::new(),
    };
    let id = VersionId::parse("<kuid2:100:10:1>").unwrap();
    list.toggle(id, "Möde");
    list.write(&lists::path_of(&folder, "Steam").unwrap())
        .unwrap();
    assert_eq!(lists::read_all(&folder).unwrap(), [list.clone()]);
    list.toggle(id, "Möde");
    assert!(list.lines.is_empty());
    for name in ["", "a/b", "..", "a:b"] {
        assert!(lists::path_of(&folder, name).is_err(), "{name}");
    }
}

#[test]
fn older_words_are_replaced_without_a_new_scan() {
    let folder = common::collection("words");
    update(&folder);
    let library = rusqlite::Connection::open(folder.join("_tcm-data/library.db")).unwrap();
    library
        .execute_batch(
            "UPDATE item SET kind = 'Wheels' WHERE kind = 'Bogeys';
            UPDATE need SET purpose = 'wheels' WHERE purpose = 'bogeys';
            PRAGMA user_version = 2;",
        )
        .unwrap();
    drop(library);

    let collection = Collection::open(&folder).unwrap();
    let items = &collection.catalogue.items;
    assert!(items.iter().any(|item| item.kind == "Bogeys"));
    let mut needs = items.iter().flat_map(|item| &item.needs);
    assert!(needs.any(|need| need.purpose == Purpose::Wheels));
}
