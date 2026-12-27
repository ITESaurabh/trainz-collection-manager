//! Turns an addon that was just read into a row for the library.

use super::describe::{self, Section};
use super::item::{Need, Purpose};
use super::pictures;
use crate::addon::Addon;
use crate::config::{Config, Setting};
use crate::error::{Error, Result};
use crate::id::{ItemId, VersionId};
use crate::read::Place;

pub struct NewItem {
    pub id: VersionId,
    pub place: String,
    pub entries: String,
    pub name: String,
    pub author: String,
    pub section: Section,
    pub kind: &'static str,
    pub country: &'static str,
    pub period: String,
    pub description: String,
    pub build: f32,
    pub size: u64,
    pub unpacked_size: u64,
    pub needs: Vec<Need>,
    pub replaces: Vec<ItemId>,
    pub picture: Option<Vec<u8>>,
}

impl NewItem {
    pub fn from_addon(addon: &Addon, place: &Place) -> Result<NewItem> {
        let config = Config::parse(&addon.config_text);
        let id = addon_id(addon, &config).ok_or(Error::Damaged("it has no KUID"))?;
        let (section, kind) = describe::section(&config);
        let entries: Vec<String> = place.entries.iter().map(|entry| entry.to_line()).collect();
        let config_size = addon.config_text.len() as u64;
        Ok(NewItem {
            id,
            place: place.in_archive.to_string(),
            entries: entries.join("\n"),
            name: one_line(config.title()),
            author: one_line(config.value("author")),
            section,
            kind,
            country: describe::country(&config),
            period: describe::period(&config),
            description: tidy(config.value("description")),
            build: config.value("trainz-build").parse().unwrap_or(0.0),
            size: config_size
                + addon
                    .files
                    .iter()
                    .map(|file| file.stored_size())
                    .sum::<u64>(),
            unpacked_size: config_size + addon.files.iter().map(|file| file.size()).sum::<u64>(),
            needs: needs(&config, id.id),
            replaces: replaces(&config),
            picture: pictures::from_addon(addon),
        })
    }
}

pub fn addon_id(addon: &Addon, config: &Config) -> Option<VersionId> {
    VersionId::parse(config.value("kuid")).or_else(|| VersionId::parse(&addon.folder_name))
}

/// Every id in the config belongs to a needed item, except those in texts and
/// in the list of items this one replaces.
pub fn needs(config: &Config, own_id: ItemId) -> Vec<Need> {
    let mut needs = Vec::new();
    // Without a motor, a train is shown even if its horn or engine sound is missing.
    let has_motor = !matches!(config.value("engine"), "" | "0");
    for setting in &config.settings {
        let name = setting.name.to_lowercase();
        if name != "kuid" && name != "obsolete-table" {
            let purpose = match Purpose::of_setting(&name) {
                Purpose::EngineSound | Purpose::Horn if !has_motor => Purpose::Other,
                purpose => purpose,
            };
            collect_needs(setting, purpose, &mut needs);
        }
    }
    needs.retain(|need| need.id != own_id);
    // Sorted by purpose, so an item that is listed twice keeps the real one.
    needs.sort_by_key(|need| (need.id, need.purpose));
    needs.dedup_by_key(|need| need.id);
    needs
}

fn collect_needs(setting: &Setting, purpose: Purpose, needs: &mut Vec<Need>) {
    const TEXTS: [&str; 5] = ["description", "license", "rem", "username", "string-table"];
    let name = setting.name.to_lowercase();
    if TEXTS.iter().any(|text| name.starts_with(text)) {
        return;
    }
    for found in VersionId::find_all(&setting.value) {
        needs.push(Need {
            id: found.id,
            purpose,
        });
    }
    for child in &setting.children {
        collect_needs(child, purpose, needs);
    }
}

pub fn replaces(config: &Config) -> Vec<ItemId> {
    let tables = config
        .settings
        .iter()
        .filter(|setting| setting.name.eq_ignore_ascii_case("obsolete-table"));
    let mut ids: Vec<ItemId> = tables
        .flat_map(|table| &table.children)
        .flat_map(|line| VersionId::find_all(&line.value))
        .map(|found| found.id)
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

fn one_line(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    words.join(" ")
}

/// Keeps the paragraphs, but not the spaces people used for layout.
fn tidy(text: &str) -> String {
    let lines: Vec<String> = text.lines().map(one_line).collect();
    let mut result = lines.join("\n");
    while result.contains("\n\n\n") {
        result = result.replace("\n\n\n", "\n\n");
    }
    result.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needs_come_from_the_whole_config_but_not_from_texts() {
        let config = Config::parse(
            b"kuid <kuid:1:1>\nbogey <kuid:1:2>\ninterior \"<KUID2:1:3:4>\"\n\
            kuid-table\n{\n  0 <kuid:1:2>\n  1 <kuid:1:5>\n  2 <kuid:1:1>\n}\n\
            obsolete-table\n{\n  0 <kuid:1:6>\n}\ndescription \"like <kuid:1:7>\"\n",
        );
        let own_id = VersionId::parse(config.value("kuid")).unwrap().id;
        let found: Vec<_> = needs(&config, own_id)
            .into_iter()
            .map(|need| (need.id.number, need.purpose))
            .collect();
        let expected = [(2, Purpose::Wheels), (3, Purpose::Cab), (5, Purpose::Other)];
        assert_eq!(found, expected);
        assert_eq!(replaces(&config), [ItemId { user: 1, number: 6 }]);
    }

    #[test]
    fn a_horn_only_matters_with_a_motor() {
        let own_id = ItemId { user: 1, number: 1 };
        for (engine, expected) in [
            ("engine 1\n", Purpose::Horn),
            ("engine 0\n", Purpose::Other),
            ("", Purpose::Other),
        ] {
            let config = Config::parse(format!("{engine}hornsound <kuid:1:2>\n").as_bytes());
            assert_eq!(needs(&config, own_id)[0].purpose, expected, "{engine}");
        }
    }
}
