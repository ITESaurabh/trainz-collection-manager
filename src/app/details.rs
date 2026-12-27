//! Everything about the selected item.

use std::rc::Rc;

use slint::{ComponentHandle, Image};

use super::{App, Details, Pair, Version, big_picture, items, jobs, lists, model, pictures, texts};
use crate::collection::{Collection, Route};
use crate::format;
use crate::library::describe::part_name;
use crate::library::item::Purpose;

pub fn connect(app: &Rc<App>) {
    app.window
        .set_details_height(app.settings.borrow().details_height);
    let this = app.clone();
    app.window.on_details_resized(move || {
        this.settings.borrow_mut().details_height = this.window.get_details_height();
        this.save_settings();
    });

    let details = app.window.global::<Details>();
    let this = app.clone();
    details.on_act(move || {
        if let Some(position) = this.selected.get() {
            jobs::install_or_remove(&this, position);
        }
    });
    let this = app.clone();
    details.on_act_family(move || {
        if let (Some(collection), Some(position)) = (this.collection(), this.selected.get()) {
            jobs::install(&this, collection.versions(position).to_vec());
        }
    });
    let this = app.clone();
    details.on_open(move |id| select(&this, id as usize));
    let this = app.clone();
    details.on_show_photo(move |at| {
        this.photo_at.set(at as usize);
        show(&this);
    });
    let this = app.clone();
    details.on_toggle_list(move |name| lists::toggle_selected(&this, &name));
}

pub fn select(app: &Rc<App>, position: usize) {
    if app.selected.get() != Some(position) {
        app.selected.set(Some(position));
        app.photo_at.set(0);
    }
    app.window.global::<Details>().set_hidden(false);
    show(app);
    items::show_selected(app);
}

pub fn show(app: &Rc<App>) {
    let details = app.window.global::<Details>();
    let (Some(collection), Some(position)) = (app.collection(), app.selected.get()) else {
        details.set_shown(false);
        return;
    };
    let item = collection.item(position);
    details.set_shown(true);
    details.set_name(
        if item.name.is_empty() {
            "No name"
        } else {
            &item.name
        }
        .into(),
    );
    let author = match item.author.as_str() {
        "" => String::new(),
        author => format!("by {author}"),
    };
    let facts = [&item.kind, &item.country, &item.period, &author];
    let facts: Vec<&str> = facts
        .into_iter()
        .map(String::as_str)
        .filter(|fact| !fact.is_empty())
        .collect();
    details.set_facts(facts.join(", ").into());

    show_photo(app, &collection, position);
    show_action(app, &collection, position);
    details.set_tested(collection.tested_text(position).into());
    details.set_repaired(collection.repaired_text(position).into());
    details.set_warnings(texts(collection.warnings(position)));
    show_route(app, &collection, position);
    show_parts(app, &collection, position);
    show_lists(app, &collection, position);
    show_stored_details(app, &collection, position);
    show_versions(app, &collection, position);
    big_picture::show(app, &collection, position);
}

fn show_photo(app: &App, collection: &Collection, position: usize) {
    let details = app.window.global::<Details>();
    let item = collection.item(position);
    let photo = collection.photos.of(item.id.id);
    let map = collection.photos.map_of(item.id.id);
    let names: Vec<&str> = [(photo, "Photo"), (map, "Map")]
        .into_iter()
        .filter_map(|(path, name)| path.map(|_| name))
        .collect();
    details.set_photo_names(texts(names.iter().map(|name| name.to_string())));
    details.set_photo_at(app.photo_at.get() as i32);

    let paths: Vec<_> = [photo, map].into_iter().flatten().collect();
    let path = paths.get(app.photo_at.get());
    let picture = path
        .and_then(|path| std::fs::read(path).ok())
        .map(|bytes| pictures::to_image(&bytes));
    details.set_photo(picture.unwrap_or_else(|| stored_picture(collection, position)));
}

/// The small picture, for items without a photo. Scenarios borrow the one of
/// their route.
fn stored_picture(collection: &Collection, position: usize) -> Image {
    let load = |position: usize| {
        let key = collection.item(position).key;
        collection.library.database.picture(key).ok().flatten()
    };
    let picture = load(position).or_else(|| match collection.route(position) {
        Some(Route::InCollection(route)) => load(*route),
        _ => None,
    });
    picture
        .map(|bytes| pictures::to_image(&bytes))
        .unwrap_or_default()
}

pub fn show_action(app: &App, collection: &Collection, position: usize) {
    let details = app.window.global::<Details>();
    let id = collection.item(position).id.id;
    let installed = app.installed.borrow();
    let is_wanted = installed.is_wanted(id);

    let text = if is_wanted {
        "Remove".to_string()
    } else if let Some(state) = app.jobs.borrow().state_of(position) {
        state
    } else {
        let plan = jobs::plan(collection, &installed, &[position]);
        match plan.size {
            0 => app.verb().to_string(), // it came along with something else
            size => format!("{} ({})", app.verb(), format::size(size)),
        }
    };
    let is_waiting = app.jobs.borrow().is_waiting(position);
    details.set_action(text.into());
    details.set_can_act(!is_waiting);
    details.set_is_go(!is_wanted && !is_waiting);
    details.set_is_installed(is_wanted || installed.has(id));
    details.set_installed_text(format!("{}.", app.past()).into());
}

fn show_route(app: &App, collection: &Collection, position: usize) {
    let details = app.window.global::<Details>();
    let id = match collection.route(position) {
        Some(Route::InCollection(route)) => *route as i32,
        _ => -1,
    };
    details.set_runs_on(collection.route_name(position).into());
    details.set_runs_on_id(id);
    let jobs = collection.jobs(position);
    details.set_jobs_title(format!("{} on this route", format::count(jobs.len(), "job")).into());
    let pair = |&job: &usize| Pair {
        name: collection.item(job).name.as_str().into(),
        value: collection.item(job).kind.as_str().into(),
        id: job as i32,
        done: false,
    };
    details.set_jobs(model(jobs.iter().map(pair).collect()));
}

fn show_parts(app: &App, collection: &Collection, position: usize) {
    let details = app.window.global::<Details>();
    let installed = app.installed.borrow();
    let parts = collection
        .catalogue
        .parts_of(&[position], &collection.repairs);
    let there = parts
        .items
        .iter()
        .filter(|&&part| installed.has(collection.item(part).id.id))
        .count();
    let mut title = format!("Dependencies ({}", format::number(parts.items.len()));
    if there > 0 {
        title += &format!(", {there} already {}", app.past().to_lowercase());
    }
    title.push(')');
    details.set_parts_title(title.into());
    // ponytail: only the first 300 parts are listed. Routes can need over 1,000,
    // and this list is not one that only draws what is visible.
    let pair = |&part: &usize| {
        let item = collection.item(part);
        Pair {
            name: if item.name.is_empty() {
                item.id.to_string().into()
            } else {
                item.name.as_str().into()
            },
            value: part_name(item.section, &item.kind).into(),
            id: part as i32,
            done: installed.has(item.id.id),
        }
    };
    let mut lines: Vec<Pair> = parts.items.iter().take(300).map(pair).collect();
    if parts.items.len() > 300 {
        lines.push(line(&format!("and {} more", parts.items.len() - 300), ""));
    }
    details.set_parts(model(lines));

    let (missing, _) = collection.missing(position);
    let title = format!("Missing dependencies ({})", format::number(missing.len()));
    details.set_missing_title(title.into());
    let lines = missing.iter().take(300).map(|(id, purpose)| {
        let purpose = if *purpose == Purpose::Other {
            ""
        } else {
            purpose.text()
        };
        line(&format!("KUID {id}"), purpose)
    });
    details.set_missing(model(lines.collect()));
}

fn show_lists(app: &App, collection: &Collection, position: usize) {
    let details = app.window.global::<Details>();
    let id = collection.item(position).id;
    let lists = collection.lists.borrow();
    let pair = |list: &crate::library::lists::List| Pair {
        name: list.name.as_str().into(),
        done: list.contains(id),
        ..line("", "")
    };
    details.set_lists(model(lists.iter().map(pair).collect()));
    details.set_can_change_lists(collection.library.read_only.is_none());
}

/// What only the database knows.
fn show_stored_details(app: &App, collection: &Collection, position: usize) {
    let details = app.window.global::<Details>();
    let item = collection.item(position);
    let stored = collection.library.database.details(item.key);
    let (description, file) = match stored {
        Ok(stored) if stored.place.is_empty() => (stored.description, stored.file),
        Ok(stored) => (
            stored.description,
            format!("{} in {}", stored.place, stored.file),
        ),
        Err(error) => (error.to_string(), String::new()),
    };
    details.set_about(description.into());
    let mut technical = vec![
        line("KUID", &item.id.to_string()),
        line("File", &file),
        line("Size without dependencies", &format::size(item.size)),
    ];
    if item.build > 0.0 {
        technical.push(line("Trainz build", &item.build.to_string()));
    }
    details.set_technical(model(technical));
}

fn show_versions(app: &App, collection: &Collection, position: usize) {
    let details = app.window.global::<Details>();
    let versions = collection.versions(position);
    let family = &collection.item(position).family;
    let installed = app.installed.borrow();
    let is_wanted = |position: usize| installed.is_wanted(collection.item(position).id.id);
    let left: Vec<usize> = versions
        .iter()
        .copied()
        .filter(|&version| !is_wanted(version))
        .collect();
    let at = versions
        .iter()
        .position(|&version| version == position)
        .unwrap_or(0);

    details.set_family(family.as_str().into());
    details.set_version_count(format!("{} of {} versions", at + 1, versions.len()).into());
    let mut action = String::new();
    let mut done = String::new();
    if left.is_empty() {
        done = format!("All {}", app.past().to_lowercase());
    } else if !versions.is_empty() && app.destination.borrow().is_some() {
        let which = if left.len() < versions.len() {
            "the other"
        } else {
            "all"
        };
        let size = format::size(jobs::plan(collection, &installed, &left).size);
        action = format!("{} {which} {} ({size})", app.verb(), left.len());
    }
    details.set_family_action(action.into());
    details.set_family_done(done.into());
    let version = |&other: &usize| {
        let name = &collection.item(other).name;
        let without_family = name
            .get(family.len()..)
            .filter(|_| name.to_lowercase().starts_with(&family.to_lowercase()));
        let short = without_family.unwrap_or(name).trim_matches([' ', '-', '_']);
        film_version(
            app,
            collection,
            other,
            position,
            if short.is_empty() { name } else { short },
        )
    };
    details.set_versions(model(versions.iter().map(version).collect()));
    details.set_version_at(at as i32);
}

/// One picture in the strip at the bottom.
pub fn film_version(
    app: &App,
    collection: &Collection,
    position: usize,
    selected: usize,
    name: &str,
) -> Version {
    let item = collection.item(position);
    Version {
        id: position as i32,
        name: name.into(),
        picture: app.pictures.get(item.key),
        current: position == selected,
        installed: app.installed.borrow().is_wanted(item.id.id),
    }
}

/// The strip shows small pictures too, and they may come in later.
pub fn picture_arrived(app: &Rc<App>, key: i64) {
    let (Some(collection), Some(position)) = (app.collection(), app.selected.get()) else {
        return;
    };
    let versions = collection.versions(position);
    if versions
        .iter()
        .any(|&version| collection.item(version).key == key)
    {
        show_versions(app, &collection, position);
    } else if app.window.get_big_open() {
        big_picture::show(app, &collection, position);
    }
}

fn line(name: &str, value: &str) -> Pair {
    Pair {
        name: name.into(),
        value: value.into(),
        id: -1,
        done: false,
    }
}
