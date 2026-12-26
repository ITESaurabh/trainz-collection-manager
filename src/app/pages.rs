//! The pages that open over the window: settings, questions, results, and the
//! buttons on Help and About.

use std::process::Command;
use std::rc::Rc;

use slint::platform::WindowEvent;
use slint::{ComponentHandle, Timer};

use super::{App, Found, Page, Pages, items, model, places};
use crate::settings::TEXT_SIZES;

const DISCORD: &str = "https://discord.gg/DaKyJ3q9rF";
const GITHUB: &str = "https://github.com/ITESaurabh/trainz-collection-manager";

/// What was found in new files or in a list, and what can be done with it.
pub struct ResultPage {
    pub title: String,
    pub text: String,
    pub found: Vec<Found>,
    /// A choice above the buttons. Empty for none.
    pub tick: String,
    /// The text on the main button. Empty for none.
    pub action: String,
    pub on_action: Option<OnAction>,
    pub second: String,
    pub on_second: Option<super::Action>,
}

/// The second value tells whether the choice was ticked.
type OnAction = Box<dyn FnOnce(&Rc<App>, bool)>;

pub fn show_result(app: &Rc<App>, mut page: ResultPage) {
    let pages = app.window.global::<Pages>();
    pages.set_result_title(page.title.as_str().into());
    pages.set_result_text(page.text.as_str().into());
    pages.set_result(model(std::mem::take(&mut page.found)));
    pages.set_result_tick(page.tick.as_str().into());
    pages.set_result_ticked(true);
    pages.set_result_action(page.action.as_str().into());
    pages.set_result_second(page.second.as_str().into());
    *app.result.borrow_mut() = Some(page);
    pages.set_open(Page::Result);
}

pub fn connect(app: &Rc<App>) {
    let pages = app.window.global::<Pages>();
    let this = app.clone();
    pages.on_accept_result(move || {
        let ticked = this.window.global::<Pages>().get_result_ticked();
        places::close_pages(&this);
        let page = this.result.borrow_mut().take();
        if let Some(action) = page.and_then(|page| page.on_action) {
            action(&this, ticked);
        }
    });
    let this = app.clone();
    pages.on_accept_result_second(move || {
        places::close_pages(&this);
        let page = this.result.borrow_mut().take();
        if let Some(action) = page.and_then(|page| page.on_second) {
            action(&this);
        }
    });
    let this = app.clone();
    pages.on_answer(move |yes| {
        places::close_pages(&this);
        let action = this.question.borrow_mut().take();
        if let Some(action) = action.filter(|_| yes) {
            action(&this);
        }
    });

    let this = app.clone();
    pages.on_set_text_size(move |at| {
        this.settings.borrow_mut().text_size = at as usize;
        this.save_settings();
        show_settings(&this);
        apply_text_size(&this);
    });
    let this = app.clone();
    pages.on_set_tile_size(move |at| {
        this.settings.borrow_mut().tile_size = at as usize;
        this.save_settings();
        show_settings(&this);
        items::show(&this);
    });
    let this = app.clone();
    pages.on_set_start_command(move |command| {
        this.settings.borrow_mut().start_command = command.to_string();
        this.save_settings();
    });
    pages.on_open_link(|name| open_outside(if name == "discord" { DISCORD } else { GITHUB }));
    let this = app.clone();
    pages.on_copy_report(move || copy_report(&this));

    // The size of the text is only known once the window is there.
    let this = app.clone();
    Timer::single_shot(Default::default(), move || apply_text_size(&this));
}

pub fn show_settings(app: &App) {
    places::show_places(app);
    let pages = app.window.global::<Pages>();
    let settings = app.settings.borrow();
    pages.set_text_size_at(settings.text_size as i32);
    pages.set_tile_size_at(settings.tile_size as i32);
    pages.set_start_command(settings.start_command.as_str().into());
    pages.set_is_windows(cfg!(windows));
    pages.set_version(env!("CARGO_PKG_VERSION").into());
}

/// Larger text is the same as a screen with a higher resolution, so this tells
/// the window that it is on one.
fn apply_text_size(app: &App) {
    let window = app.window.window();
    if app.normal_scale.get() == 0.0 {
        app.normal_scale.set(window.scale_factor());
    }
    let larger = TEXT_SIZES[app.settings.borrow().text_size.min(2)];
    let scale_factor = app.normal_scale.get() * larger;
    if (window.scale_factor() - scale_factor).abs() < 0.001 {
        return;
    }
    let size = window.size();
    window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor });
    let size = size.to_logical(scale_factor);
    window.dispatch_event(WindowEvent::Resized { size });
}

/// Opens a folder or a web page the way the system does it.
pub fn open_outside(what: &str) {
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let _ = Command::new(program).arg(what).spawn();
}

/// Names no folders, because their names can say who you are.
fn copy_report(app: &Rc<App>) {
    let target = if app.saves_to_folder() {
        "saves to a folder"
    } else {
        "TRS2004"
    };
    let items = app
        .collection()
        .map_or(0, |collection| collection.catalogue.items.len());
    let report = format!(
        "Trainz Collection Manager {}\nSystem: {} {}\nItems in the collection: {items}\nGame: {target}\nLast message: {}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        app.message.borrow(),
    );
    places::close_pages(app);
    app.window.invoke_copy_text(report.into());
    app.say("Copied. Paste it into your message.");
}
