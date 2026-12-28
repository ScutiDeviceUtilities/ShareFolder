use serde::{de::DeserializeOwned, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use super::error::LinkError;

const MESSAGE: usize = 1024 * 1024;
pub const CHUNK: usize = 256 * 1024;

pub async fn read_raw(reader: &mut (impl AsyncRead + Unpin)) -> Result<Vec<u8>, LinkError> {
    let mut data = Vec::new();
    read_block(reader, &mut data, MESSAGE).await?;
    Ok(data)
}

pub async fn read_message<T: DeserializeOwned>(reader: &mut (impl AsyncRead + Unpin)) -> Result<T, LinkError> {
    Ok(serde_json::from_slice(&read_raw(reader).await?)?)
}

pub async fn write_message(writer: &mut (impl AsyncWrite + Unpin), message: &impl Serialize) -> Result<(), LinkError> {
    write_block(writer, &serde_json::to_vec(message)?, MESSAGE).await?;
    Ok(writer.flush().await?)
}

/// 0 is the end of the file.
pub async fn read_chunk(reader: &mut (impl AsyncRead + Unpin), buffer: &mut Vec<u8>) -> Result<usize, LinkError> {
    read_block(reader, buffer, CHUNK).await
}

pub async fn write_chunk(writer: &mut (impl AsyncWrite + Unpin), data: &[u8]) -> Result<(), LinkError> {
    write_block(writer, data, CHUNK).await
}

async fn read_block(reader: &mut (impl AsyncRead + Unpin), buffer: &mut Vec<u8>, limit: usize) -> Result<usize, LinkError> {
    let length = reader.read_u32().await? as usize;
    if length > limit {
        return Err(LinkError::TooLarge);
    }
    buffer.resize(length, 0);
    reader.read_exact(buffer).await?;
    Ok(length)
}

async fn write_block(writer: &mut (impl AsyncWrite + Unpin), data: &[u8], limit: usize) -> Result<(), LinkError> {
    if data.len() > limit {
        return Err(LinkError::TooLarge);
    }
    writer.write_u32(data.len() as u32).await?;
    Ok(writer.write_all(data).await?)
}
