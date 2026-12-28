use std::io;

use crate::{
    files::error::FileError,
    guest::client::SessionLost,
    link::error::LinkError,
};

/// Why a transfer ended early.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Broken {
    Link,
    Cancelled,
    File(FileError),
}

impl From<LinkError> for Broken {
    fn from(_: LinkError) -> Self {
        Self::Link
    }
}

impl From<SessionLost> for Broken {
    fn from(_: SessionLost) -> Self {
        Self::Link
    }
}

impl From<FileError> for Broken {
    fn from(error: FileError) -> Self {
        Self::File(error)
    }
}

/// Only for local files: the connection reports `LinkError`.
impl From<io::Error> for Broken {
    fn from(error: io::Error) -> Self {
        Self::File(error.into())
    }
}

pub async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T, FileError> + Send + 'static) -> Result<T, FileError> {
    tokio::task::spawn_blocking(work).await.unwrap_or(Err(FileError::Other))
}
