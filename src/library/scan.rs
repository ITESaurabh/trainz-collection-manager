//! Brings the library up to date with the files in the collection. Only new
//! and changed files are read.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use super::database::Database;
use super::new_item::NewItem;
use super::pictures::{self, Photos};
use super::{DATA_FOLDER, DataFolder};
use crate::error::{Error, Result};
use crate::read::{Next, Source, find_sources};

/// What a scan is doing, for the bar at the top of the window.
#[derive(Clone, Debug)]
pub enum Progress {
    LookingForFiles,
    /// Opening archives in percent, and all the work from 0 to 1.
    Opening(u32, f32),
    /// Part of the work that is done, from 0 to 1, and addons read so far.
    Reading(f32, usize),
    Pictures(f32),
}

#[derive(Debug, Default, PartialEq)]
pub struct Summary {
    pub files_read: usize,
    pub addons_read: usize,
    pub files_gone: usize,
}

/// What the reading threads send to the one that writes the database.
enum Message {
    Opening(usize, u32),
    Item(usize, Box<NewItem>, f32),
    Problem(usize, String),
    Finished(usize),
}

pub fn scan(
    folder: &DataFolder,
    report: &dyn Fn(Progress),
    cancelled: &AtomicBool,
) -> Result<Summary> {
    report(Progress::LookingForFiles);
    let database = Database::open(&folder.database())?;
    let mut known: HashMap<String, _> = database
        .files()?
        .into_iter()
        .map(|file| (file.path.clone(), file))
        .collect();

    let sources = find_sources(&folder.collection, DATA_FOLDER);
    if let Some((_, error)) = sources
        .problems
        .into_iter()
        .find(|(path, _)| *path == folder.collection)
    {
        return Err(error);
    }
    let mut summary = Summary::default();
    let mut to_read = Vec::new();

    database.begin()?;
    for source in sources.found {
        let path = folder.relative(&source.path);
        if let Some(file) = known.remove(&path) {
            if file.size == source.size as i64 && file.modified == source.modified {
                continue;
            }
            database.delete_file(file.id)?;
        }
        to_read.push((path, source));
    }
    for file in known.values() {
        database.delete_file(file.id)?;
        summary.files_gone += 1;
    }
    if !to_read.is_empty() {
        report(Progress::Reading(0.0, 0));
    }
    read_sources(&database, &to_read, report, cancelled, &mut summary)?;
    database.commit()?;

    if !cancelled.load(Ordering::Relaxed) {
        database.make_lists()?;
        update_photos(&database, &folder.pictures(), report, cancelled)?;
    }
    Ok(summary)
}

fn read_sources(
    database: &Database,
    sources: &[(String, Source)],
    report: &dyn Fn(Progress),
    cancelled: &AtomicBool,
    summary: &mut Summary,
) -> Result<()> {
    let next = AtomicUsize::new(0);
    // Not more than 200 addons wait in memory while the database is busy.
    let (sender, receiver) = sync_channel(200);
    thread::scope(|scope| {
        for _ in 0..thread_count() {
            let (sender, next) = (sender.clone(), &next);
            scope.spawn(move || {
                while !cancelled.load(Ordering::Relaxed) {
                    let number = next.fetch_add(1, Ordering::Relaxed);
                    let Some((_, source)) = sources.get(number) else {
                        break;
                    };
                    read_source(number, source, &sender, cancelled);
                }
            });
        }
        drop(sender);
        let result = write_items(database, sources, receiver, report, summary);
        if result.is_err() {
            cancelled.store(true, Ordering::Relaxed);
        }
        result
    })
}

fn read_source(
    number: usize,
    source: &Source,
    sender: &SyncSender<Message>,
    cancelled: &AtomicBool,
) {
    let opening = |percent| {
        let message = Message::Opening(number, percent);
        if cancelled.load(Ordering::Relaxed) || sender.send(message).is_err() {
            return Next::Stop;
        }
        Next::Continue
    };
    source.read(&opening, &mut |place, found| {
        let item = found.and_then(|addon| NewItem::from_addon(&addon, place));
        let message = match item {
            Ok(item) => Message::Item(number, Box::new(item), place.done),
            Err(error) if place.in_archive.is_empty() => {
                Message::Problem(number, error.to_string())
            }
            Err(error) => Message::Problem(number, format!("{}: {error}", place.in_archive)),
        };
        // Sending fails when the database could not be written.
        if cancelled.load(Ordering::Relaxed) || sender.send(message).is_err() {
            return Next::Stop;
        }
        Next::Continue
    });
    if !cancelled.load(Ordering::Relaxed) {
        let _ = sender.send(Message::Finished(number));
    }
}

fn write_items(
    database: &Database,
    sources: &[(String, Source)],
    receiver: Receiver<Message>,
    report: &dyn Fn(Progress),
    summary: &mut Summary,
) -> Result<()> {
    struct Open {
        file: i64,
        /// In percent, `None` once it is open.
        opening: Option<u32>,
        done: f32,
        problems: Vec<String>,
    }
    let mut open: HashMap<usize, Open> = HashMap::new();
    let total: u64 = sources.iter().map(|(_, source)| source.size).sum();
    let mut finished_size = 0;
    let mut last_report = Instant::now();
    let mut last_save = Instant::now();

    for message in receiver {
        let number = match &message {
            Message::Opening(number, _)
            | Message::Item(number, ..)
            | Message::Problem(number, _)
            | Message::Finished(number) => *number,
        };
        let (path, source) = &sources[number];
        if let Entry::Vacant(place) = open.entry(number) {
            place.insert(Open {
                file: database.start_file(path)?,
                opening: None,
                done: 0.0,
                problems: Vec::new(),
            });
        }
        let state = open.get_mut(&number).expect("added just above");
        state.opening = None;
        match message {
            Message::Opening(_, percent) => state.opening = Some(percent),
            Message::Item(_, item, done) => {
                database.insert_item(state.file, &item)?;
                state.done = done;
                summary.addons_read += 1;
            }
            Message::Problem(_, problem) => state.problems.push(problem),
            Message::Finished(_) => {
                let problems = state.problems.join("\n");
                database.finish_file(state.file, source.size, source.modified, &problems)?;
                open.remove(&number);
                finished_size += source.size;
                summary.files_read += 1;
            }
        }

        if last_report.elapsed() > Duration::from_millis(100) {
            last_report = Instant::now();
            let sum = |part: fn(&Open) -> f32| -> f32 {
                let size = |number: usize| sources[number].1.size as f32;
                open.iter().map(|(&at, state)| size(at) * part(state)).sum()
            };
            let done = (finished_size as f32 + sum(|state| state.done)) / total.max(1) as f32;
            if !open.is_empty() && open.values().all(|state| state.opening.is_some()) {
                let opened = sum(|state| state.opening.unwrap_or(0) as f32);
                let percent = opened / sum(|_| 1.0).max(1.0);
                report(Progress::Opening(percent as u32, done));
            } else {
                report(Progress::Reading(done, summary.addons_read));
            }
        }
        if last_save.elapsed() > Duration::from_secs(5) {
            last_save = Instant::now();
            database.commit()?;
            database.begin()?;
        }
    }
    Ok(())
}

/// Makes the small pictures for photos that are new or were replaced.
fn update_photos(
    database: &Database,
    folder: &Path,
    report: &dyn Fn(Progress),
    cancelled: &AtomicBool,
) -> Result<()> {
    let photos = Photos::find(folder);
    // The next step reads all small pictures, which takes long on a hard disk.
    if photos.is_empty() {
        return Ok(());
    }
    let known: HashMap<i64, i64> = database.photo_dates()?.into_iter().collect();
    let mut to_make = Vec::new();
    for (key, id) in database.item_ids()? {
        if let Some(path) = photos.of(id).or_else(|| photos.map_of(id)) {
            let date = pictures::photo_date(path);
            if known.get(&key) != Some(&date) {
                to_make.push((key, path, date));
            }
        }
    }

    let next = AtomicUsize::new(0);
    let (sender, receiver) = sync_channel(50);
    database.begin()?;
    thread::scope(|scope| -> Result<()> {
        for _ in 0..thread_count() {
            let (sender, next, to_make) = (sender.clone(), &next, &to_make);
            scope.spawn(move || {
                while !cancelled.load(Ordering::Relaxed) {
                    let number = next.fetch_add(1, Ordering::Relaxed);
                    let Some((key, path, date)) = to_make.get(number) else {
                        break;
                    };
                    let photo = pictures::load(path).ok().flatten();
                    if let Some(small) = photo.and_then(|photo| pictures::make_small(&photo))
                        && sender.send((number, *key, small, *date)).is_err()
                    {
                        break;
                    }
                }
            });
        }
        drop(sender);
        for (number, key, small, date) in receiver {
            database.set_picture(key, &small, date)?;
            if number % 50 == 0 {
                report(Progress::Pictures(number as f32 / to_make.len() as f32));
            }
        }
        Ok(())
    })?;
    database.commit()
}

/// Leaves some of the computer for other programs.
fn thread_count() -> usize {
    let cores = thread::available_parallelism().map_or(2, usize::from);
    (cores / 2).clamp(1, 8)
}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Error::Database(error.to_string())
    }
}
