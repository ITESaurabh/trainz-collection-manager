//! Makes a small collection and an empty game for the tests.

use std::fs;
use std::path::{Path, PathBuf};

/// An empty folder that belongs to one test.
pub fn folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    folder
}

/// Writes an addon folder with one extra file.
pub fn add_addon(collection: &Path, name: &str, config: &str) {
    let folder = collection.join(name);
    fs::create_dir_all(folder.join("body")).unwrap();
    fs::write(folder.join("config.txt"), config).unwrap();
    fs::write(folder.join("body/x.im"), "a model").unwrap();
}

/// A train with wheels, an engine sound the game has, and a horn that is
/// missing. Another train uses the same wheels.
#[allow(dead_code)] // not every test file needs it
pub fn collection(name: &str) -> PathBuf {
    let collection = folder(name);
    add_addon(
        &collection,
        "trains/kuid 100 1",
        "kuid <kuid:100:1>\nkind \"traincar\"\ncategory-class \"AS\"\nusername \"Class 24 green\"\n\
        bogey <kuid:100:10>\nenginesound <kuid:-1:42003002>\nhornsound <kuid:100:99>\n",
    );
    add_addon(
        &collection,
        "trains/kuid 100 2",
        "kuid <kuid:100:2>\nkind \"traincar\"\nusername \"Class 24 blue\"\nbogey <kuid:100:10>\n",
    );
    add_addon(
        &collection,
        "parts/kuid2 100 10 1",
        "kuid <kuid2:100:10:1>\nkind \"bogey\"\nusername \"Wheels\"\n",
    );
    add_addon(
        &collection,
        "parts/kuid 100 98",
        "kuid <kuid:100:98>\nkind \"hornsound\"\nusername \"Horn\"\n",
    );
    collection
}

#[allow(dead_code)]
pub fn game(name: &str) -> PathBuf {
    let game = folder(name);
    fs::create_dir_all(game.join("World/dispatcher/downloads")).unwrap();
    fs::create_dir_all(game.join("Settings")).unwrap();
    fs::create_dir_all(game.join("Cache")).unwrap();
    fs::write(game.join("TRS2004.exe"), "").unwrap();
    fs::write(
        game.join("Settings/caching.txt"),
        "cache_trains 1\nworld_cache_Dispatcher 1\n",
    )
    .unwrap();
    fs::write(game.join("Cache/world_cache_dispatcher.chump"), "old").unwrap();
    game
}
