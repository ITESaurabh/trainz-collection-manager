//! Reads config.txt, the file that describes an addon.
//!
//! Most of these files were typed by hand, so the reader takes what it can
//! get: a missing "}" or quote never makes an addon unreadable.

use crate::text;

/// Deeper levels are ignored, so that a harmful file cannot exhaust the stack.
const MAX_DEPTH: usize = 50;

pub struct Config {
    pub settings: Vec<Setting>,
}

/// One line, such as `name "Class 24"`, or a name with a { } block after it.
pub struct Setting {
    pub name: String,
    pub value: String,
    pub children: Vec<Setting>,
}

impl Config {
    pub fn parse(bytes: &[u8]) -> Config {
        let text = text::for_display(bytes);
        let mut reader = Reader {
            rest: text.trim_start_matches('\u{FEFF}'),
        };
        let mut settings = Vec::new();
        // A "}" too many ends the outer level early, so go on until the end.
        while !reader.rest.is_empty() {
            settings.extend(reader.level(0));
        }
        Config { settings }
    }

    /// The value of a setting outside all blocks, or "" if it is not there.
    pub fn value(&self, name: &str) -> &str {
        self.settings
            .iter()
            .find(|setting| setting.name.eq_ignore_ascii_case(name))
            .map_or("", |setting| &setting.value)
    }

    /// The first of these settings that has a value.
    pub fn first_of(&self, names: &[&str]) -> &str {
        let mut values = names.iter().map(|name| self.value(name));
        values.find(|value| !value.is_empty()).unwrap_or_default()
    }

    /// The name to show for an addon. The game prefers `username` as well.
    pub fn title(&self) -> &str {
        self.first_of(&["username", "name", "asset-filename"])
    }
}

struct Reader<'a> {
    rest: &'a str,
}

impl<'a> Reader<'a> {
    /// Reads settings up to and including the next "}".
    fn level(&mut self, depth: usize) -> Vec<Setting> {
        let mut settings: Vec<Setting> = Vec::new();
        loop {
            self.rest = self.rest.trim_start();
            if self.rest.is_empty() {
                return settings;
            }
            if self.rest.starts_with("//") || self.rest.starts_with(';') {
                self.take_line();
                continue;
            }
            match self.take_word() {
                "}" => return settings,
                "{}" => {}
                "{" => {
                    let mut children = Vec::new();
                    if depth < MAX_DEPTH {
                        children = self.level(depth + 1);
                    }
                    if let Some(owner) = settings.last_mut() {
                        owner.children = children;
                    }
                }
                name => settings.push(Setting {
                    name: name.to_string(),
                    value: self.value().trim().to_string(),
                    children: Vec::new(),
                }),
            }
        }
    }

    fn value(&mut self) -> &'a str {
        self.rest = self.rest.trim_start_matches([' ', '\t']);
        if let Some(text) = self.rest.strip_prefix('"') {
            self.rest = text;
            let value = self.take_until(&['"']);
            // Whatever follows the closing quote on this line has no meaning.
            self.take_line();
            value
        } else if matches!(self.next_word(), "{" | "{}") {
            ""
        } else {
            self.take_line()
        }
    }

    /// Braces only count when they stand alone, as in Auran's own tools. Names
    /// can contain them: `{_loop_1 "{ Loop 1"`, or `obsolete-table{`.
    fn next_word(&self) -> &'a str {
        self.rest.split_whitespace().next().unwrap_or_default()
    }

    fn take_word(&mut self) -> &'a str {
        let word = self.next_word();
        self.rest = &self.rest[word.len()..];
        word
    }

    fn take_line(&mut self) -> &'a str {
        self.take_until(&['\r', '\n'])
    }

    fn take_until(&mut self, stops: &[char]) -> &'a str {
        let end = self.rest.find(stops).unwrap_or(self.rest.len());
        let (taken, rest) = self.rest.split_at(end);
        self.rest = rest;
        taken
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_ways_people_write_it() {
        let config = Config::parse(
            b"\xEF\xBB\xBFkuid\t\t<kuid:1:2>\r\n\
            // name \"not this one\"\r\n\
            Name \"Class 24\"\r\n\
            description \"two\r\nlines { }\"\r\n\
            company\r\n\
            mesh-table {\r\n  default\r\n  {\r\n    mesh \"a.im\"\r\n    name \"inner\"\r\n  }\r\n}\r\n\
            obsolete-table {}\r\n\
            queues{ \r\n\
            {_loop_1 \"{ Loop 1\"\r\n\
            kind traincar",
        );
        assert_eq!(config.value("kuid"), "<kuid:1:2>");
        assert_eq!(config.value("name"), "Class 24");
        assert_eq!(config.title(), "Class 24");
        assert_eq!(config.value("description"), "two\r\nlines { }");
        assert_eq!(config.value("company"), "");
        assert_eq!(config.value("kind"), "traincar");
        assert_eq!(config.value("mesh"), "");
        assert_eq!(config.value("{_loop_1"), "{ Loop 1");

        let mesh_table = &config.settings[4];
        assert_eq!(mesh_table.name, "mesh-table");
        assert_eq!(mesh_table.children[0].children[0].value, "a.im");
    }

    #[test]
    fn broken_blocks_do_not_hide_the_rest() {
        assert_eq!(
            Config::parse(b"a {\nb 1\n}\n}\n}\nkind x").value("kind"),
            "x"
        );
        assert_eq!(Config::parse(b"kind x\na {\nb {\n").value("kind"), "x");
        assert_eq!(Config::parse(b"kind x\nname \"open").value("name"), "open");
    }

    #[test]
    fn endless_nesting_does_not_crash() {
        Config::parse("a { ".repeat(100_000).as_bytes());
    }
}
