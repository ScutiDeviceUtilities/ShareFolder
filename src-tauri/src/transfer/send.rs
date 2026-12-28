use std::fs::File;

use ring::digest::{Context, SHA256};
use tokio::io::{AsyncReadExt, AsyncWrite};

use super::broken::Broken;
use crate::{
    files::{error::FileError, list::stamp},
    link::{
        error::LinkError,
        frame::{write_chunk, write_message, CHUNK},
        message::{Bytes32, End, Stamp},
    },
};

/// Sends the file from `from` on. The hash covers the whole file, so the other side can check a resumed one.
pub async fn send(
    stream: &mut (impl AsyncWrite + Unpin),
    file: File,
    from: u64,
    expected: Stamp,
    progress: impl FnMut(u64),
) -> Result<(), Broken> {
    let result = copy(stream, file, from, expected, progress).await?;
    write_chunk(stream, &[]).await?;
    let end = match result {
        Ok(sha256) => End::Complete { sha256 },
        Err(error) => End::Failed { error },
    };
    write_message(stream, &end).await?;
    Ok(result.map(|_| ())?)
}

async fn copy(
    stream: &mut (impl AsyncWrite + Unpin),
    file: File,
    from: u64,
    expected: Stamp,
    mut progress: impl FnMut(u64),
) -> Result<Result<Bytes32, FileError>, LinkError> {
    let mut file = tokio::fs::File::from_std(file);
    let mut hash = Context::new(&SHA256);
    let mut buffer = vec![0; CHUNK];
    let mut at = 0;
    while at < expected.size {
        let edge = if at < from { from } else { expected.size };
        let most = (edge - at).min(CHUNK as u64) as usize;
        let read = match file.read(&mut buffer[..most]).await {
            Ok(0) => return Ok(Err(FileError::Changed)),
            Ok(read) => read,
            Err(error) => return Ok(Err(error.into())),
        };
        hash.update(&buffer[..read]);
        at += read as u64;
        if at > from {
            write_chunk(stream, &buffer[..read]).await?;
            progress(at);
        }
    }
    Ok(match file.metadata().await.map_err(FileError::from).and_then(|now| stamp(&now)) {
        Ok(now) if now == expected => digest(hash),
        Ok(_) => Err(FileError::Changed),
        Err(error) => Err(error),
    })
}

pub(super) fn digest(hash: Context) -> Result<Bytes32, FileError> {
    hash.finish().as_ref().try_into().map_err(|_| FileError::Other)
}
