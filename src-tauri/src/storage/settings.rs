use std::borrow::Cow;
use std::ffi::OsString;
use std::fs;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use rusqlite::{Connection, ErrorCode, Row};

use crate::files::names::RelPath;
use crate::link::message::Stamp;
use crate::link::person::{clean_avatar, clean_name};

const WIDE_PATH: &str = "utf16:";

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub name: String,
    pub avatar: u8,
    pub downloads: PathBuf,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Interrupted {
    pub path: RelPath,
    pub part: PathBuf,
    pub target: PathBuf,
    pub stamp: Stamp,
}

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("Could not prepare the settings files.")]
    Io(#[from] std::io::Error),
    #[error("Could not access the settings database.")]
    Database(#[from] rusqlite::Error),
    #[error("The settings database is damaged.")]
    Damaged,
    #[error("The settings store is unavailable.")]
    Unavailable,
    #[error("This path is not valid.")]
    InvalidPath,
    #[error("Could not encode settings data.")]
    Encoding(#[from] serde_json::Error),
}

impl StorageError {
    fn is_damage(&self) -> bool {
        match self {
            Self::Damaged => true,
            Self::Database(error) => matches!(
                error.sqlite_error_code(),
                Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)
            ),
            _ => false,
        }
    }
}

pub struct Store {
    connection: Mutex<Connection>,
    defaults: Settings,
}

impl Store {
    pub fn open(file: &Path, defaults: Settings) -> Result<Self, StorageError> {
        if let Some(parent) = file.parent().filter(|path| !path.as_os_str().is_empty()) {
            fs::create_dir_all(parent)?;
        }
        let connection = match connect(file) {
            Ok(connection) => connection,
            Err(error) if error.is_damage() => {
                fs::rename(file, file.with_file_name("settings.broken.db"))?;
                connect(file)?
            }
            Err(error) => return Err(error),
        };
        Ok(Self {
            connection: Mutex::new(connection),
            defaults,
        })
    }

    pub fn settings(&self) -> Settings {
        let Ok(db) = self.lock() else {
            return self.defaults.clone();
        };
        let name = read_setting(&db, "name")
            .filter(|name| clean_name(name).as_str() == name.as_str());
        let avatar = read_setting(&db, "avatar")
            .and_then(|value| value.parse::<u8>().ok())
            .filter(|&avatar| clean_avatar(avatar) == avatar);
        let downloads = read_setting(&db, "downloads").and_then(|value| decode_path(&value));
        Settings {
            name: name.unwrap_or_else(|| self.defaults.name.clone()),
            avatar: avatar.unwrap_or(self.defaults.avatar),
            downloads: downloads.unwrap_or_else(|| self.defaults.downloads.clone()),
        }
    }

    pub fn save_person(&self, name: &str, avatar: u8) -> Result<(), StorageError> {
        let mut db = self.lock()?;
        let tx = db.transaction()?;
        write_setting(&tx, "name", &clean_name(name))?;
        write_setting(&tx, "avatar", &clean_avatar(avatar).to_string())?;
        tx.commit()?;
        Ok(())
    }

    pub fn save_downloads(&self, folder: &Path) -> Result<(), StorageError> {
        let value = encode_path(folder)?;
        let db = self.lock()?;
        write_setting(&db, "downloads", value.as_ref())?;
        Ok(())
    }

    pub fn interrupted(&self) -> Vec<Interrupted> {
        let Ok(db) = self.lock() else {
            return Vec::new();
        };
        read_interrupted(&db).unwrap_or_default()
    }

    pub fn keep_interrupted(&self, item: &Interrupted) -> Result<(), StorageError> {
        let path = serde_json::to_string(&item.path)?;
        let part = encode_path(&item.part)?;
        let target = encode_path(&item.target)?;
        let stamp = serde_json::to_string(&item.stamp)?;
        self.lock()?.execute(
            "INSERT OR REPLACE INTO interrupted (path, part, target, stamp)
             VALUES (?1, ?2, ?3, ?4)",
            [path.as_str(), part.as_ref(), target.as_ref(), stamp.as_str()],
        )?;
        Ok(())
    }

    pub fn forget_interrupted(&self, part: &Path) -> Result<(), StorageError> {
        let part = encode_path(part)?;
        self.lock()?
            .execute("DELETE FROM interrupted WHERE part = ?1", [part.as_ref()])?;
        Ok(())
    }

    pub fn clear_interrupted(&self) -> Vec<Interrupted> {
        self.remove_interrupted().unwrap_or_default()
    }

    fn remove_interrupted(&self) -> Result<Vec<Interrupted>, StorageError> {
        let mut db = self.lock()?;
        let tx = db.transaction()?;
        let items = read_interrupted(&tx)?;
        tx.execute("DELETE FROM interrupted", [])?;
        tx.commit()?;
        Ok(items)
    }

    fn lock(&self) -> Result<MutexGuard<'_, Connection>, StorageError> {
        self.connection.lock().map_err(|_| StorageError::Unavailable)
    }
}

fn connect(file: &Path) -> Result<Connection, StorageError> {
    let db = Connection::open(file)?;
    let status: String = db.query_row("PRAGMA integrity_check(1)", [], |row| row.get(0))?;
    if status != "ok" {
        return Err(StorageError::Damaged);
    }
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS setting(key TEXT PRIMARY KEY, value TEXT);
         CREATE TABLE IF NOT EXISTS interrupted(
             part TEXT PRIMARY KEY NOT NULL,
             path TEXT NOT NULL,
             target TEXT NOT NULL,
             stamp TEXT NOT NULL
         );",
    )?;
    Ok(db)
}

fn read_setting(db: &Connection, key: &str) -> Option<String> {
    db.query_row("SELECT value FROM setting WHERE key = ?1", [key], |row| row.get(0))
        .ok()
}

fn write_setting(db: &Connection, key: &str, value: &str) -> rusqlite::Result<()> {
    db.execute(
        "INSERT OR REPLACE INTO setting (key, value) VALUES (?1, ?2)",
        [key, value],
    )?;
    Ok(())
}

fn read_interrupted(db: &Connection) -> rusqlite::Result<Vec<Interrupted>> {
    let mut statement =
        db.prepare("SELECT path, part, target, stamp FROM interrupted ORDER BY part")?;
    let mut rows = statement.query([])?;
    let mut items = Vec::new();
    while let Some(row) = rows.next()? {
        if let Some(item) = read_item(row) {
            items.push(item);
        }
    }
    Ok(items)
}

fn read_item(row: &Row<'_>) -> Option<Interrupted> {
    let path: String = row.get(0).ok()?;
    let part: String = row.get(1).ok()?;
    let target: String = row.get(2).ok()?;
    let stamp: String = row.get(3).ok()?;
    Some(Interrupted {
        path: serde_json::from_str(&path).ok()?,
        part: decode_path(&part)?,
        target: decode_path(&target)?,
        stamp: serde_json::from_str(&stamp).ok()?,
    })
}

fn encode_path(path: &Path) -> Result<Cow<'_, str>, StorageError> {
    if !valid_path(path) {
        return Err(StorageError::InvalidPath);
    }
    if let Some(text) = path.to_str() {
        return Ok(Cow::Borrowed(text));
    }
    // Preserve Windows paths with unpaired surrogates.
    let units: Vec<_> = path.as_os_str().encode_wide().collect();
    let data = serde_json::to_string(&units)?;
    Ok(Cow::Owned(format!("{WIDE_PATH}{data}")))
}

fn decode_path(value: &str) -> Option<PathBuf> {
    let path = if let Some(wide) = value.strip_prefix(WIDE_PATH) {
        let units: Vec<u16> = serde_json::from_str(wide).ok()?;
        PathBuf::from(OsString::from_wide(&units))
    } else {
        PathBuf::from(value)
    };
    valid_path(&path).then_some(path)
}

fn valid_path(path: &Path) -> bool {
    path.is_absolute() && !path.as_os_str().encode_wide().any(|unit| unit == 0)
}
