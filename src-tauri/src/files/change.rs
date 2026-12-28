use std::{fs, io, path::Path};

use windows::{
    core::PCWSTR,
    Win32::Storage::FileSystem::{MoveFileExW, MOVE_FILE_FLAGS},
};

use super::error::FileError;
use super::guard::{Held, ShareRoot};
use super::names::RelPath;
use super::recycle::recycle;
use crate::platform::path::wide_path;

pub fn create_folder(root: &ShareRoot, path: &RelPath) -> Result<(), FileError> {
    let (parent, name) = hold_parent(root, path)?;
    fs::create_dir(parent.path.join(name))?;
    Ok(())
}

pub fn rename(root: &ShareRoot, from: &RelPath, to: &RelPath) -> Result<(), FileError> {
    if from.is_root() || to.is_root() || from == to || is_descendant(from, to) {
        return Err(FileError::NotAllowed);
    }
    let (_source_parent, _) = hold_parent(root, from)?;
    let (target_parent, name) = hold_parent(root, to)?;
    let target = target_parent.path.join(name);
    let source = root.hold(from)?;
    drop(source.file);
    move_new(&source.path, &target)
}

pub fn delete(root: &ShareRoot, path: &RelPath) -> Result<(), FileError> {
    let (_parent, _) = hold_parent(root, path)?;
    let item = root.hold(path)?;
    drop(item.file);
    recycle(&item.path)
}

fn hold_parent<'a>(root: &ShareRoot, path: &'a RelPath) -> Result<(Held, &'a str), FileError> {
    if path.is_root() {
        return Err(FileError::NotAllowed);
    }
    let (parent, name) = path.parent_and_name()?;
    let parent = root.hold(&parent)?;
    if !parent.file.metadata()?.is_dir() {
        return Err(FileError::NotFound);
    }
    Ok((parent, name))
}

fn is_descendant(from: &RelPath, to: &RelPath) -> bool {
    from.parts().len() < to.parts().len()
        && from.parts().iter().zip(to.parts()).all(|(a, b)| a.to_lowercase() == b.to_lowercase())
}

pub fn move_new(from: &Path, to: &Path) -> Result<(), FileError> {
    let from = wide_path(from)?;
    let to = wide_path(to)?;
    unsafe { MoveFileExW(PCWSTR(from.as_ptr()), PCWSTR(to.as_ptr()), MOVE_FILE_FLAGS(0)) }
        .map_err(|error| {
            // The low word of the HRESULT holds the Win32 error.
            io::Error::from_raw_os_error(error.code().0 & 0xffff).into()
        })
}
