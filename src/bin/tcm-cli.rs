//! The app's jobs as typed commands, for testing.

use std::path::Path;
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use tcm::addon::Addon;
use tcm::config::Config;
use tcm::error::Result;
use tcm::games::trs2004::Trs2004;
use tcm::id::ItemId;
use tcm::install::add::{Job, Plan};
use tcm::install::remove::Removal;
use tcm::install::{Destination, Installed};
use tcm::library::Library;
use tcm::library::describe::Section;
use tcm::library::scan::scan;
use tcm::parts::{Catalogue, Found};
use tcm::read::{Next, find_sources};
use tcm::repairs::Repairs;
use tcm::unpack::unpack;

const HELP: &str = "\
tcm-cli list <path>              show every addon in a file, folder or archive
tcm-cli check <path>             read everything completely, write nothing
tcm-cli unpack <path> <folder>   write every addon as an open folder
tcm-cli scan <collection>        bring the library in _tcm-data up to date
tcm-cli install <collection> <game> <id>   install an item with its parts
tcm-cli remove <game> <id>       remove it again";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match arguments[..] {
        ["list", path] => run(path, list),
        ["check", path] => run(path, check),
        ["unpack", path, folder] => run(path, |addon| {
            println!("{}", unpack(addon, Path::new(folder))?.display());
            Ok(())
        }),
        ["scan", collection] => finish(update_library(Path::new(collection))),
        ["install", collection, game, ref ids @ ..] => {
            finish(install(Path::new(collection), Path::new(game), ids))
        }
        ["remove", game, id] => finish(remove(Path::new(game), id)),
        _ => {
            println!("{HELP}");
            ExitCode::FAILURE
        }
    }
}

fn finish(result: Result<()>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn update_library(collection: &Path) -> Result<()> {
    let library = Library::open(collection)?;
    let started = Instant::now();
    let report = |progress| eprintln!("{progress:?}");
    let summary = scan(&library.folder, &report, &AtomicBool::new(false))?;
    println!("{summary:?} in {:?}", started.elapsed());

    let started = Instant::now();
    let items = library.database.items()?;
    println!("{} items opened in {:?}", items.len(), started.elapsed());
    for section in Section::ALL {
        let count = items.iter().filter(|item| item.section == section).count();
        println!("{count:>7} {}", section.key());
    }
    for (file, problem) in library.database.problems()? {
        println!("{file}: {problem}");
    }
    Ok(())
}

fn install(collection: &Path, game: &Path, ids: &[&str]) -> Result<()> {
    let library = Library::open(collection)?;
    let catalogue = Catalogue::new(library.database.items()?);
    let repairs = Repairs::read(&library.folder.repairs())?;
    let destination = Destination::Game(Trs2004::open(game)?);
    for id in ids {
        let found = ItemId::parse(id).map(|id| catalogue.find(id));
        let Some(Found::InCollection(position)) = found else {
            println!("{id} is not in the collection");
            continue;
        };
        let item = &catalogue.items[position];
        let installed = Installed::read(&destination)?;
        catalogue.set_downloads(installed.ids());
        let plan = Plan::new(&catalogue, &repairs, &installed, &[position]);
        println!(
            "{}: {} items, {} MB, {} missing",
            item.name,
            plan.to_copy.len(),
            plan.unpacked_size / 1_000_000,
            plan.parts.missing.len()
        );
        let job = Job::new(
            &plan,
            item.id,
            &catalogue,
            &repairs,
            &library.database,
            collection,
            destination.clone(),
        )?;
        job.run(&|_, _| {}, &AtomicBool::new(false))?;
    }
    Ok(())
}

fn remove(game: &Path, id: &str) -> Result<()> {
    let destination = Destination::Game(Trs2004::open(game)?);
    let installed = Installed::read(&destination)?;
    if let Some(id) = ItemId::parse(id) {
        let removal = Removal::new(&installed, id);
        println!(
            "{} folders go, {} stay",
            removal.folders.len(),
            removal.staying
        );
        removal.run(&destination, id)?;
    }
    Ok(())
}

/// Does `job` for every addon and reports the problems along the way.
fn run(path: &str, mut job: impl FnMut(&Addon) -> Result<()>) -> ExitCode {
    let mut addon_count = 0;
    let mut problem_count = 0;
    let sources = find_sources(Path::new(path), "_tcm-data");
    for (place, error) in sources.problems {
        problem_count += 1;
        eprintln!("{}: {error}", place.display());
    }
    for source in sources.found {
        source.read(&|_| Next::Continue, &mut |place, found| {
            match found.and_then(|addon| job(&addon)) {
                Ok(()) => addon_count += 1,
                Err(error) => {
                    problem_count += 1;
                    let place = source.path.join(place.in_archive);
                    eprintln!("{}: {error}", place.display());
                }
            }
            Next::Continue
        });
    }
    println!("{addon_count} addons, {problem_count} problems");
    if problem_count == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn list(addon: &Addon) -> Result<()> {
    let config = Config::parse(&addon.config_text);
    println!(
        "{}\t{}\t{}\t{} files",
        addon.folder_name,
        config.value("kind"),
        config.title(),
        addon.files.len()
    );
    Ok(())
}

fn check(addon: &Addon) -> Result<()> {
    for file in &addon.files {
        file.read()?;
    }
    Ok(())
}
