//! Loads the small pictures in the background, so that scrolling never waits
//! for them.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;

use slint::{Image, Rgb8Pixel, SharedPixelBuffer};

use super::{details, items, on_ui};
use crate::library::database::Database;
use crate::library::pictures::decode;

/// How many pictures stay in memory. About 100 MB.
const KEEP: usize = 600;

type Pixels = SharedPixelBuffer<Rgb8Pixel>;

#[derive(Default)]
pub struct Pictures {
    cache: RefCell<Cache>,
    requests: Arc<Requests>,
}

#[derive(Default)]
struct Cache {
    /// `None` for an item without a picture.
    pictures: HashMap<i64, Option<Image>>,
    oldest_first: VecDeque<i64>,
}

/// The items whose picture is wanted, by database key.
#[derive(Default)]
struct Requests {
    list: Mutex<RequestList>,
    added: Condvar,
}

#[derive(Default)]
struct RequestList {
    database: Option<PathBuf>,
    keys: Vec<i64>,
    is_running: bool,
}

impl Pictures {
    /// Forgets everything and goes on with another database.
    pub fn use_database(&self, database: Option<PathBuf>) {
        *self.cache.borrow_mut() = Cache::default();
        let mut list = self.requests.list.lock().unwrap();
        list.database = database;
        list.keys.clear();
        if !list.is_running {
            list.is_running = true;
            let requests = self.requests.clone();
            thread::spawn(move || load_forever(&requests));
        }
    }

    /// The picture of an item. If it is not there yet, this returns an empty
    /// one and the screen is updated as soon as it is.
    pub fn get(&self, key: i64) -> Image {
        if let Some(picture) = self.cache.borrow().pictures.get(&key) {
            return picture.clone().unwrap_or_default();
        }
        let mut list = self.requests.list.lock().unwrap();
        if !list.keys.contains(&key) {
            list.keys.push(key);
            self.requests.added.notify_one();
        }
        Image::default()
    }

    fn add(&self, key: i64, picture: Option<Pixels>) {
        let mut cache = self.cache.borrow_mut();
        cache.pictures.insert(key, picture.map(Image::from_rgb8));
        cache.oldest_first.push_back(key);
        if cache.oldest_first.len() > KEEP
            && let Some(oldest) = cache.oldest_first.pop_front()
        {
            cache.pictures.remove(&oldest);
        }
    }
}

fn load_forever(requests: &Requests) {
    let mut open: Option<(PathBuf, Database)> = None;
    loop {
        let (path, key) = next_request(requests);
        if open.as_ref().is_none_or(|(opened, _)| *opened != path) {
            open = Database::open_read_only(&path)
                .ok()
                .map(|database| (path.clone(), database));
        }
        let bytes = open
            .as_ref()
            .and_then(|(_, database)| database.picture(key).ok().flatten());
        let picture = bytes.and_then(|bytes| to_pixels(&bytes));
        on_ui(move |app| {
            app.pictures.add(key, picture);
            items::picture_arrived(app);
            details::picture_arrived(app, key);
        });
    }
}

/// The newest request comes first: that is what is on the screen now.
fn next_request(requests: &Requests) -> (PathBuf, i64) {
    let mut list = requests.list.lock().unwrap();
    loop {
        if let Some(database) = list.database.clone()
            && let Some(key) = list.keys.pop()
        {
            // Whatever was scrolled past long ago is no longer needed.
            let too_many = list.keys.len().saturating_sub(200);
            list.keys.drain(..too_many);
            return (database, key);
        }
        list = requests.added.wait(list).unwrap();
    }
}

pub fn to_pixels(bytes: &[u8]) -> Option<Pixels> {
    let picture = decode(bytes)?.to_rgb8();
    Some(Pixels::clone_from_slice(
        picture.as_raw(),
        picture.width(),
        picture.height(),
    ))
}

pub fn to_image(bytes: &[u8]) -> Image {
    to_pixels(bytes).map(Image::from_rgb8).unwrap_or_default()
}
