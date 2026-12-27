//! The bar at the top.

use std::rc::Rc;

use slint::ComponentHandle;

use super::{App, Header, Way, jobs, pages, places};
use crate::format;
use crate::install::Destination;

pub fn connect(app: &Rc<App>) {
    let header = app.window.global::<Header>();
    let this = app.clone();
    header.on_choose_collection(move || places::show_collections(&this));
    let this = app.clone();
    header.on_choose_game(move || places::show_games(&this, false));
    let this = app.clone();
    header.on_start(move || start(&this));
    let this = app.clone();
    header.on_cancel(move || {
        this.scan.borrow().cancel();
        jobs::cancel(&this);
    });
    let this = app.clone();
    header.on_dismiss(move || this.say(""));
    let this = app.clone();
    app.window.on_open_target_folder(move || open_target(&this));
}

pub fn show(app: &Rc<App>) {
    show_ends(app);
    show_message(app);
}

fn show_ends(app: &Rc<App>) {
    let header = app.window.global::<Header>();
    let open = app.collection();
    let open = open.map(|collection| collection.library.folder.collection.clone());
    match open.or(app.opening.borrow().clone()) {
        Some(folder) => {
            header.set_collection_name(places::name_of(&folder).into());
            header.set_collection_folder(folder.display().to_string().into());
        }
        None => {
            header.set_collection_name("None yet".into());
            header.set_collection_folder("Click to add one".into());
        }
    }
    let destination = app.destination.borrow();
    let (label, name, folder) = match &*destination {
        Some(Destination::Game(game)) => ("Game", "TRS2004", game.folder.display().to_string()),
        Some(Destination::Folder(folder)) => ("Save to", "A folder", folder.display().to_string()),
        None => ("Game", "None yet", "Click to choose one".to_string()),
    };
    header.set_target_label(label.into());
    header.set_target_name(name.into());
    header.set_target_folder(folder.into());
    header.set_saves_to_folder(app.saves_to_folder());

    // TRS2004 has to stay closed while files are copied.
    let is_running = app.game_running.get();
    let text = match (app.saves_to_folder(), is_running) {
        (true, _) => "Open",
        (false, true) => "Running",
        (false, false) => "Start",
    };
    let is_busy = app.jobs.borrow().is_busy();
    let can_start = destination.is_some() && (app.saves_to_folder() || !(is_running || is_busy));
    header.set_start_text(text.into());
    header.set_can_start(can_start);
}

/// Shows the most important thing that is going on: a scan, an install, the
/// last message, or else the number of installed items.
fn show_message(app: &Rc<App>) {
    let header = app.window.global::<Header>();
    let set = |way, progress: f32, strong: &str, message: &str, cancel, dismiss| {
        header.set_way(way);
        header.set_progress(progress);
        header.set_strong(strong.into());
        header.set_message(message.into());
        header.set_can_cancel(cancel);
        header.set_can_dismiss(dismiss);
    };
    if app.opening.borrow().is_some() {
        set(Way::Busy, 0.0, "Opening your collection", "", false, false);
        return;
    }
    if let Some((text, done)) = app.scan.borrow().status() {
        set(Way::Busy, done, &text, "", true, false);
        return;
    }
    if app.jobs.borrow().is_reading {
        set(
            Way::Busy,
            0.0,
            "Looking at what is installed",
            "",
            false,
            false,
        );
        return;
    }
    if let Some(status) = jobs::status(app) {
        let way = if status.is_blocked {
            Way::Stopped
        } else {
            Way::Busy
        };
        set(way, status.done, &status.strong, &status.text, true, false);
        return;
    }
    if app.is_looking_into_files.get() {
        set(Way::Busy, 0.0, "Looking into the files", "", false, false);
        return;
    }
    let message = app.message.borrow();
    if !message.is_empty() {
        set(Way::Calm, 0.0, "", &message, false, true);
        return;
    }
    let count = app.installed.borrow().record.wanted.len();
    let installed = format!(
        "{} {}",
        format::count(count, "item"),
        app.past().to_lowercase()
    );
    let text = match &*app.destination.borrow() {
        _ if app.collection.borrow().is_none() => "Add a collection to begin".to_string(),
        None => "Choose a game to install items".to_string(),
        Some(Destination::Folder(_)) => {
            format!("Saves an item with all its dependencies. {installed}")
        }
        Some(Destination::Game(_)) => installed,
    };
    set(Way::Calm, 0.0, "", &text, false, false);
}

fn start(app: &Rc<App>) {
    let destination = app.destination.borrow().clone();
    match destination {
        Some(Destination::Folder(_)) => open_target(app),
        Some(Destination::Game(game)) => {
            let command = app.settings.borrow().start_command.clone();
            if !cfg!(windows) && command.trim().is_empty() {
                app.say("First enter the command that starts the game, in Settings.");
                pages::show_settings(app);
                return;
            }
            match game.start(&command) {
                Ok(()) => app.say("TRS2004 is starting."),
                Err(error) => app.report(&error),
            }
        }
        None => places::show_games(app, false),
    }
}

fn open_target(app: &Rc<App>) {
    let folder = match &*app.destination.borrow() {
        Some(Destination::Game(game)) => Some(game.folder.clone()),
        Some(Destination::Folder(folder)) => Some(folder.clone()),
        None => None,
    };
    match folder {
        Some(folder) => pages::open_outside(&folder.display().to_string()),
        None => places::show_games(app, false),
    }
}
