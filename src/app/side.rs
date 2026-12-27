//! The menu on the left.

use std::rc::Rc;

use slint::ComponentHandle;

use super::{App, Entry, Kind, Side, items, lists, model};
use crate::browse::{self, View};
use crate::collection::Collection;
use crate::format::number;
use crate::library::describe::Section;

const INSTALLED: &str = "installed";

pub fn connect(app: &Rc<App>) {
    let side = app.window.global::<Side>();
    let this = app.clone();
    side.on_open(move |key, kind| {
        let view = match key.as_str() {
            INSTALLED => View::Installed,
            key => View::Section(Section::from_key(key)),
        };
        items::open_view(&this, view, &kind);
    });
    let this = app.clone();
    side.on_open_list(move |name| items::open_view(&this, View::List(name.to_string()), ""));
    let this = app.clone();
    side.on_add_list(move |name| lists::add(&this, name.trim()));
}

pub fn show(app: &Rc<App>) {
    let side = app.window.global::<Side>();
    let collection = app.collection();
    let entries = |sections: &[Section]| -> Vec<Entry> {
        let entry = |section: &Section| section_entry(app, collection.as_deref(), *section);
        sections.iter().map(entry).collect()
    };
    let mut play = entries(&[Section::Trains, Section::Routes, Section::Scenarios]);
    play.push(entry(
        app,
        collection.as_deref(),
        View::Installed,
        INSTALLED,
        app.past(),
        "In your game now",
    ));
    side.set_play(model(play));
    let build = [
        Section::Scenery,
        Section::Track,
        Section::Ground,
        Section::Parts,
    ];
    side.set_build(model(entries(&build)));

    let query = app.query.borrow();
    let mut lines = Vec::new();
    if let Some(collection) = &collection {
        for list in &*collection.lists.borrow() {
            lines.push(Kind {
                name: list.name.as_str().into(),
                count: number(list.lines.len()).into(),
                current: query.view == View::List(list.name.clone()),
            });
        }
    }
    side.set_lists(model(lines));
}

fn section_entry(app: &Rc<App>, collection: Option<&Collection>, section: Section) -> Entry {
    let note = match section {
        Section::Trains => "Engines, coaches, wagons",
        Section::Routes => "Places to drive",
        Section::Scenarios => "Ready-made jobs on a route",
        _ => "",
    };
    let title = browse::section_name(section);
    entry(
        app,
        collection,
        View::Section(section),
        section.key(),
        title,
        note,
    )
}

fn entry(
    app: &Rc<App>,
    collection: Option<&Collection>,
    view: View,
    key: &str,
    title: &str,
    note: &str,
) -> Entry {
    let query = app.query.borrow();
    let is_open = query.view == view;
    let mut count = 0;
    let mut kinds = Vec::new();
    if let Some(collection) = collection {
        let items = browse::items_of(collection, &view, &items::installed_positions(app));
        count = items.len();
        if is_open {
            kinds = browse::kinds(collection, &items, view == View::Installed);
        }
    }
    if kinds.len() < 2 {
        kinds.clear(); // one type is no choice
    }
    let is_loading = app.opening.borrow().is_some() || app.scan.borrow().is_first();
    let to_kind = |(name, count): (String, usize)| Kind {
        current: query.kind == name,
        name: name.into(),
        count: number(count).into(),
    };
    Entry {
        key: key.into(),
        title: title.into(),
        note: note.into(),
        count: if is_loading {
            "\u{2026}".into()
        } else {
            number(count).into()
        },
        current: is_open,
        kinds: model(kinds.into_iter().map(to_kind).collect()),
    }
}
