//! The app's jobs as typed commands, for testing.

use std::path::Path;
use std::process::ExitCode;

use tcm::addon::Addon;
use tcm::config::Config;
use tcm::error::Result;
use tcm::read::{Next, find_sources};
use tcm::unpack::unpack;

const HELP: &str = "\
tcm-cli list <path>              show every addon in a file, folder or archive
tcm-cli check <path>             read everything completely, write nothing
tcm-cli unpack <path> <folder>   write every addon as an open folder";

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
        _ => {
            println!("{HELP}");
            ExitCode::FAILURE
        }
    }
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
        source.read(&mut |place, found| {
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
