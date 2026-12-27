//! Keeps the library up to date in the background.

use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};

use super::{App, header, on_ui, places};
use crate::collection::Collection;
use crate::error::{Error, Result};
use crate::format;
use crate::id::VersionId;
use crate::library::scan::{Progress, Summary, scan};

type AfterScan = Box<dyn FnOnce(&Rc<App>)>;

#[derive(Default)]
pub struct Scan {
    running: Option<Running>,
    /// Waits for the end of the scan, for example to install new files.
    after: Option<AfterScan>,
}

struct Running {
    thread: JoinHandle<()>,
    cancelled: Arc<AtomicBool>,
    progress: Progress,
    /// Nothing is in the library yet.
    is_first: bool,
}

impl Scan {
    pub fn is_first(&self) -> bool {
        self.running
            .as_ref()
            .is_some_and(|running| running.is_first)
    }

    pub fn cancel(&self) {
        if let Some(running) = &self.running {
            running.cancelled.store(true, Ordering::Relaxed);
        }
    }

    /// Also true for a moment after `cancel`.
    pub fn is_working(&self) -> bool {
        self.running
            .as_ref()
            .is_some_and(|running| !running.thread.is_finished())
    }

    /// Text and progress for the bar at the top. A quick check of a collection
    /// that did not change stays silent.
    pub fn status(&self) -> Option<(String, f32)> {
        match &self.running.as_ref()?.progress {
            Progress::LookingForFiles if self.is_first() => Some(("Looking for files".into(), 0.0)),
            Progress::LookingForFiles => None,
            Progress::Opening(percent, done) => {
                Some((format!("Opening your archives: {percent}%"), done * 0.95))
            }
            Progress::Reading(done, count) => {
                let percent = (done * 100.0) as u32;
                let count = format::number(*count);
                let text = format!("Reading your addons: {percent}%, {count} so far");
                Some((text, done * 0.95))
            }
            Progress::Pictures(done) => Some(("Making small pictures".into(), 0.95 + done * 0.05)),
        }
    }
}

pub fn start(app: &Rc<App>) {
    start_then(app, None);
}

pub fn start_then(app: &Rc<App>, after: Option<AfterScan>) {
    let Some(collection) = app.collection() else {
        return;
    };
    app.scan.borrow().cancel();
    let before = app.scan.take().running.map(|running| running.thread);
    let cancelled = Arc::new(AtomicBool::new(false));
    let to_cancel = cancelled.clone();
    let folder = collection.library.folder.clone();
    let thread = thread::spawn(move || {
        // Two scans cannot write to the same library.
        if let Some(before) = before {
            let _ = before.join();
        }
        let report = |progress: Progress| {
            let cancelled = cancelled.clone();
            on_ui(move |app| {
                if let Some(running) = &mut app.scan.borrow_mut().running
                    && Arc::ptr_eq(&running.cancelled, &cancelled)
                {
                    running.progress = progress;
                }
                header::show(app);
            });
        };
        let result = scan(&folder, &report, &cancelled);
        on_ui(move |app| finished(app, &cancelled, result));
    });
    let is_first = collection.catalogue.items.is_empty();
    *app.scan.borrow_mut() = Scan {
        running: Some(Running {
            thread,
            cancelled: to_cancel,
            progress: Progress::LookingForFiles,
            is_first,
        }),
        after,
    };
    if is_first {
        app.show_all();
    } else {
        header::show(app);
    }
}

fn finished(app: &Rc<App>, cancelled: &Arc<AtomicBool>, result: Result<Summary>) {
    let is_current = match &app.scan.borrow().running {
        Some(running) => Arc::ptr_eq(&running.cancelled, cancelled),
        None => false,
    };
    if !is_current {
        return; // another scan was started after this one
    }
    let scan = app.scan.take();
    let was_first = scan.is_first();
    let was_cancelled = cancelled.load(Ordering::Relaxed);
    match result {
        Ok(summary) => {
            if summary != Summary::default()
                && let Err(error) = reload(app)
            {
                *app.message.borrow_mut() = error.to_string();
            }
            if was_cancelled {
                *app.message.borrow_mut() = "Stopped. The rest is read next time.".to_string();
            } else if was_first || summary.addons_read > 0 {
                let count = format::count(summary.addons_read, "addon");
                *app.message.borrow_mut() = format!("{count} read.");
            }
        }
        Err(Error::Cancelled) => {}
        Err(error) => *app.message.borrow_mut() = error.to_string(),
    }
    places::show_problems(app);
    app.show_all();
    if let Some(after) = scan.after
        && !was_cancelled
    {
        after(app);
    }
}

/// Reads the library again and goes back to the item that was selected.
fn reload(app: &Rc<App>) -> Result<()> {
    let Some(old) = app.collection() else {
        return Ok(());
    };
    super::jobs::cancel(app);
    let selected: Option<VersionId> = app.selected.get().map(|position| old.item(position).id);
    let new = Collection::load(old.library.clone())?;
    let selected = selected.and_then(|id| new.position_of(id.id));
    app.selected.set(selected);
    app.pictures
        .use_database(Some(new.library.folder.database()));
    app.set_collection(Some(Rc::new(new)));
    Ok(())
}
