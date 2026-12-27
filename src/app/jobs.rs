//! Installing and removing, one item after the other, while you go on
//! browsing.

use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use super::{App, details, header, items, on_ui, places, side};
use crate::collection::Collection;
use crate::error::{Error, Result};
use crate::format;
use crate::games::trs2004::Trs2004;
use crate::id::ItemId;
use crate::install::add::{Job, Plan, Step};
use crate::install::remove::Removal;
use crate::install::{Destination, Installed};

#[derive(Default)]
pub struct Jobs {
    /// Positions in the catalogue. The first one is being installed now.
    queue: VecDeque<usize>,
    running: Option<Running>,
    /// The name of the item that is being removed.
    removing: Option<String>,
    /// What is installed is not known yet.
    pub is_reading: bool,
}

struct Running {
    thread: JoinHandle<()>,
    step: Step,
    done: f32,
    parts: usize,
    cancelled: Arc<AtomicBool>,
}

/// For the bar at the top.
pub struct Status {
    pub is_blocked: bool,
    pub done: f32,
    pub strong: String,
    pub text: String,
}

impl Jobs {
    pub fn is_busy(&self) -> bool {
        self.running.is_some() || self.removing.is_some() || self.is_reading
    }

    pub fn is_waiting(&self, position: usize) -> bool {
        self.queue.contains(&position)
    }

    /// What the button of an item says while it is in the queue.
    pub fn state_of(&self, position: usize) -> Option<String> {
        let is_first = self.queue.front() == Some(&position);
        match &self.running {
            Some(running) if is_first => Some(step_text(running.step)),
            _ => self.is_waiting(position).then(|| "Waiting".to_string()),
        }
    }

    /// Also true for a moment after `cancel`.
    pub fn is_working(&self) -> bool {
        self.running
            .as_ref()
            .is_some_and(|running| !running.thread.is_finished())
    }

    pub fn cancel(&self) {
        if let Some(running) = &self.running {
            running.cancelled.store(true, Ordering::Relaxed);
        }
    }
}

fn step_text(step: Step) -> String {
    match step {
        Step::FindingParts => "Resolving dependencies".into(),
        Step::Opening(percent) => format!("Opening the archive ({percent}%)"),
        Step::Unpacking => "Unpacking".into(),
        Step::Repairing => "Repairing".into(),
        Step::Copying => "Copying to the game".into(),
    }
}

pub fn plan(collection: &Collection, installed: &Installed, wanted: &[usize]) -> Plan {
    Plan::new(
        &collection.catalogue,
        &collection.repairs,
        installed,
        wanted,
    )
}

pub fn status(app: &App) -> Option<Status> {
    let jobs = app.jobs.borrow();
    if let Some(name) = &jobs.removing {
        return Some(Status {
            is_blocked: false,
            done: 0.0,
            strong: "Removing:".into(),
            text: name.clone(),
        });
    }
    let collection = app.collection()?;
    let first = *jobs.queue.front()?;
    let name = &collection.item(first).name;
    let Some(running) = &jobs.running else {
        return Some(Status {
            is_blocked: true,
            done: 0.0,
            strong: "TRS2004 is running. Close it and this continues by itself.".into(),
            text: format!("{} waiting.", format::count(jobs.queue.len(), "item")),
        });
    };
    let mut text = name.clone();
    if running.parts > 0 {
        text += &format!(" and {}", format::count(running.parts, "dependency"));
    }
    if jobs.queue.len() > 1 {
        text += &format!(", {} more waiting", jobs.queue.len() - 1);
    }
    Some(Status {
        is_blocked: false,
        done: running.done,
        strong: format!("{}:", step_text(running.step)),
        text,
    })
}

pub fn install_or_remove(app: &Rc<App>, position: usize) {
    let Some(collection) = app.collection() else {
        return;
    };
    let is_wanted = app
        .installed
        .borrow()
        .is_wanted(collection.item(position).id.id);
    if is_wanted {
        ask_remove(app, &collection, position);
    } else {
        install(app, vec![position]);
    }
}

pub fn install(app: &Rc<App>, positions: Vec<usize>) {
    let Some(collection) = app.collection() else {
        return;
    };
    if app.destination.borrow().is_none() {
        places::show_games(app, false);
        return;
    }
    {
        let installed = app.installed.borrow();
        let mut jobs = app.jobs.borrow_mut();
        for position in positions {
            let is_wanted = installed.is_wanted(collection.item(position).id.id);
            if !is_wanted && !jobs.is_waiting(position) {
                jobs.queue.push_back(position);
            }
        }
    }
    start_next(app);
    show_change(app);
}

/// Takes everything out of the queue. An item that is already being copied is
/// left as it was before.
pub fn cancel(app: &Rc<App>) {
    app.jobs.borrow().cancel();
    let mut jobs = app.jobs.borrow_mut();
    let running = jobs.running.is_some();
    jobs.queue.truncate(if running { 1 } else { 0 });
    drop(jobs);
    show_change(app);
}

fn start_next(app: &Rc<App>) {
    let is_ready = !app.jobs.borrow().is_busy() && !app.game_running.get();
    let first = app.jobs.borrow().queue.front().copied();
    let destination = app.destination.borrow().clone();
    let (true, Some(position), Some(destination), Some(collection)) =
        (is_ready, first, destination, app.collection())
    else {
        return;
    };
    let plan = plan(&collection, &app.installed.borrow(), &[position]);
    let job = Job::new(
        &plan,
        collection.item(position).id,
        &collection.catalogue,
        &collection.repairs,
        &collection.library.database,
        &collection.library.folder.collection,
        destination.clone(),
    );
    let job = match job {
        Ok(job) => job,
        Err(error) => return finished(app, &destination, Err(error)),
    };
    let cancelled = Arc::new(AtomicBool::new(false));
    let to_cancel = cancelled.clone();
    let thread = thread::spawn(move || {
        let report = |step, done| on_ui(move |app| progress(app, step, done));
        let result = job.run(&report, &cancelled);
        let result = result.and_then(|()| Installed::read(&destination));
        on_ui(move |app| finished(app, &destination, result));
    });
    app.jobs.borrow_mut().running = Some(Running {
        thread,
        step: Step::FindingParts,
        done: 0.0,
        parts: plan.to_copy.len().saturating_sub(1),
        cancelled: to_cancel,
    });
}

fn progress(app: &Rc<App>, step: Step, done: f32) {
    let mut jobs = app.jobs.borrow_mut();
    let first = jobs.queue.front().copied();
    if let Some(running) = &mut jobs.running {
        running.step = step;
        running.done = done;
    }
    drop(jobs);
    header::show(app);
    if let Some(collection) = app.collection()
        && app.selected.get() == first
        && let Some(first) = first
    {
        details::show_action(app, &collection, first);
    }
}

fn finished(app: &Rc<App>, destination: &Destination, result: Result<Installed>) {
    app.jobs.borrow_mut().running = None;
    if app.destination.borrow().as_ref() != Some(destination) {
        // Another game was chosen in the meantime.
        app.jobs.borrow_mut().queue.clear();
        show_change(app);
        return;
    }
    if let Err(Error::GameRunning) = result {
        // The item stays in the queue until the game is closed.
        app.game_running.set(true);
        show_change(app);
        return;
    }
    if let (Err(Error::GameProtected(_)), Destination::Game(game)) = (&result, destination)
        && cfg!(windows)
    {
        ask_permission(app, game.clone());
        return;
    }
    let position = app.jobs.borrow_mut().queue.pop_front();
    let name = match (app.collection(), position) {
        (Some(collection), Some(position)) => collection.item(position).name.clone(),
        _ => String::new(),
    };
    match result {
        Ok(installed) => {
            let before = app.installed.borrow().record.folders.len();
            let new = installed.record.folders.len().saturating_sub(before);
            app.set_installed(installed);
            let with = match new.saturating_sub(1) {
                0 => String::new(),
                parts => format!(" with {}", format::count(parts, "dependency")),
            };
            *app.message.borrow_mut() = format!("{name} {}{with}.", app.past().to_lowercase());
        }
        Err(Error::Cancelled) => *app.message.borrow_mut() = String::new(),
        Err(error) => *app.message.borrow_mut() = format!("{name} was not installed. {error}"),
    }
    start_next(app);
    show_change(app);
}

/// For a game in Program Files, which Windows protects.
fn ask_permission(app: &Rc<App>, game: Trs2004) {
    let Some(collection) = app.collection() else {
        return;
    };
    let waiting = app.jobs.borrow_mut().queue.split_off(0);
    // As ids, because positions change when the collection is read again.
    let waiting: Vec<ItemId> = waiting
        .into_iter()
        .map(|position| collection.item(position).id.id)
        .collect();
    *app.message.borrow_mut() = Error::GameProtected(game.folder.clone()).to_string();
    show_change(app);
    let text = format!(
        "Windows only lets administrators change files in {}.\n\nIf you allow it, Windows asks for permission once. After that, your Windows account can change the files in this folder, and installing works without asking again.",
        game.folder.display()
    );
    let action = Box::new(move |app: &Rc<App>| {
        app.say("Waiting for permission from Windows");
        thread::spawn(move || {
            let result = game.allow_changes();
            on_ui(move |app| match (result, app.collection()) {
                (Err(error), _) => app.report(&error),
                (Ok(()), Some(collection)) => {
                    app.say("");
                    let positions = waiting.iter().filter_map(|id| collection.position_of(*id));
                    install(app, positions.collect());
                }
                (Ok(()), None) => app.say(""),
            });
        });
    });
    app.ask(
        "Allow installing into this game?",
        &text,
        "Allow",
        "Not now",
        action,
    );
}

/// After anything that changes what is installed or waiting.
fn show_change(app: &Rc<App>) {
    let is_installed_view = app.query.borrow().view == crate::browse::View::Installed;
    if is_installed_view {
        items::show(app);
    } else {
        items::update_rows(app);
        details::show(app);
    }
    side::show(app);
    header::show(app);
}

fn ask_remove(app: &Rc<App>, collection: &Collection, position: usize) {
    let item = collection.item(position);
    let id = item.id.id;
    let Some(destination) = app.destination.borrow().clone() else {
        return;
    };
    let installed = app.installed.borrow().clone();
    let removal = Removal::new(&installed, id);
    let changed = removal.changed(&destination, &installed.record);

    let own_folder = item.id.folder_name();
    let parts = removal
        .folders
        .iter()
        .filter(|name| **name != own_folder)
        .count();
    let mut text = String::new();
    if parts > 0 {
        let (are, them) = if parts == 1 {
            ("is", "it")
        } else {
            ("are", "them")
        };
        text += &format!(
            "{} {are} removed as well, because nothing else uses {them}. ",
            format::count(parts, "dependency")
        );
    }
    if removal.staying > 0 {
        let (stay, them) = if removal.staying == 1 {
            ("stays", "it")
        } else {
            ("stay", "them")
        };
        text += &format!(
            "{} {stay}, because {} still uses {them}. ",
            format::count(removal.staying, "dependency"),
            removal.needed_by
        );
    }
    text += "You can install it again from your addon files at any time.";
    if !changed.is_empty() {
        text += &format!(
            "\n\nFiles in {} were changed after the install, and those changes will be lost: {}",
            format::count(changed.len(), "folder"),
            changed
                .iter()
                .take(5)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    let name = item.name.clone();
    let action = Box::new(move |app: &Rc<App>| {
        if app.jobs.borrow().is_busy() {
            app.say("Wait until the install is done, and then remove it.");
            return;
        }
        app.jobs.borrow_mut().removing = Some(name.clone());
        show_change(app);
        thread::spawn(move || {
            let result = removal.run(&destination, id);
            let result = result.and_then(|()| Installed::read(&destination));
            on_ui(move |app| removed(app, &name, result));
        });
    });
    app.ask(
        &format!("Remove {}?", item.name),
        &text,
        "Remove",
        "Keep it",
        action,
    );
}

fn removed(app: &Rc<App>, name: &str, result: Result<Installed>) {
    app.jobs.borrow_mut().removing = None;
    match result {
        Ok(installed) => {
            app.set_installed(installed);
            *app.message.borrow_mut() = format!("{name} removed.");
        }
        Err(error) => *app.message.borrow_mut() = format!("{name} was not removed. {error}"),
    }
    start_next(app);
    show_change(app);
}

/// Checks every few seconds whether the game is open. A waiting install goes
/// on by itself when it closes.
pub fn watch_game(app: &Rc<App>) {
    let watched = app.watched_game.clone();
    thread::spawn(move || {
        let mut was_running = false;
        loop {
            let game: Option<Trs2004> = watched.lock().unwrap().clone();
            let is_running = game.is_some_and(|game| game.is_running().unwrap_or(false));
            if is_running != was_running {
                was_running = is_running;
                on_ui(move |app| {
                    app.game_running.set(is_running);
                    start_next(app);
                    show_change(app);
                });
            }
            thread::sleep(Duration::from_secs(2));
        }
    });
}

/// Opens another game or folder. What is waiting for the old one is dropped.
pub fn use_destination(app: &Rc<App>, destination: Option<Destination>) {
    cancel(app);
    let game = match &destination {
        Some(Destination::Game(game)) => Some(game.clone()),
        _ => None,
    };
    *app.watched_game.lock().unwrap() = game;
    app.game_running.set(false);
    app.set_installed(Installed::default());
    *app.destination.borrow_mut() = destination.clone();
    app.jobs.borrow_mut().is_reading = destination.is_some();
    let Some(destination) = destination else {
        return;
    };
    thread::spawn(move || {
        let installed = Installed::read(&destination);
        on_ui(move |app| {
            if app.destination.borrow().as_ref() != Some(&destination) {
                return; // another one was chosen in the meantime
            }
            app.jobs.borrow_mut().is_reading = false;
            match installed {
                Ok(installed) => app.set_installed(installed),
                Err(error) => *app.message.borrow_mut() = error.to_string(),
            }
            start_next(app);
            app.show_all();
        });
    });
}
