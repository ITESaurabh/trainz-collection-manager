//! Your own lists: making, changing, sharing and opening them.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use super::pages::{ResultPage, show_result};
use super::{App, Found, details, items, jobs, pictures, side};
use crate::browse::View;
use crate::collection::Collection;
use crate::error::Result;
use crate::format;
use crate::library::lists::{self, List};

pub fn add(app: &Rc<App>, name: &str) {
    let Some(collection) = app.collection() else {
        return;
    };
    if name.is_empty() {
        return;
    }
    let exists = collection
        .lists
        .borrow()
        .iter()
        .any(|list| same_name(list, name));
    if !exists {
        let list = List {
            name: name.to_string(),
            lines: Vec::new(),
        };
        if let Err(error) = save_new(&collection, list) {
            app.report(&error);
            return;
        }
    }
    items::open_view(app, View::List(name.to_string()), "");
}

fn same_name(list: &List, name: &str) -> bool {
    // Windows sees "Steam.txt" and "steam.txt" as the same file.
    list.name.to_lowercase() == name.to_lowercase()
}

fn save_new(collection: &Collection, list: List) -> Result<()> {
    list.write(&path_of(collection, &list.name)?)?;
    let mut lists = collection.lists.borrow_mut();
    lists.push(list);
    lists.sort_by_key(|list| list.name.to_lowercase());
    Ok(())
}

fn path_of(collection: &Collection, name: &str) -> Result<PathBuf> {
    lists::path_of(&collection.library.folder.lists(), name)
}

/// Puts the selected item on a list, or takes it off.
pub fn toggle_selected(app: &Rc<App>, name: &str) {
    let (Some(collection), Some(position)) = (app.collection(), app.selected.get()) else {
        return;
    };
    let item = collection.item(position);
    let mut result = Ok(());
    for list in &mut *collection.lists.borrow_mut() {
        if list.name == name {
            list.toggle(item.id, &item.name);
            result = path_of(&collection, name).and_then(|path| list.write(&path));
        }
    }
    if let Err(error) = result {
        app.report(&error);
    }
    if app.query.borrow().view == View::List(name.to_string()) {
        items::show(app);
    }
    side::show(app);
    details::show(app);
}

fn open_name(app: &App) -> Option<String> {
    match &app.query.borrow().view {
        View::List(name) => Some(name.clone()),
        _ => None,
    }
}

pub fn ask_delete(app: &Rc<App>) {
    let (Some(collection), Some(name)) = (app.collection(), open_name(app)) else {
        return;
    };
    let action = Box::new({
        let name = name.clone();
        move |app: &Rc<App>| {
            let deleted =
                path_of(&collection, &name).and_then(|path| Ok(std::fs::remove_file(path)?));
            match deleted {
                Ok(()) => {
                    collection
                        .lists
                        .borrow_mut()
                        .retain(|list| list.name != name);
                    let trains = View::Section(crate::library::describe::Section::Trains);
                    items::open_view(app, trains, "");
                }
                Err(error) => app.report(&error),
            }
        }
    });
    let text = "Only the list is deleted. The items on it stay where they are.";
    app.ask(
        &format!("Delete the list {name}?"),
        text,
        "Delete list",
        "Keep it",
        action,
    );
}

/// Saves a copy of the open list, to send to a friend.
pub fn share(app: &Rc<App>) {
    let (Some(collection), Some(name)) = (app.collection(), open_name(app)) else {
        return;
    };
    let window = rfd::FileDialog::new()
        .set_title("Share list")
        .set_file_name(format!("{name}.txt"))
        .add_filter("Text file", &["txt"]);
    let Some(path) = window.save_file() else {
        return;
    };
    let lists = collection.lists.borrow();
    let list = lists.iter().find(|list| list.name == name);
    match list.map_or(Ok(()), |list| list.write(&path)) {
        Ok(()) => app.say(format!("List saved. Send {} to a friend.", path.display())),
        Err(error) => app.report(&error),
    }
}

/// Shows what is on a list somebody else made.
pub fn open_shared(app: &Rc<App>, path: &Path) {
    let Some(collection) = app.collection() else {
        app.say("Add a collection first. A list only names the items, it does not contain them.");
        return;
    };
    let list = match List::read(path) {
        Ok(list) if !list.lines.is_empty() => list,
        Ok(_) => {
            app.say(format!(
                "{} is not a list made with this app.",
                path.display()
            ));
            return;
        }
        Err(error) => {
            app.report(&error);
            return;
        }
    };
    let installed = app.installed.borrow();
    let mut found = Vec::new();
    let mut here = Vec::new();
    for line in &list.lines {
        found.push(match collection.position_of(line.id.id) {
            Some(position) => {
                let item = collection.item(position);
                let is_wanted = installed.is_wanted(item.id.id);
                here.push(position);
                let picture = collection.library.database.picture(item.key).ok().flatten();
                let facts = [&item.kind, &item.country, &item.period];
                let facts: Vec<&str> = facts
                    .into_iter()
                    .map(String::as_str)
                    .filter(|fact| !fact.is_empty())
                    .collect();
                Found {
                    picture: picture
                        .map(|bytes| pictures::to_image(&bytes))
                        .unwrap_or_default(),
                    name: item.name.as_str().into(),
                    note: facts.join(", ").into(),
                    state: if is_wanted {
                        app.past()
                    } else {
                        "In your collection"
                    }
                    .into(),
                    good: is_wanted,
                    bad: false,
                }
            }
            None => Found {
                name: line.name.as_str().into(),
                note: format!("Trainz id {}", line.id.id).into(),
                state: "Not in your collection".into(),
                bad: true,
                ..Found::default()
            },
        });
    }
    found.sort_by_key(|line| line.bad);
    let mut text = format!(
        "{}. You have {} of them.",
        format::count(list.lines.len(), "item"),
        here.len()
    );
    if here.len() < list.lines.len() {
        text += " Use the Trainz id to look for the ones you do not have.";
    }
    let left: Vec<usize> = here
        .iter()
        .copied()
        .filter(|&position| !installed.is_wanted(collection.item(position).id.id))
        .collect();
    let size = jobs::plan(&collection, &installed, &left).size;
    let can_install = !left.is_empty() && app.destination.borrow().is_some();
    drop(installed);

    let title = list.name.clone();
    let save = {
        let collection = collection.clone();
        move |app: &Rc<App>| {
            let mut list = list;
            list.name = free_name(&collection, &list.name);
            let name = list.name.clone();
            match save_new(&collection, list) {
                Ok(()) => items::open_view(app, View::List(name), ""),
                Err(error) => app.report(&error),
            }
        }
    };
    let save = Rc::new(std::cell::RefCell::new(Some(save)));
    let save_once = move |app: &Rc<App>| {
        if let Some(save) = save.borrow_mut().take() {
            save(app);
        }
    };
    let and_install = save_once.clone();
    show_result(
        app,
        ResultPage {
            title,
            text,
            found,
            tick: String::new(),
            action: if can_install {
                format!("{} {} ({})", app.verb(), left.len(), format::size(size))
            } else {
                String::new()
            },
            on_action: Some(Box::new(move |app, _| {
                and_install(app);
                jobs::install(app, left);
            })),
            second: "Only save the list".to_string(),
            on_second: Some(Box::new(save_once)),
        },
    );
}

/// "Steam", or "Steam 2" if there is one already.
fn free_name(collection: &Collection, name: &str) -> String {
    let lists = collection.lists.borrow();
    let is_free = |name: &String| !lists.iter().any(|list| same_name(list, name));
    let others = (2..).map(|number| format!("{name} {number}"));
    [name.to_string()]
        .into_iter()
        .chain(others)
        .find(is_free)
        .unwrap_or_default()
}
