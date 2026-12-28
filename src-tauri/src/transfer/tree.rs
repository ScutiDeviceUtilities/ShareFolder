use std::{
    fs,
    path::{Path, PathBuf},
};

use super::{broken::Broken, info::Failure};
use crate::{
    files::{
        error::FileError,
        list::Kind,
        names::{RelPath, PART},
    },
    guest::client::GuestSession,
    link::message::{Answer, Ask},
};

const MOST_ITEMS: usize = 1_000_000;
const MOST_FAILURES: usize = 1000;

/// Everything below a folder, each folder before its content.
#[derive(Default)]
pub struct Tree {
    pub items: Vec<Item>,
    pub failures: Vec<Failure>,
}

pub struct Item {
    /// Below the top folder.
    pub path: RelPath,
    pub folder: bool,
    pub size: u64,
}

impl Tree {
    fn add(&mut self, item: Item) -> Result<(), FileError> {
        if self.items.len() >= MOST_ITEMS {
            return Err(FileError::Other);
        }
        self.items.push(item);
        Ok(())
    }
}

pub fn note(failures: &mut Vec<Failure>, path: String, error: FileError) {
    if failures.len() < MOST_FAILURES {
        failures.push(Failure { path, error });
    }
}

pub fn text(path: &RelPath) -> String {
    path.parts().join("/")
}

/// `grown` gets the size of each file found.
pub async fn remote(session: &GuestSession, top: &RelPath, mut grown: impl FnMut(u64)) -> Result<Tree, Broken> {
    let mut tree = Tree::default();
    let mut open = vec![RelPath::root()];
    while let Some(folder) = open.pop() {
        let mut after = None;
        loop {
            let path = below(top, &folder)?;
            let page = match session.ask(Ask::List { path, after: after.take() }).await? {
                Answer::Page(page) => page,
                Answer::Failed { error } if folder.is_root() => return Err(error.into()),
                Answer::Failed { error } => {
                    note(&mut tree.failures, text(&folder), error);
                    break;
                }
                Answer::Done => return Err(FileError::Other.into()),
            };
            for entry in page.entries {
                let path = match (entry.kind, folder.child(&entry.name)) {
                    (Kind::Link, _) => continue,
                    (Kind::File | Kind::Folder, Ok(path)) => path,
                    _ => {
                        note(&mut tree.failures, format!("{}/{}", text(&folder), entry.name).trim_start_matches('/').into(), FileError::NoAccess);
                        continue;
                    }
                };
                let is_folder = entry.kind == Kind::Folder;
                if is_folder {
                    open.push(path.clone());
                } else {
                    grown(entry.size);
                }
                tree.add(Item { path, folder: is_folder, size: entry.size })?;
            }
            after = page.next;
            if after.is_none() {
                break;
            }
        }
    }
    Ok(tree)
}

pub fn below(top: &RelPath, path: &RelPath) -> Result<RelPath, FileError> {
    path.parts().iter().try_fold(top.clone(), |path, name| path.child(name))
}

pub fn on_disk(top: &Path, path: &RelPath) -> PathBuf {
    path.parts().iter().fold(top.to_path_buf(), |path, name| path.join(name))
}

/// Blocks. Links are left out.
pub fn local(top: &Path) -> Result<Tree, FileError> {
    let mut tree = Tree::default();
    let mut open = vec![RelPath::root()];
    while let Some(folder) = open.pop() {
        let entries = match fs::read_dir(on_disk(top, &folder)) {
            Ok(entries) => entries,
            Err(error) if folder.is_root() => return Err(error.into()),
            Err(error) => {
                note(&mut tree.failures, text(&folder), error.into());
                continue;
            }
        };
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    note(&mut tree.failures, text(&folder), error.into());
                    break;
                }
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.to_lowercase().ends_with(PART) {
                continue;
            }
            let found = entry.metadata().map_err(FileError::from).and_then(|metadata| {
                let real = entry.file_name().into_string().map_err(|_| FileError::BadName)?;
                Ok((metadata, folder.child(&real)?))
            });
            match found {
                Ok((metadata, _)) if metadata.is_symlink() => (),
                Ok((metadata, path)) => {
                    let is_folder = metadata.is_dir();
                    if is_folder {
                        open.push(path.clone());
                    }
                    tree.add(Item { path, folder: is_folder, size: if is_folder { 0 } else { metadata.len() } })?;
                }
                Err(error) => note(&mut tree.failures, format!("{}/{name}", text(&folder)).trim_start_matches('/').into(), error),
            }
        }
    }
    Ok(tree)
}
