use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ, FILE_SHARE_WRITE, GETFINALPATHNAMEBYHANDLE_FLAGS,
    GetFinalPathNameByHandleW,
};

use super::error::FileError;
use super::names::RelPath;

/// The share root, resolved once to its final (`\\?\`) path. The open handle
/// keeps the folder from being renamed or replaced underneath us.
pub struct ShareRoot {
    path: PathBuf,
    _hold: File,
}

/// An item held open below the share root. Its `path` stays valid while this lives.
pub struct Held {
    pub file: File,
    pub path: PathBuf,
}

impl ShareRoot {
    /// Open a folder and resolve it once to its final path, so a folder reached
    /// through a link is stored as its real target.
    pub fn open(folder: &Path) -> Result<Self, FileError> {
        let file = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
            .open(folder)?;
        if !file.metadata()?.file_type().is_dir() {
            return Err(FileError::NotFound);
        }
        let path = final_path(&file)?;
        Ok(Self { path, _hold: file })
    }

    /// Hold an item below the root open. Refuses links, junctions and short-name
    /// aliases: the final path of the open handle must equal root + names.
    pub fn hold(&self, rel: &RelPath) -> Result<Held, FileError> {
        let path = rel
            .parts()
            .iter()
            .fold(self.path.clone(), |p, name| p.join(name));
        let file = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0)
            .custom_flags(
                FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0,
            )
            .open(&path)?;
        if file.metadata()?.file_type().is_symlink() {
            return Err(FileError::Link);
        }
        if final_path(&file)? != path {
            return Err(FileError::Link);
        }
        Ok(Held { file, path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Folder name; for a drive root such as `D:\` this is `D:`.
    pub fn name(&self) -> String {
        match self.path.file_name().and_then(|n| n.to_str()) {
            Some(name) if !name.is_empty() => name.to_string(),
            _ => self
                .path
                .to_string_lossy()
                .trim_end_matches('\\')
                .rsplit('\\')
                .next()
                .unwrap_or_default()
                .to_string(),
        }
    }

    /// Whether the root can still be read (for example the drive is still there).
    pub fn is_there(&self) -> bool {
        std::fs::metadata(&self.path).is_ok()
    }
}

/// Final path of an open handle, grown into a larger buffer when it is too small.
pub fn final_path(file: &File) -> Result<PathBuf, FileError> {
    let mut buf: Vec<u16> = vec![0; 256];
    loop {
        let needed = unsafe {
            GetFinalPathNameByHandleW(HANDLE(file.as_raw_handle()), &mut buf, GETFINALPATHNAMEBYHANDLE_FLAGS(0))
        };
        if needed == 0 {
            return Err(io::Error::last_os_error().into());
        }
        let needed = needed as usize;
        if needed < buf.len() {
            buf.truncate(needed);
            return Ok(PathBuf::from(OsString::from_wide(&buf)));
        }
        buf.resize(needed + 1, 0);
    }
}
