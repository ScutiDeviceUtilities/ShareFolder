use std::fs::File;

use ring::digest::{Context, SHA256};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncSeekExt, AsyncWriteExt};

use super::{broken::Broken, send::digest};
use crate::{
    files::error::FileError,
    link::{
        frame::{read_chunk, read_message, CHUNK},
        message::End,
    },
};

/// A part file, written and hashed up to `done`.
pub struct Partial {
    file: tokio::fs::File,
    hash: Context,
    pub done: u64,
}

impl Partial {
    pub fn new(file: File) -> Self {
        Self { file: tokio::fs::File::from_std(file), hash: Context::new(&SHA256), done: 0 }
    }

    /// Hashes what an earlier transfer wrote, so writing goes on behind it.
    pub async fn read(file: File) -> Result<Self, FileError> {
        let mut partial = Self::new(file);
        let mut buffer = vec![0; CHUNK];
        loop {
            let read = partial.file.read(&mut buffer).await?;
            if read == 0 {
                return Ok(partial);
            }
            partial.hash.update(&buffer[..read]);
            partial.done += read as u64;
        }
    }

    pub async fn restart(&mut self) -> Result<(), FileError> {
        self.file.set_len(0).await?;
        self.file.rewind().await?;
        self.hash = Context::new(&SHA256);
        self.done = 0;
        Ok(())
    }
}

/// Returns with the file closed and proven complete. `allowed` is asked before each write.
pub async fn receive(
    stream: &mut (impl AsyncRead + Unpin),
    mut partial: Partial,
    size: u64,
    allowed: impl Fn() -> Result<(), FileError>,
    mut progress: impl FnMut(u64),
) -> Result<(), Broken> {
    let mut buffer = Vec::with_capacity(CHUNK);
    loop {
        let read = read_chunk(stream, &mut buffer).await?;
        allowed()?;
        if read == 0 {
            break;
        }
        if read as u64 > size.saturating_sub(partial.done) {
            return Err(FileError::Damaged.into());
        }
        partial.file.write_all(&buffer).await?;
        partial.hash.update(&buffer);
        partial.done += read as u64;
        progress(partial.done);
    }
    partial.file.flush().await?;
    drop(partial.file.into_std().await);
    match read_message(stream).await? {
        End::Failed { error } => Err(error.into()),
        End::Complete { sha256 } if partial.done == size && digest(partial.hash)? == sha256 => Ok(()),
        End::Complete { .. } => Err(FileError::Damaged.into()),
    }
}
