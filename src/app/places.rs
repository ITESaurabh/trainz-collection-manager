//! Choosing and opening collections and games.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::thread;

use slint::ComponentHandle;

use super::{App, Found, Page, Pages, Place, items, jobs, model, on_ui, scanning};
use crate::browse::View;
use crate::collection::Collection;
use crate::error::Result;
use crate::games::trs2004::Trs2004;
use crate::install::Destination;
use crate::library::Library;
use crate::library::describe::Section;
use crate::library::item::Item;
use crate::settings::Target;

pub fn connect(app: &Rc<App>) {
    let pages = app.window.global::<Pages>();
    let this = app.clone();
    pages.on_find_collection(move || {
        let window = rfd::FileDialog::new().set_title("Choose the folder with your addons");
        if let Some(folder) = window.pick_folder() {
            add_collection(&this, &folder);
        }
    });
    let this = app.clone();
    pages.on_use_collection(move |id| {
        let folder = this.settings.borrow().collections.get(id as usize).cloned();
        if let Some(folder) = folder {
            close_pages(&this);
            open_collection(&this, &folder);
        }
    });
    let this = app.clone();
    pages.on_forget_collection(move |id| forget_collection(&this, id as usize));
    let this = app.clone();
    pages.on_scan_again(move || {
        close_pages(&this);
        scanning::start(&this);
    });
    let this = app.clone();
    pages.on_find_game(move || {
        let window = rfd::FileDialog::new().set_title("Choose the folder of TRS2004");
        if let Some(folder) = window.pick_folder() {
            add_game(&this, &folder);
        }
    });
    let this = app.clone();
    pages.on_use_game(move |id| {
        let folder = this.settings.borrow().games.get(id as usize).cloned();
        if let Some(folder) = folder {
            choose_target(&this, Target::Game(folder));
        }
    });
    let this = app.clone();
    pages.on_forget_game(move |id| forget_game(&this, id as usize));
    let this = app.clone();
    pages.on_use_no_game(move || {
        if this.settings.borrow().save_folder.is_some() || pick_save_folder(&this) {
            choose_target(&this, Target::SaveFolder);
        }
    });
    let this = app.clone();
    pages.on_choose_save_folder(move || {
        if pick_save_folder(&this) && this.settings.borrow().target == Target::SaveFolder {
            open_target(&this);
            this.show_all();
        }
    });
}

pub fn close_pages(app: &App) {
    app.window.global::<Pages>().set_open(Page::None);
}

/// The last part of a path, for showing.
pub fn name_of(folder: &Path) -> String {
    let name = folder.file_name().unwrap_or(folder.as_os_str());
    name.to_string_lossy().into_owned()
}

// Collections

pub fn open_last_collection(app: &Rc<App>) {
    let folder = app.settings.borrow().collection.clone();
    match folder {
        Some(folder) => open_collection(app, &folder),
        None => {
            app.show_all();
            if app.settings.borrow().target == Target::Undecided {
                show_games(app, true);
            }
        }
    }
}

/// Reads the collection in the background: on a hard disk this can take long,
/// and the window has to show up right away.
pub fn open_collection(app: &Rc<App>, folder: &Path) {
    if app.opening.borrow().as_deref() == Some(folder) {
        return;
    }
    jobs::cancel(app);
    app.scan.borrow().cancel();
    // The old one has to be let go first, in case it is the same one.
    app.set_collection(None);
    app.pictures.use_database(None);
    *app.message.borrow_mut() = String::new();
    *app.opening.borrow_mut() = Some(folder.to_path_buf());
    items::open_view(app, View::Section(Section::Trains), "");

    let folder = folder.to_path_buf();
    thread::spawn(move || {
        let result = Library::open(&folder).and_then(|library| {
            let items = library.database.items()?;
            Ok((library, items))
        });
        on_ui(move |app| opened(app, &folder, result));
    });
}

fn opened(app: &Rc<App>, folder: &Path, result: Result<(Library, Vec<Item>)>) {
    if app.opening.borrow().as_deref() != Some(folder) {
        return; // another one was chosen in the meantime
    }
    app.opening.take();
    let result = result.and_then(|(library, items)| Collection::new(Rc::new(library), items));
    match result {
        Ok(collection) => {
            app.pictures
                .use_database(Some(collection.library.folder.database()));
            if let Some(reason) = &collection.library.read_only {
                *app.message.borrow_mut() = reason.to_string();
            }
            let is_read_only = collection.library.read_only.is_some();
            app.set_collection(Some(Rc::new(collection)));
            app.settings.borrow_mut().collection = Some(folder.to_path_buf());
            app.save_settings();
            if !is_read_only {
                scanning::start(app);
            }
        }
        Err(error) => *app.message.borrow_mut() = error.to_string(),
    }
    show_problems(app);
    app.show_all();
}

pub fn add_collection(app: &Rc<App>, folder: &Path) {
    let folder = folder.to_path_buf();
    {
        let mut settings = app.settings.borrow_mut();
        if !settings.collections.contains(&folder) {
            settings.collections.push(folder.clone());
        }
    }
    close_pages(app);
    open_collection(app, &folder);
}

fn forget_collection(app: &Rc<App>, id: usize) {
    let folder = app.settings.borrow_mut().collections.remove(id);
    app.opening
        .borrow_mut()
        .take_if(|opening| *opening == folder);
    if app.settings.borrow().collection.as_ref() == Some(&folder) {
        jobs::cancel(app);
        app.scan.borrow().cancel();
        app.settings.borrow_mut().collection = None;
        app.set_collection(None);
        app.selected.set(None);
        app.pictures.use_database(None);
        app.show_all();
    }
    app.save_settings();
    show_places(app);
}

pub fn show_collections(app: &Rc<App>) {
    show_places(app);
    show_problems(app);
    let pages = app.window.global::<Pages>();
    let is_empty = app.settings.borrow().collections.is_empty();
    pages.set_open(if is_empty {
        Page::AddCollection
    } else {
        Page::Collections
    });
}

pub fn show_add_collection(app: &Rc<App>) {
    app.window.global::<Pages>().set_open(Page::AddCollection);
}

/// The files of the open collection that could not be read.
pub fn show_problems(app: &App) {
    let collection = app.collection();
    let problems = collection.map(|collection| collection.library.database.problems());
    let problems = problems.and_then(Result::ok).unwrap_or_default();
    let found = problems.into_iter().map(|(file, problem)| Found {
        name: file.into(),
        note: problem.into(),
        ..Found::default()
    });
    app.window
        .global::<Pages>()
        .set_problems(model(found.collect()));
}

// Games

pub fn show_games(app: &Rc<App>, is_first_start: bool) {
    if app.settings.borrow().games.is_empty() {
        let found = Trs2004::find_all().into_iter().map(|game| game.folder);
        app.settings.borrow_mut().games = found.collect();
    }
    show_places(app);
    let pages = app.window.global::<Pages>();
    pages.set_first_start(is_first_start);
    pages.set_open(Page::Games);
}

fn add_game(app: &Rc<App>, folder: &Path) {
    if let Err(error) = Trs2004::open(folder) {
        close_pages(app);
        app.report(&error);
        return;
    }
    let folder = folder.to_path_buf();
    {
        let mut settings = app.settings.borrow_mut();
        if !settings.games.contains(&folder) {
            settings.games.push(folder.clone());
        }
    }
    choose_target(app, Target::Game(folder));
}

fn forget_game(app: &Rc<App>, id: usize) {
    let folder = app.settings.borrow_mut().games.remove(id);
    if app.settings.borrow().target == Target::Game(folder) {
        app.settings.borrow_mut().target = Target::Undecided;
        open_target(app);
        app.show_all();
    }
    app.save_settings();
    show_places(app);
}

fn pick_save_folder(app: &Rc<App>) -> bool {
    let window = rfd::FileDialog::new().set_title("Choose where to save the files");
    let Some(folder) = window.pick_folder() else {
        return false;
    };
    app.settings.borrow_mut().save_folder = Some(folder);
    app.save_settings();
    show_places(app);
    true
}

fn choose_target(app: &Rc<App>, target: Target) {
    app.settings.borrow_mut().target = target;
    app.save_settings();
    close_pages(app);
    open_target(app);
    app.show_all();
}

/// Opens the game or folder from the settings.
pub fn open_target(app: &Rc<App>) {
    let settings = app.settings.borrow().clone();
    *app.message.borrow_mut() = String::new();
    let destination = match settings.target {
        Target::Undecided => None,
        Target::SaveFolder => settings.save_folder.map(Destination::Folder),
        Target::Game(folder) => match Trs2004::open(&folder) {
            Ok(game) => Some(Destination::Game(game)),
            Err(error) => {
                *app.message.borrow_mut() = error.to_string();
                None
            }
        },
    };
    jobs::use_destination(app, destination);
}

/// Fills in the lists of collections and games.
pub fn show_places(app: &App) {
    let pages = app.window.global::<Pages>();
    let settings = app.settings.borrow();
    let count = app.collection().map(|collection| collection.shown.len());
    let collection = |(id, folder): (usize, &PathBuf)| {
        let is_open = settings.collection.as_ref() == Some(folder);
        let is_there = folder.is_dir();
        Place {
            id: id as i32,
            name: name_of(folder).into(),
            folder: folder.display().to_string().into(),
            note: match count {
                _ if !is_there => "Not found".into(),
                Some(count) if is_open => crate::format::count(count, "item").into(),
                _ => "".into(),
            },
            current: is_open,
            bad: !is_there,
        }
    };
    let collections = settings.collections.iter().enumerate().map(collection);
    pages.set_collections(model(collections.collect()));

    let game = |(id, folder): (usize, &PathBuf)| {
        let game = Trs2004::open(folder);
        let (note, bad) = match &game {
            Err(_) => ("Not found", true),
            Ok(_) => ("Ready", false),
        };
        Place {
            id: id as i32,
            name: "TRS2004".into(),
            folder: folder.display().to_string().into(),
            note: note.into(),
            current: settings.target == Target::Game(folder.clone()),
            bad,
        }
    };
    pages.set_games(model(settings.games.iter().enumerate().map(game).collect()));
    let save_folder = settings.save_folder.as_ref();
    let save_folder = save_folder.map(|folder| folder.display().to_string());
    pages.set_save_folder(save_folder.unwrap_or_default().into());
}
