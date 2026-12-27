//! Works out what an item is: where it goes in the menu, its type, country and
//! period. All of it comes from codes in its config.txt.

use crate::config::Config;

/// The entries of the menu.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Section {
    Trains,
    Routes,
    Scenarios,
    Scenery,
    Track,
    Ground,
    Parts,
}

impl Section {
    pub const ALL: [Section; 7] = [
        Section::Trains,
        Section::Routes,
        Section::Scenarios,
        Section::Scenery,
        Section::Track,
        Section::Ground,
        Section::Parts,
    ];

    /// How it is written in the database.
    pub fn key(self) -> &'static str {
        match self {
            Section::Trains => "trains",
            Section::Routes => "routes",
            Section::Scenarios => "scenarios",
            Section::Scenery => "scenery",
            Section::Track => "track",
            Section::Ground => "ground",
            Section::Parts => "parts",
        }
    }

    pub fn from_key(key: &str) -> Section {
        let found = Section::ALL
            .into_iter()
            .find(|section| section.key() == key);
        found.unwrap_or(Section::Parts)
    }
}

/// Section and type of an item.
pub fn section(config: &Config) -> (Section, &'static str) {
    let kind = config.value("kind").to_lowercase();
    let class = config.value("category-class").to_uppercase();
    match kind.as_str() {
        "traincar" => (Section::Trains, train_type(&class)),
        "map" => (Section::Routes, "Route"),
        "activity" => (Section::Scenarios, "Scenario"),
        "profile" => (Section::Scenarios, "Session"),
        "industry" => (Section::Scenery, "Industries"),
        "buildable" => (Section::Scenery, "Buildings"),
        "scenery" => (Section::Scenery, scenery_type(&class)),
        "track" => (Section::Track, "Track, roads and walls"),
        "fixedtrack" => (Section::Track, "Fixed track"),
        "bridge" => (Section::Track, "Bridges and tunnels"),
        "mocrossing" => (Section::Track, "Crossings"),
        "mosignal" => (Section::Track, "Signals"),
        "mospeedboard" => (Section::Track, "Signs"),
        "mojunction" => (Section::Track, "Points levers"),
        "turntable" => (Section::Track, "Turntables"),
        "groundtexture" => (Section::Ground, "Ground"),
        "environment" => (Section::Ground, "Skies"),
        "water" => (Section::Ground, "Water"),
        "bogey" => (Section::Parts, "Bogeys"),
        "interior" => (Section::Parts, "Interiors"),
        "engine" | "steam-engine" => (Section::Parts, "Engine specs"),
        "enginesound" => (Section::Parts, "Engine sounds"),
        "hornsound" => (Section::Parts, "Horns"),
        "pantograph" => (Section::Parts, "Pantographs"),
        "product" => (Section::Parts, "Goods"),
        "drivercharacter" => (Section::Parts, "Drivers"),
        _ => (Section::Parts, "Other"),
    }
}

fn train_type(class: &str) -> &'static str {
    match class.get(..2).unwrap_or_default() {
        "AS" | "AT" => return "Steam",
        "AC" | "AD" | "AE" => return "Electric",
        "AL" | "AH" => return "Diesel",
        _ => {}
    }
    match class.chars().next() {
        Some('P') => "Coaches",
        Some('X' | 'C') => "Wagons",
        Some('R' | 'L') => "Units and trams",
        _ => "Other",
    }
}

fn scenery_type(class: &str) -> &'static str {
    match class.chars().next() {
        Some('B') => "Buildings",
        Some('F') => "Trees and plants",
        Some('W') => "Lineside objects",
        Some('V') => "Vehicles",
        Some('O') => "People and animals",
        _ => "Other",
    }
}

/// What a single item is called in the list of dependencies.
pub fn part_name(section: Section, kind: &str) -> String {
    match (section, kind) {
        (Section::Trains, _) => "Train",
        (Section::Routes, _) => "Route",
        (Section::Scenery, _) => "Scenery",
        (_, "Bogeys") => "Bogey",
        (_, "Interiors") => "Interior",
        (_, "Engine specs") => "Engine spec",
        (_, "Engine sounds") => "Engine sound",
        (_, "Horns") => "Horn",
        (_, "Pantographs") => "Pantograph",
        (_, "Track, roads and walls" | "Fixed track") => "Track",
        (_, "Bridges and tunnels") => "Bridge",
        (_, "Crossings") => "Crossing",
        (_, "Signals") => "Signal",
        (_, "Signs") => "Sign",
        (_, "Points levers") => "Points lever",
        (_, "Drivers") => "Driver",
        (_, "Other") => "Part",
        (_, other) => other,
    }
    .to_string()
}

pub fn country(config: &Config) -> &'static str {
    let region = config.first_of(&["category-region-0", "category-region", "region", "origin"]);
    // "UK;US" means both. The first one is where it is from.
    let region = region.split(';').next().unwrap_or_default().trim();
    let found = COUNTRIES.iter().find(|(code, name)| {
        code.eq_ignore_ascii_case(region) || name.eq_ignore_ascii_case(region)
    });
    found.map_or("", |(_, name)| name)
}

/// "1930s" for "1930s;1940s", 1930 or "1935".
pub fn period(config: &Config) -> String {
    let era = config.first_of(&["category-era-0", "category-era"]);
    let starts: Vec<&str> = era
        .char_indices()
        .filter_map(|(at, _)| era.get(at..at + 3))
        .collect();
    let decade = starts.into_iter().find(|digits| {
        ["18", "19", "20"].contains(&&digits[..digits.len().min(2)])
            && digits.bytes().all(|byte| byte.is_ascii_digit())
    });
    decade.map_or(String::new(), |digits| format!("{digits}0s"))
}

/// Trains that are repaints of each other get the same family, so that they
/// can share one card: "Class 24" for "Class 24 green 5052".
pub fn family(name: &str) -> String {
    let name = name.replace('_', " ");
    let words: Vec<&str> = name.split_whitespace().collect();
    for (at, before) in [(0, "BR"), (1, words.first().copied().unwrap_or_default())] {
        let (Some(class), Some(number)) = (words.get(at), words.get(at + 1)) else {
            continue;
        };
        let digits: String = number.chars().take_while(char::is_ascii_digit).collect();
        let known = at == 0 || RAILWAYS.contains(&before.to_uppercase().as_str());
        if class.eq_ignore_ascii_case("class") && !digits.is_empty() && known {
            return format!("{before} Class {digits}");
        }
    }
    let words = words.into_iter().map(without_running_number);
    let words: Vec<String> = words.filter(|word| !word.is_empty()).take(3).collect();
    words.join(" ")
}

/// Takes out parts with three or more digits in a row: "D5052" or "(4468)".
fn without_running_number(word: &str) -> String {
    let mut result = String::new();
    for part in word.split_inclusive(|c: char| !c.is_alphanumeric()) {
        let digits = part.split(|c: char| !c.is_ascii_digit());
        if digits.map(str::len).max().unwrap_or_default() < 3 {
            result.push_str(part);
        }
    }
    let nothing_left = !result.contains(char::is_alphanumeric);
    if nothing_left && word.contains(char::is_alphanumeric) {
        return String::new();
    }
    result
}

const RAILWAYS: [&str; 9] = [
    "BR", "DB", "NS", "SNCF", "PKP", "DSB", "NSWGR", "OEBB", "SJ",
];

const COUNTRIES: [(&str, &str); 44] = [
    ("UK", "United Kingdom"),
    ("GB", "United Kingdom"),
    ("US", "United States"),
    ("USA", "United States"),
    ("DE", "Germany"),
    ("AU", "Australia"),
    ("NL", "Netherlands"),
    ("PL", "Poland"),
    ("AT", "Austria"),
    ("FR", "France"),
    ("SE", "Sweden"),
    ("DK", "Denmark"),
    ("CA", "Canada"),
    ("ES", "Spain"),
    ("HU", "Hungary"),
    ("BE", "Belgium"),
    ("CZ", "Czech Republic"),
    ("CH", "Switzerland"),
    ("IT", "Italy"),
    ("NZ", "New Zealand"),
    ("NO", "Norway"),
    ("FI", "Finland"),
    ("JP", "Japan"),
    ("CN", "China"),
    ("RU", "Russia"),
    ("CL", "Chile"),
    ("PT", "Portugal"),
    ("SK", "Slovakia"),
    ("IE", "Ireland"),
    ("ZA", "South Africa"),
    ("IN", "India"),
    ("RO", "Romania"),
    ("BR", "Brazil"),
    ("GR", "Greece"),
    ("MX", "Mexico"),
    ("LU", "Luxembourg"),
    ("YU", "Yugoslavia"),
    ("SI", "Slovenia"),
    ("HR", "Croatia"),
    ("EE", "Estonia"),
    ("UA", "Ukraine"),
    ("AR", "Argentina"),
    ("Britain", "United Kingdom"),
    ("England", "United Kingdom"),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn config(text: &str) -> Config {
        Config::parse(text.as_bytes())
    }

    #[test]
    fn items_go_to_the_right_section() {
        let train = config("kind \"traincar\"\ncategory-class \"AS\"");
        assert_eq!(section(&train), (Section::Trains, "Steam"));
        let unknown = config("kind \"something\"");
        assert_eq!(section(&unknown), (Section::Parts, "Other"));
    }

    #[test]
    fn countries_and_periods_are_recognised() {
        assert_eq!(
            country(&config("category-region-0 \"UK\"")),
            "United Kingdom"
        );
        assert_eq!(country(&config("category-region \"de;at\"")), "Germany");
        assert_eq!(country(&config("region \"Nowhere\"")), "");
        assert_eq!(period(&config("category-era-0 \"1930s\"")), "1930s");
        assert_eq!(period(&config("category-era-0 2000")), "2000s");
        assert_eq!(period(&config("category-era \"1880s;1890s\"")), "1880s");
        assert_eq!(period(&config("category-era-0 \"none\"")), "");
    }

    #[test]
    fn repaints_belong_to_one_family() {
        for (name, expected) in [
            ("Class 24 green D5052", "BR Class 24"),
            ("DB_Class_103 red", "DB Class 103"),
            ("Boxcar 40ft brown 12345", "Boxcar 40ft brown"),
            ("Tank (4468) blue long name", "Tank blue long"),
            ("12345", ""),
        ] {
            assert_eq!(family(name), expected, "{name}");
        }
    }
}
