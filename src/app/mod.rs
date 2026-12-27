//! Connects the window to everything else. The screens themselves are the
//! .slint files in `ui`.
//!
//! It always goes the same way round: a click calls a function here, that
//! changes something in `App`, and then a `show_...` function copies the new
//! state to the window. If the window shows something wrong, look in the
//! `show_...` function of that part first.

pub mod adding;
mod big_picture;
mod details;
mod header;
mod items;
mod jobs;
mod lists;
mod pages;
mod pictures;
mod places;
mod scanning;
mod side;

use std::cell::{self, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::browse::{Query, View};
use crate::collection::Collection;
use crate::error::Error;
use crate::games::trs2004::Trs2004;
use crate::install::{Destination, Installed};
use crate::library::describe::Section;
use crate::settings::Settings;

slint::include_modules!();

pub struct App {
    pub window: AppWindow,
    settings: RefCell<Settings>,
    collection: RefCell<Option<Rc<Collection>>>,
    /// The folder of the collection that is being opened.
    opening: RefCell<Option<PathBuf>>,
    destination: RefCell<Option<Destination>>,
    installed: RefCell<Installed>,

    query: RefCell<Query>,
    /// The result of the query: groups of positions in the catalogue.
    found: RefCell<Rc<Vec<Vec<usize>>>>,
    rows: RefCell<Option<Rc<items::Rows>>>,
    selected: cell::Cell<Option<usize>>,
    /// Which picture of the selected item is shown: 0 photo, 1 map.
    photo_at: cell::Cell<usize>,

    pictures: pictures::Pictures,
    jobs: RefCell<jobs::Jobs>,
    scan: RefCell<scanning::Scan>,
    is_looking_into_files: cell::Cell<bool>,
    /// The last thing that happened, for the bar at the top.
    message: RefCell<String>,
    game_running: cell::Cell<bool>,
    /// The game that is checked in the background.
    watched_game: Arc<Mutex<Option<Trs2004>>>,

    /// What to do when a question is answered with yes.
    question: RefCell<Option<Action>>,
    /// What to do with the result page.
    result: RefCell<Option<pages::ResultPage>>,
}

type Action = Box<dyn FnOnce(&Rc<App>)>;

thread_local! {
    static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) };
}

/// Opens the window and returns when it is closed.
pub fn run() -> Result<(), slint::PlatformError> {
    let app = start()?;
    app.window.run()?;
    app.close();
    Ok(())
}

/// Prepares the window without waiting for it.
pub fn start() -> Result<Rc<App>, slint::PlatformError> {
    let settings = Settings::read();
    let mut query = Query::new(View::Section(Section::Trains));
    query.grouped = settings.grouped;
    let app = Rc::new(App {
        window: AppWindow::new()?,
        settings: RefCell::new(settings),
        collection: RefCell::default(),
        opening: RefCell::default(),
        destination: RefCell::default(),
        installed: RefCell::default(),
        query: RefCell::new(query),
        found: RefCell::default(),
        rows: RefCell::default(),
        selected: cell::Cell::default(),
        photo_at: cell::Cell::default(),
        pictures: pictures::Pictures::default(),
        jobs: RefCell::default(),
        scan: RefCell::default(),
        is_looking_into_files: cell::Cell::default(),
        message: RefCell::default(),
        game_running: cell::Cell::default(),
        watched_game: Arc::default(),
        question: RefCell::default(),
        result: RefCell::default(),
    });
    APP.with(|slot| *slot.borrow_mut() = Some(app.clone()));

    header::connect(&app);
    side::connect(&app);
    items::connect(&app);
    details::connect(&app);
    big_picture::connect(&app);
    pages::connect(&app);
    places::connect(&app);
    adding::connect(&app);
    jobs::watch_game(&app);

    pages::show_settings(&app);
    places::open_target(&app);
    places::open_last_collection(&app);
    Ok(app)
}

/// Runs something on the window's thread. Only that thread may change what is
/// on the screen.
fn on_ui(action: impl FnOnce(&Rc<App>) + Send + 'static) {
    // This fails when the app is closing, and then it does not matter.
    let _ = slint::invoke_from_event_loop(move || {
        let app = APP.with(|slot| slot.borrow().clone());
        if let Some(app) = app {
            action(&app);
        }
    });
}

impl App {
    fn collection(&self) -> Option<Rc<Collection>> {
        self.collection.borrow().clone()
    }

    /// Shows everything again, after a change that can affect all of it.
    fn show_all(self: &Rc<App>) {
        side::show(self);
        items::show(self);
        details::show(self);
        header::show(self);
    }

    /// For the bar at the top. Problems are shown there as well, because they
    /// never stop you from going on.
    fn say(self: &Rc<App>, message: impl Into<String>) {
        *self.message.borrow_mut() = message.into();
        header::show(self);
    }

    fn report(self: &Rc<App>, error: &Error) {
        self.say(error.to_string());
    }

    fn ask(self: &Rc<App>, title: &str, text: &str, yes: &str, no: &str, action: Action) {
        let pages = self.window.global::<Pages>();
        pages.set_question_title(title.into());
        pages.set_question_text(text.into());
        pages.set_question_yes(yes.into());
        pages.set_question_no(no.into());
        *self.question.borrow_mut() = Some(action);
        pages.set_open(Page::Question);
    }

    /// The catalogue has to know as well, because what is in the game is not
    /// missing.
    fn set_installed(&self, installed: Installed) {
        if let Some(collection) = self.collection() {
            collection.catalogue.set_downloads(installed.ids());
        }
        *self.installed.borrow_mut() = installed;
    }

    fn set_collection(&self, collection: Option<Rc<Collection>>) {
        if let Some(collection) = &collection {
            collection
                .catalogue
                .set_downloads(self.installed.borrow().ids());
        }
        *self.collection.borrow_mut() = collection;
    }

    fn save_settings(self: &Rc<App>) {
        let result = self.settings.borrow().write();
        if let Err(error) = result {
            self.report(&error);
        }
    }

    /// Without a game the app saves files instead of installing them.
    fn saves_to_folder(&self) -> bool {
        matches!(*self.destination.borrow(), Some(Destination::Folder(_)))
    }

    /// "Install" or "Save files"
    fn verb(&self) -> &'static str {
        if self.saves_to_folder() {
            "Save files"
        } else {
            "Install"
        }
    }

    /// "Installed" or "Saved"
    fn past(&self) -> &'static str {
        if self.saves_to_folder() {
            "Saved"
        } else {
            "Installed"
        }
    }

    fn close(&self) {
        self.jobs.borrow().cancel();
        self.scan.borrow().cancel();
        // 7-Zip would go on without the app. The limit is for a disk that hangs.
        let give_up = Instant::now() + Duration::from_secs(3);
        while (self.jobs.borrow().is_working() || self.scan.borrow().is_working())
            && Instant::now() < give_up
        {
            thread::sleep(Duration::from_millis(20));
        }
        APP.with(|slot| slot.borrow_mut().take());
    }
}

/// Turns a list into what Slint works with.
fn model<T: Clone + 'static>(values: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(values))
}

fn texts(values: impl IntoIterator<Item = String>) -> ModelRc<SharedString> {
    model(values.into_iter().map(SharedString::from).collect())
}
