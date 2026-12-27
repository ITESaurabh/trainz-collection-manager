//! `library.db`, an ordinary SQLite file. It only holds what a scan can find
//! again, so it can be deleted at any time.

use std::path::Path;

use rusqlite::{Connection, OpenFlags, OptionalExtension, Row, params};

use super::describe::{Section, family};
use super::item::{Item, Need, Purpose, sort_text};
use super::new_item::NewItem;
use crate::error::{Error, Result};
use crate::id::{ItemId, VersionId};
use crate::read::seven_zip::Entry;

/// Goes up when the tables change, or what `new_item.rs` finds for them. Older
/// data is then scanned again.
const DATA_VERSION: i32 = 3;

/// From version 2 to 3 without a new scan. Version 2 was never released, so
/// this can go some day.
const NEW_WORDS: &str = "
    BEGIN;
    UPDATE item SET kind = 'Bogeys' WHERE section = 'parts' AND kind = 'Wheels';
    UPDATE item SET kind = 'Interiors' WHERE section = 'parts' AND kind = 'Cabs';
    UPDATE need SET purpose = 'mesh' WHERE purpose = '3D model';
    UPDATE need SET purpose = 'bogeys' WHERE purpose = 'wheels';
    UPDATE need SET purpose = 'interior' WHERE purpose = 'cab';
    UPDATE need SET purpose = 'engine spec' WHERE purpose = 'engine specs';
    PRAGMA user_version = 3;
    COMMIT;
";

const TABLES: &str = "
    CREATE TABLE file (
        id INTEGER PRIMARY KEY,
        path TEXT NOT NULL UNIQUE,  -- inside the collection
        size INTEGER NOT NULL,      -- -1 while it is being read
        modified INTEGER NOT NULL,
        error TEXT NOT NULL DEFAULT ''
    );
    CREATE TABLE item (
        id INTEGER PRIMARY KEY,
        file INTEGER NOT NULL REFERENCES file ON DELETE CASCADE,
        place TEXT NOT NULL,        -- path inside an archive
        entries TEXT NOT NULL,      -- its files in the archive
        user INTEGER NOT NULL, number INTEGER NOT NULL, version INTEGER NOT NULL,
        name TEXT NOT NULL, author TEXT NOT NULL,
        section TEXT NOT NULL, kind TEXT NOT NULL,
        country TEXT NOT NULL, period TEXT NOT NULL,
        description TEXT NOT NULL, build REAL NOT NULL,
        size INTEGER NOT NULL, unpacked_size INTEGER NOT NULL
    );
    CREATE INDEX item_file ON item (file);
    CREATE TABLE need (
        item INTEGER NOT NULL REFERENCES item ON DELETE CASCADE,
        user INTEGER NOT NULL, number INTEGER NOT NULL,
        purpose TEXT NOT NULL
    );
    CREATE INDEX need_item ON need (item);
    CREATE TABLE replaces (
        item INTEGER NOT NULL REFERENCES item ON DELETE CASCADE,
        user INTEGER NOT NULL, number INTEGER NOT NULL
    );
    CREATE INDEX replaces_item ON replaces (item);
    CREATE TABLE picture (
        item INTEGER PRIMARY KEY REFERENCES item ON DELETE CASCADE,
        jpeg BLOB NOT NULL,
        photo INTEGER NOT NULL      -- date of the photo, 0 if from the addon
    );
";

/// Everything `items` reads, once more and close together. In the tables it is
/// scattered between the pictures, and a hard disk needs a minute to collect it.
const LISTS: &str = "
    CREATE INDEX IF NOT EXISTS item_list ON item (
        id, user, number, version, name, author, section, kind, country, period,
        build, size, unpacked_size
    );
    CREATE INDEX IF NOT EXISTS need_list ON need (item, user, number, purpose);
";
const ITEMS: &str = "
    SELECT id, user, number, version, name, author, section, kind, country, period,
        build, size, unpacked_size
    FROM item ORDER BY id";
const NEEDS: &str = "SELECT item, user, number, purpose FROM need ORDER BY item";

pub struct Database(Connection);

/// A file the library knows already.
pub struct KnownFile {
    pub id: i64,
    pub path: String,
    pub size: i64,
    pub modified: i64,
}

/// What is only looked up for one item at a time.
pub struct Details {
    pub description: String,
    /// The .cdp, folder or archive it is in.
    pub file: String,
    /// Path inside the archive, or empty.
    pub place: String,
    pub entries: Vec<Entry>,
}

impl Database {
    /// Opens the file, and creates it if it is not there yet.
    pub fn open(path: &Path) -> Result<Database> {
        let connection = Connection::open(path)?;
        // Without the last one, a scan would lock the file the whole time, and
        // the window could not show anything until it is done.
        connection.execute_batch(
            "PRAGMA foreign_keys = ON; PRAGMA synchronous = NORMAL; PRAGMA cache_spill = OFF;",
        )?;
        match data_version(&connection)? {
            DATA_VERSION => {}
            newer if newer > DATA_VERSION => return Err(Error::NewerData),
            2 => connection.execute_batch(NEW_WORDS)?,
            _ => {
                connection.execute_batch(
                    "DROP TABLE IF EXISTS picture; DROP TABLE IF EXISTS replaces;
                    DROP TABLE IF EXISTS need; DROP TABLE IF EXISTS item;
                    DROP TABLE IF EXISTS file;",
                )?;
                connection.execute_batch(TABLES)?;
                connection.pragma_update(None, "user_version", DATA_VERSION)?;
            }
        }
        Ok(Database(connection))
    }

    pub fn open_read_only(path: &Path) -> Result<Database> {
        let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        Ok(Database(connection))
    }

    // Writing. Everything between `begin` and `commit` is saved at once, which
    // is hundreds of times faster than saving every row.

    pub fn begin(&self) -> Result<()> {
        Ok(self.0.execute_batch("BEGIN")?)
    }

    pub fn commit(&self) -> Result<()> {
        Ok(self.0.execute_batch("COMMIT")?)
    }

    pub fn files(&self) -> Result<Vec<KnownFile>> {
        let mut query = self
            .0
            .prepare("SELECT id, path, size, modified FROM file")?;
        let rows = query.query_map([], |row| {
            Ok(KnownFile {
                id: row.get(0)?,
                path: row.get(1)?,
                size: row.get(2)?,
                modified: row.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn delete_file(&self, id: i64) -> Result<()> {
        self.0.execute("DELETE FROM file WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Adds a file that is about to be read. If the scan stops halfway, its
    /// size of -1 makes the next scan read it again.
    pub fn start_file(&self, path: &str) -> Result<i64> {
        self.0.execute(
            "INSERT INTO file (path, size, modified) VALUES (?1, -1, 0)",
            [path],
        )?;
        Ok(self.0.last_insert_rowid())
    }

    pub fn finish_file(&self, id: i64, size: u64, modified: i64, error: &str) -> Result<()> {
        self.0.execute(
            "UPDATE file SET size = ?2, modified = ?3, error = ?4 WHERE id = ?1",
            params![id, size as i64, modified, error],
        )?;
        Ok(())
    }

    pub fn insert_item(&self, file: i64, item: &NewItem) -> Result<()> {
        let VersionId { id, version } = item.id;
        self.0
            .prepare_cached(
                "INSERT INTO item (file, place, entries, user, number, version, name, author,
                section, kind, country, period, description, build, size, unpacked_size)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
            )?
            .execute(params![
                file,
                item.place,
                item.entries,
                id.user,
                id.number,
                version,
                item.name,
                item.author,
                item.section.key(),
                item.kind,
                item.country,
                item.period,
                item.description,
                item.build,
                item.size as i64,
                item.unpacked_size as i64
            ])?;
        let key = self.0.last_insert_rowid();
        for need in &item.needs {
            self.0
                .prepare_cached("INSERT INTO need VALUES (?1, ?2, ?3, ?4)")?
                .execute(params![
                    key,
                    need.id.user,
                    need.id.number,
                    need.purpose.text()
                ])?;
        }
        for old in &item.replaces {
            self.0
                .prepare_cached("INSERT INTO replaces VALUES (?1, ?2, ?3)")?
                .execute(params![key, old.user, old.number])?;
        }
        if let Some(jpeg) = &item.picture {
            self.set_picture(key, jpeg, 0)?;
        }
        Ok(())
    }

    pub fn set_picture(&self, item: i64, jpeg: &[u8], photo: i64) -> Result<()> {
        self.0
            .prepare_cached("INSERT OR REPLACE INTO picture VALUES (?1, ?2, ?3)")?
            .execute(params![item, jpeg, photo])?;
        Ok(())
    }

    // Reading

    /// Only after a scan, because then the lists end up in one piece.
    pub fn make_lists(&self) -> Result<()> {
        Ok(self.0.execute_batch(LISTS)?)
    }

    pub fn items(&self) -> Result<Vec<Item>> {
        let mut query = self.0.prepare(ITEMS)?;
        let mut items = query
            .query_map([], read_item)?
            .collect::<rusqlite::Result<Vec<Item>>>()?;

        // Both tables are in the order of the items, so one pass is enough.
        let mut query = self.0.prepare(NEEDS)?;
        let mut rows = query.query([])?;
        let mut at = 0;
        while let Some(row) = rows.next()? {
            let need = Need {
                id: read_id(row, 1)?,
                purpose: Purpose::from_text(row.get_ref(3)?.as_str().unwrap_or_default()),
            };
            at = position_of(&items, row.get(0)?, at);
            items[at].needs.push(need);
        }
        let mut query = self.0.prepare("SELECT * FROM replaces ORDER BY item")?;
        let mut rows = query.query([])?;
        let mut at = 0;
        while let Some(row) = rows.next()? {
            at = position_of(&items, row.get(0)?, at);
            let old = read_id(row, 1)?;
            items[at].replaces.push(old);
        }
        Ok(items)
    }

    pub fn details(&self, item: i64) -> Result<Details> {
        let details = self.0.query_row(
            "SELECT description, path, place, entries
            FROM item JOIN file ON file.id = item.file WHERE item.id = ?1",
            [item],
            |row| {
                let entries: String = row.get(3)?;
                Ok(Details {
                    description: row.get(0)?,
                    file: row.get(1)?,
                    place: row.get(2)?,
                    entries: entries.lines().filter_map(Entry::from_line).collect(),
                })
            },
        )?;
        Ok(details)
    }

    pub fn picture(&self, item: i64) -> Result<Option<Vec<u8>>> {
        let mut query = self
            .0
            .prepare_cached("SELECT jpeg FROM picture WHERE item = ?1")?;
        Ok(query.query_row([item], |row| row.get(0)).optional()?)
    }

    pub fn item_ids(&self) -> Result<Vec<(i64, ItemId)>> {
        let mut query = self.0.prepare("SELECT id, user, number FROM item")?;
        let rows = query.query_map([], |row| Ok((row.get(0)?, read_id(row, 1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Items with a small picture made from a photo, and the date of the photo.
    pub fn photo_dates(&self) -> Result<Vec<(i64, i64)>> {
        let mut query = self
            .0
            .prepare("SELECT item, photo FROM picture WHERE photo > 0")?;
        let rows = query.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Files that could not be read, with the reason.
    pub fn problems(&self) -> Result<Vec<(String, String)>> {
        let mut query = self
            .0
            .prepare("SELECT path, error FROM file WHERE error <> '' ORDER BY path")?;
        let rows = query.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

fn data_version(connection: &Connection) -> Result<i32> {
    Ok(connection.query_row("PRAGMA user_version", [], |row| row.get(0))?)
}

fn read_item(row: &Row) -> rusqlite::Result<Item> {
    let name: String = row.get(4)?;
    let author: String = row.get(5)?;
    let section = Section::from_key(row.get_ref(6)?.as_str().unwrap_or_default());
    let kind: String = row.get(7)?;
    let country: String = row.get(8)?;
    let period: String = row.get(9)?;
    let family = match section {
        Section::Trains => family(&name),
        _ => String::new(),
    };
    let search_text = [&name, &family, &author, &country, &kind, &period]
        .map(String::as_str)
        .join(" ")
        .to_lowercase();
    let group = if family.is_empty() { &name } else { &family };
    Ok(Item {
        key: row.get(0)?,
        id: VersionId {
            id: read_id(row, 1)?,
            version: row.get(3)?,
        },
        sort_text: format!("{}\t{}", sort_text(group), sort_text(&name)),
        name,
        author,
        section,
        kind,
        country,
        period,
        family,
        build: row.get(10)?,
        size: row.get::<_, i64>(11)? as u64,
        unpacked_size: row.get::<_, i64>(12)? as u64,
        needs: Vec::new(),
        replaces: Vec::new(),
        search_text,
    })
}

fn read_id(row: &Row, first_column: usize) -> rusqlite::Result<ItemId> {
    Ok(ItemId {
        user: row.get(first_column)?,
        number: row.get(first_column + 1)?,
    })
}

fn position_of(items: &[Item], key: i64, start: usize) -> usize {
    let ahead = items[start..].iter().position(|item| item.key == key);
    start + ahead.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_reads_only_the_lists() {
        let database = Database(Connection::open_in_memory().unwrap());
        database.0.execute_batch(TABLES).unwrap();
        database.make_lists().unwrap();
        for (query, list) in [(ITEMS, "item_list"), (NEEDS, "need_list")] {
            let plan: String = database
                .0
                .query_row(&format!("EXPLAIN QUERY PLAN {query}"), [], |row| row.get(3))
                .unwrap();
            assert!(plan.ends_with(&format!("COVERING INDEX {list}")), "{plan}");
        }
    }
}
