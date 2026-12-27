//! Adding addon files to the collection. You see what is in them first.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::thread;
use std::time::Duration;

use slint::winit_030::{EventResult, WinitWindowAccessor, winit::event::WindowEvent};
use slint::{ComponentHandle, Timer};

use super::pages::{ResultPage, apply_text_size, show_result};
use super::{
    App, Found, Page, Pages, details, header, jobs, lists, on_ui, pictures, places, scanning,
};
use crate::collection::Collection;
use crate::error::Result;
use crate::format;
use crate::id::VersionId;
use crate::library::item::Purpose;
use crate::library::new_item::NewItem;
use crate::library::{ADDED_FOLDER, DATA_FOLDER};
use crate::parts::Found as Where;
use crate::read::{Next, find_sources};

pub fn connect(app: &Rc<App>) {
    let pages = app.window.global::<Pages>();
    let this = app.clone();
    pages.on_choose_files(move || {
        let window = rfd::FileDialog::new()
            .set_title("Choose addon files")
            .add_filter("Addons and archives", &["cdp", "zip", "rar", "7z"]);
        if let Some(files) = window.pick_files() {
            look_into(&this, files);
        }
    });
    let this = app.clone();
    pages.on_choose_list(move || {
        let window = rfd::FileDialog::new()
            .set_title("Choose a list")
            .add_filter("List", &["txt"]);
        if let Some(file) = window.pick_file() {
            lists::open_shared(&this, &file);
        }
    });

    let dropped: Rc<RefCell<Vec<PathBuf>>> = Rc::default();
    let this = app.clone();
    app.window.window().on_winit_window_event(move |_, event| {
        match event {
            WindowEvent::DroppedFile(path) => {
                // Files arrive one by one, so wait a moment for the others.
                dropped.borrow_mut().push(path.clone());
                let (this, dropped) = (this.clone(), dropped.clone());
                Timer::single_shot(Duration::from_millis(100), move || {
                    files_dropped(&this, dropped.take());
                });
            }
            // The window is new, or it moved to another screen.
            WindowEvent::ScaleFactorChanged { .. } | WindowEvent::Resized(_) => {
                let this = this.clone();
                Timer::single_shot(Duration::ZERO, move || apply_text_size(&this));
            }
            _ => {}
        }
        EventResult::Propagate
    });
}

/// What is dropped decides what happens, so it does not matter which page is
/// open.
pub fn files_dropped(app: &Rc<App>, paths: Vec<PathBuf>) {
    let [first, ..] = &paths[..] else { return };
    let page = app.window.global::<Pages>().get_open();
    let is_list = first
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("txt"));
    if first.is_dir() && (page == Page::AddCollection || app.collection().is_none()) {
        places::add_collection(app, first);
    } else if is_list && paths.len() == 1 {
        lists::open_shared(app, first);
    } else {
        look_into(app, paths);
    }
}

/// One addon that was found in the new files. `None` if the file is not one.
struct Seen {
    file: String,
    item: std::result::Result<NewItem, String>,
}

fn look_into(app: &Rc<App>, paths: Vec<PathBuf>) {
    let Some(collection) = app.collection() else {
        app.say("Add a collection first.");
        return;
    };
    if let Some(reason) = &collection.library.read_only {
        places::close_pages(app);
        app.report(reason);
        return;
    }
    places::close_pages(app);
    app.is_looking_into_files.set(true);
    header::show(app);
    thread::spawn(move || {
        let seen: Vec<Seen> = paths.iter().flat_map(|path| read_all(path)).collect();
        on_ui(move |app| show_seen(app, paths, seen));
    });
}

fn read_all(path: &Path) -> Vec<Seen> {
    let mut seen = Vec::new();
    let file = places::name_of(path);
    let sources = find_sources(path, DATA_FOLDER);
    for (path, error) in sources.problems {
        seen.push(Seen {
            file: places::name_of(&path),
            item: Err(error.to_string()),
        });
    }
    for source in sources.found {
        source.read(&|_| Next::Continue, &mut |place, found| {
            let item = found.and_then(|addon| NewItem::from_addon(&addon, place));
            seen.push(Seen {
                file: places::name_of(&source.path),
                item: item.map_err(|error| error.to_string()),
            });
            Next::Continue
        });
    }
    if seen.is_empty() {
        seen.push(Seen {
            file,
            item: Err("Not an addon, skipped".to_string()),
        });
    }
    seen
}

fn show_seen(app: &Rc<App>, paths: Vec<PathBuf>, seen: Vec<Seen>) {
    app.is_looking_into_files.set(false);
    let Some(collection) = app.collection() else {
        return;
    };
    *app.message.borrow_mut() = String::new();
    header::show(app);

    let ids: Vec<VersionId> = seen
        .iter()
        .filter_map(|seen| Some(seen.item.as_ref().ok()?.id))
        .collect();
    let mut new = Vec::new();
    let mut complete = Vec::new();
    let mut lines = Vec::new();
    for Seen { file, item } in &seen {
        let item = match item {
            Ok(item) => item,
            Err(problem) => {
                lines.push(Found {
                    name: file.as_str().into(),
                    state: problem.as_str().into(),
                    ..Found::default()
                });
                continue;
            }
        };
        let is_known = collection
            .catalogue
            .items
            .iter()
            .any(|known| known.id == item.id);
        let lacks = missing_part(&collection, item, &ids);
        let state = match (is_known, lacks) {
            (true, _) => "You already have this one".to_string(),
            (false, Some(part)) => {
                format!("New, but its {part} could not be found. TRS2004 would not show it")
            }
            (false, None) => "New".to_string(),
        };
        if !is_known {
            new.push(item.id);
            if lacks.is_none() {
                complete.push(item.id);
            }
        }
        let picture = item.picture.as_ref();
        lines.push(Found {
            picture: picture
                .map(|bytes| pictures::to_image(bytes))
                .unwrap_or_default(),
            name: if item.name.is_empty() {
                "No name"
            } else {
                &item.name
            }
            .into(),
            note: format!("{}, {file}", item.kind).into(),
            state: state.into(),
            good: !is_known && lacks.is_none(),
            bad: !is_known && lacks.is_some(),
        });
    }

    let can_install = !complete.is_empty() && app.destination.borrow().is_some();
    let which = match complete.len() == new.len() {
        true => "them".to_string(),
        false => format!("the {} complete ones", complete.len()),
    };
    show_result(
        app,
        ResultPage {
            title: "Add addon files".to_string(),
            text: match new.len() {
                0 => "There is nothing new in these files.".to_string(),
                count => format!(
                    "{} in {}.",
                    format::count(count, "new addon"),
                    format::count(paths.len(), "file")
                ),
            },
            found: lines,
            tick: if can_install {
                format!("Also {} {which}", app.verb().to_lowercase())
            } else {
                String::new()
            },
            action: match new.len() {
                0 => String::new(),
                count => format!("Add {}", format::count(count, "addon")),
            },
            on_action: Some(Box::new(move |app, install| {
                let install = if install && can_install {
                    complete
                } else {
                    Vec::new()
                };
                add(app, &paths, install);
            })),
            second: String::new(),
            on_second: None,
        },
    );
}

/// A part TRS2004 cannot do without, and that is not in the new files either.
fn missing_part(
    collection: &Collection,
    item: &NewItem,
    new: &[VersionId],
) -> Option<&'static str> {
    let is_missing = |need: &&crate::library::item::Need| {
        need.purpose != Purpose::Other
            && collection.catalogue.find(need.id) == Where::Nowhere
            && !new.iter().any(|id| id.id == need.id)
    };
    let is_train = item.section == crate::library::describe::Section::Trains;
    let need = item.needs.iter().find(is_missing).filter(|_| is_train);
    need.map(|need| need.purpose.text())
}

/// Copies the files into the collection and reads them.
fn add(app: &Rc<App>, paths: &[PathBuf], install: Vec<VersionId>) {
    let Some(collection) = app.collection() else {
        return;
    };
    let folder = collection.library.folder.collection.join(ADDED_FOLDER);
    for path in paths {
        if let Err(error) = copy_into(path, &folder) {
            app.report(&error);
            return;
        }
    }
    let after = Box::new(move |app: &Rc<App>| {
        let Some(collection) = app.collection() else {
            return;
        };
        let positions: Vec<usize> = install
            .iter()
            .filter_map(|id| collection.position_of(id.id))
            .collect();
        if let Some(&first) = positions.first() {
            details::select(app, first);
        }
        jobs::install(app, positions);
    });
    scanning::start_then(app, Some(after));
}

/// Never replaces a file that is there already.
fn copy_into(path: &Path, folder: &Path) -> Result<()> {
    fs::create_dir_all(folder)?;
    let name = places::name_of(path);
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if path.is_file() => (stem.to_string(), format!(".{extension}")),
        _ => (name.clone(), String::new()),
    };
    let others = (2..).map(|number| folder.join(format!("{stem} ({number}){extension}")));
    let mut names = [folder.join(&name)].into_iter().chain(others);
    let target = names
        .find(|target| !target.exists())
        .expect("there is always a next number");
    if path.is_dir() {
        copy_folder(path, &target)
    } else {
        fs::copy(path, target)?;
        Ok(())
    }
}

fn copy_folder(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_folder(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}
