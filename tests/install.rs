//! Installing into a made-up game and removing again.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use tcm::collection::Collection;
use tcm::error::{Error, Result};
use tcm::games::trs2004::Trs2004;
use tcm::id::{ItemId, VersionId};
use tcm::install::add::{Job, Plan};
use tcm::install::record::{Record, Unfinished};
use tcm::install::remove::Removal;
use tcm::install::{Destination, Installed};
use tcm::library::scan::scan;

const GREEN: ItemId = ItemId {
    user: 100,
    number: 1,
};
const BLUE: ItemId = ItemId {
    user: 100,
    number: 2,
};

struct Setup {
    collection: Collection,
    destination: Destination,
    downloads: PathBuf,
}

fn setup(name: &str) -> Setup {
    let folder = common::collection(&format!("{name}_collection"));
    fs::create_dir_all(folder.join("_tcm-data")).unwrap();
    let repair = "100:1 | hornsound | <kuid:100:99> | <kuid:100:98>\n";
    fs::write(folder.join("_tcm-data/repairs.txt"), repair).unwrap();
    let collection = Collection::open(&folder).unwrap();
    scan(&collection.library.folder, &|_| {}, &AtomicBool::new(false)).unwrap();
    let game = Trs2004::open(&common::game(&format!("{name}_game"))).unwrap();
    Setup {
        collection: Collection::load(collection.library).unwrap(),
        downloads: game.downloads(),
        destination: Destination::Game(game),
    }
}

impl Setup {
    fn install(&self, id: ItemId, cancelled: bool) -> Result<()> {
        let Collection {
            catalogue,
            repairs,
            library,
            ..
        } = &self.collection;
        let position = self.collection.position_of(id).unwrap();
        let installed = Installed::read(&self.destination)?;
        let plan = Plan::new(catalogue, repairs, &installed, &[position]);
        let job = Job::new(
            &plan,
            catalogue.items[position].id,
            catalogue,
            repairs,
            &library.database,
            &library.folder.collection,
            self.destination.clone(),
        )?;
        job.run(&|_, _| {}, &AtomicBool::new(cancelled))
    }

    fn remove(&self, id: ItemId) -> Removal {
        let installed = Installed::read(&self.destination).unwrap();
        let removal = Removal::new(&installed, id);
        removal.run(&self.destination, id).unwrap();
        removal
    }

    fn folders(&self) -> Vec<String> {
        names_in(&self.downloads)
    }
}

fn names_in(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name());
    let mut names: Vec<String> = entries.map(|name| name.into_string().unwrap()).collect();
    names.sort();
    names
}

#[test]
fn an_item_comes_with_its_parts_and_repairs() {
    let setup = setup("parts");
    setup.install(GREEN, false).unwrap();
    assert_eq!(
        setup.folders(),
        ["kuid 100 1", "kuid 100 98", "kuid2 100 10 1"]
    );
    let config = fs::read_to_string(setup.downloads.join("kuid 100 1/config.txt")).unwrap();
    assert!(config.contains("hornsound <kuid:100:98>\n"), "{config}");
    assert!(setup.downloads.join("kuid 100 1/body/x.im").exists());

    let Destination::Game(game) = &setup.destination else {
        unreachable!()
    };
    assert!(
        !game
            .folder
            .join("Cache/world_cache_dispatcher.chump")
            .exists()
    );
}

#[test]
fn items_can_be_saved_to_a_folder() {
    let mut setup = setup("saving");
    setup.downloads = common::folder("saving_target");
    setup.destination = Destination::Folder(setup.downloads.clone());
    setup.install(BLUE, false).unwrap();
    let saved = ["kuid 100 2", "kuid2 100 10 1", "tcm-installed.json"];
    assert_eq!(setup.folders(), saved);
    setup.remove(BLUE);
    assert_eq!(setup.folders(), ["tcm-installed.json"]);
}

#[test]
fn removing_keeps_what_others_need() {
    let setup = setup("removing");
    // Something the user put in the game without the app. It needs the horn.
    common::add_addon(
        &setup.downloads,
        "own",
        "kuid <kuid:100:50>\nkind \"traincar\"\nhornsound <kuid:100:98>\n",
    );
    setup.install(GREEN, false).unwrap();
    setup.install(BLUE, false).unwrap();

    let removal = setup.remove(GREEN);
    assert_eq!(removal.staying, 2);
    assert_eq!(
        setup.folders(),
        ["kuid 100 2", "kuid 100 98", "kuid2 100 10 1", "own"]
    );
    setup.remove(BLUE);
    assert!(setup.folders().contains(&"own".to_string()));
    assert!(!setup.folders().contains(&"kuid2 100 10 1".to_string()));
}

#[test]
fn folders_in_the_game_are_never_replaced() {
    let setup = setup("existing");
    let own = setup.downloads.join("kuid2 100 10 1");
    fs::create_dir(&own).unwrap();
    fs::write(own.join("config.txt"), "kuid <kuid2:100:10:1>\nmine 1\n").unwrap();
    setup.install(BLUE, false).unwrap();
    setup.remove(BLUE);
    assert_eq!(setup.folders(), ["kuid2 100 10 1"]);
    assert!(
        fs::read_to_string(own.join("config.txt"))
            .unwrap()
            .contains("mine")
    );
}

#[test]
fn a_cancelled_install_leaves_nothing_behind() {
    let setup = setup("cancelled");
    assert!(matches!(setup.install(GREEN, true), Err(Error::Cancelled)));
    assert!(setup.folders().is_empty());
    let Destination::Game(game) = &setup.destination else {
        unreachable!()
    };
    assert!(!game.folder.join("tcm-temporary").exists());
}

#[test]
fn an_interrupted_install_is_finished_next_time() {
    let setup = setup("interrupted");
    setup.install(GREEN, false).unwrap();

    // Go back to the moment when only one of the three folders was moved.
    let record_path = setup.destination.record();
    let mut record = Record::read(&record_path).unwrap();
    record.unfinished = Some(Unfinished {
        wanted: VersionId {
            id: GREEN,
            version: 0,
        },
        folders: std::mem::take(&mut record.folders),
    });
    record.wanted.clear();
    record.write(&record_path).unwrap();
    let temporary = record_path.with_file_name("tcm-temporary");
    fs::create_dir(&temporary).unwrap();
    for name in ["kuid 100 1", "kuid 100 98"] {
        fs::rename(setup.downloads.join(name), temporary.join(name)).unwrap();
    }

    let installed = Installed::read(&setup.destination).unwrap();
    assert_eq!(
        setup.folders(),
        ["kuid 100 1", "kuid 100 98", "kuid2 100 10 1"]
    );
    assert!(installed.is_wanted(GREEN));
    assert_eq!(installed.record.folders.len(), 3);
    assert_eq!(installed.record.unfinished, None);
    assert!(!temporary.exists());
}

#[test]
fn changes_after_the_install_are_noticed() {
    let setup = setup("changes");
    setup.install(BLUE, false).unwrap();
    let installed = Installed::read(&setup.destination).unwrap();
    let removal = Removal::new(&installed, BLUE);
    assert!(
        removal
            .changed(&setup.destination, &installed.record)
            .is_empty()
    );
    fs::write(setup.downloads.join("kuid 100 2/config.txt"), "changed").unwrap();
    let changed = removal.changed(&setup.destination, &installed.record);
    assert_eq!(changed, ["kuid 100 2"]);
}
