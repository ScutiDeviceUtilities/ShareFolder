use std::{collections::BTreeMap, fs, time::UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::error::FileError;
use super::guard::ShareRoot;
use super::names::{RelPath, PART};
use crate::link::message::Stamp;

const PAGE_SIZE: usize = 500;

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    pub kind: Kind,
    pub size: u64,
    /// Unix milliseconds.
    pub modified: i64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Kind {
    File,
    Folder,
    Link,
    Unavailable,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Page {
    pub entries: Vec<Entry>,
    /// The name after which the next page starts.
    pub next: Option<String>,
}

pub fn list(root: &ShareRoot, path: &RelPath, after: Option<&str>) -> Result<Page, FileError> {
    let folder = root.hold(path)?;
    if !folder.file.metadata()?.is_dir() {
        return Err(FileError::NotFound);
    }

    let after = after.map(|name| sort_key(name.to_owned()));
    let mut page = BTreeMap::new();
    let mut more = false;
    for item in fs::read_dir(&folder.path)? {
        let item = item?;
        let Ok(name) = item.file_name().into_string() else {
            continue;
        };
        let key = sort_key(name);
        if key.0.ends_with(PART) || after.as_ref().is_some_and(|cursor| &key <= cursor) {
            continue;
        }
        page.insert(key, item);
        if page.len() > PAGE_SIZE {
            page.pop_last();
            more = true;
        }
    }

    let mut entries = Vec::with_capacity(page.len());
    for ((_, name), item) in page {
        let (kind, size, modified) = match details(root, path, &name, &item) {
            Ok(details) => details,
            Err(FileError::Link) => (Kind::Link, 0, 0),
            Err(_) => (Kind::Unavailable, 0, 0),
        };
        entries.push(Entry { name, kind, size, modified });
    }
    let next = if more { entries.last().map(|entry| entry.name.clone()) } else { None };
    Ok(Page { entries, next })
}

fn sort_key(name: String) -> (String, String) {
    (name.to_lowercase(), name)
}

fn details(root: &ShareRoot, parent: &RelPath, name: &str, item: &fs::DirEntry) -> Result<(Kind, u64, i64), FileError> {
    let child = parent.child(name)?;
    let (kind, metadata) = if item.file_type()?.is_symlink() {
        (Kind::Link, item.metadata()?)
    } else {
        // Windows directory entries can expose metadata even when the item cannot be opened.
        let held = root.hold(&child)?;
        let metadata = held.file.metadata()?;
        let kind = if metadata.is_dir() { Kind::Folder } else { Kind::File };
        (kind, metadata)
    };
    let size = if kind == Kind::Folder { 0 } else { metadata.len() };
    Ok((kind, size, stamp(&metadata)?.modified))
}

pub fn stamp(metadata: &fs::Metadata) -> Result<Stamp, FileError> {
    let modified = match metadata.modified()?.duration_since(UNIX_EPOCH) {
        Ok(elapsed) => elapsed.as_millis() as i64,
        Err(before) => -(before.duration().as_millis() as i64),
    };
    Ok(Stamp { size: metadata.len(), modified })
}
