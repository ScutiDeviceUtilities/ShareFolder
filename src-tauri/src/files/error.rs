use std::io;

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::{ERROR_DISK_FULL, ERROR_HANDLE_DISK_FULL, ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION};

/// Goes to the other laptop: never holds a path.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, thiserror::Error)]
pub enum FileError {
    #[error("This name cannot be used.")]
    BadName,
    #[error("This item is not there any more.")]
    NotFound,
    #[error("Windows does not allow access to this item, or another program uses it.")]
    NoAccess,
    #[error("The host allows viewing only.")]
    NotAllowed,
    #[error("An item with this name already exists.")]
    Exists,
    #[error("This is a link, and links are not shared.")]
    Link,
    #[error("Windows cannot move this item to the Recycle Bin, so it was kept.")]
    NotRecyclable,
    #[error("The disk is full.")]
    DiskFull,
    #[error("The file changed during the transfer.")]
    Changed,
    #[error("The file arrived damaged.")]
    Damaged,
    #[error("The connection was lost.")]
    Lost,
    #[error("The file could not be read or written.")]
    Other,
}

impl From<io::Error> for FileError {
    fn from(error: io::Error) -> Self {
        let code = error.raw_os_error().map(|code| code as u32);
        if [ERROR_DISK_FULL.0, ERROR_HANDLE_DISK_FULL.0].map(Some).contains(&code) {
            return Self::DiskFull;
        }
        if [ERROR_SHARING_VIOLATION.0, ERROR_LOCK_VIOLATION.0].map(Some).contains(&code) {
            return Self::NoAccess;
        }
        match error.kind() {
            io::ErrorKind::NotFound => Self::NotFound,
            io::ErrorKind::PermissionDenied => Self::NoAccess,
            io::ErrorKind::AlreadyExists => Self::Exists,
            _ => Self::Other,
        }
    }
}
