use std::{fs, path::Path, sync::Arc, time::Duration};

use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite},
    sync::watch,
    time::timeout,
};
use tokio_util::sync::CancellationToken;

use super::{
    broken::{blocking, Broken},
    info::{Direction, TransferInfo, TransferState},
    meter::Meter,
    place::{free_space, move_free, reveal, PartFile},
    receive::{receive, Partial},
    send::send,
};
use crate::{
    files::{
        change::move_new,
        error::FileError,
        guard::{Held, ShareRoot},
        list::stamp,
        names::RelPath,
        recycle::recycle,
    },
    link::{
        frame::write_message,
        message::{Access, IfExists, Ready, Stamp, Stored, TransferStart},
    },
};

const DRAIN: Duration = Duration::from_secs(5);

/// One transfer of one guest, on the host.
pub struct Served {
    pub id: u32,
    pub guest: u32,
    pub root: Arc<ShareRoot>,
    pub access: watch::Receiver<Access>,
    pub stop: CancellationToken,
}

impl Served {
    async fn unless_stopped<T>(&self, work: impl std::future::Future<Output = Result<T, Broken>>) -> Result<T, Broken> {
        tokio::select! {
            biased;
            _ = self.stop.cancelled() => Err(Broken::Cancelled),
            result = work => result,
        }
    }
}

pub async fn serve<S>(stream: &mut S, start: TransferStart, served: Served, report: impl Fn(TransferInfo) + Send + Sync)
where
    S: AsyncRead + AsyncWrite + Unpin + Send,
{
    let (path, direction) = match &start {
        TransferStart::Download { path, .. } => (path, Direction::Download),
        TransferStart::Upload { path, .. } => (path, Direction::Upload),
    };
    let info = TransferInfo {
        id: served.id,
        direction,
        name: path.parts().last().cloned().unwrap_or_default(),
        guest: Some(served.guest),
        state: TransferState::Running,
        done: 0,
        total: 0,
        speed: 0,
        failures: Vec::new(),
    };
    match start {
        TransferStart::Download { path, from, expect } => download(stream, path, from, expect, &served, info, report).await,
        TransferStart::Upload { path, size, exists } => upload(stream, path, size, exists, &served, info, report).await,
    }
}

async fn download<S>(
    stream: &mut S,
    path: RelPath,
    from: u64,
    expect: Option<Stamp>,
    served: &Served,
    mut info: TransferInfo,
    report: impl Fn(TransferInfo),
) where
    S: AsyncRead + AsyncWrite + Unpin + Send,
{
    let root = served.root.clone();
    let opened = blocking(move || {
        let held = root.hold(&path)?;
        let metadata = held.file.metadata()?;
        if metadata.is_dir() {
            return Err(FileError::NotFound);
        }
        Ok((held.file, stamp(&metadata)?))
    });
    let (file, stamp) = match opened.await {
        Ok(opened) => opened,
        Err(error) => return refuse(stream, served, error).await,
    };
    let from = if expect == Some(stamp) && from <= stamp.size { from } else { 0 };
    info.total = stamp.size;
    info.done = from;
    report(info.clone());

    let result = {
        let mut meter = Meter::new(from);
        let progress = |done| {
            info.done = done;
            if let Some(speed) = meter.due(done) {
                info.speed = speed;
                report(info.clone());
            }
        };
        served.unless_stopped(async {
            write_message(stream, &Ready::Go { stamp }).await?;
            send(stream, file, from, stamp, progress).await
        }).await
    };
    finish(info, result, report);
}

async fn upload<S>(
    stream: &mut S,
    path: RelPath,
    size: u64,
    exists: IfExists,
    served: &Served,
    mut info: TransferInfo,
    report: impl Fn(TransferInfo),
) where
    S: AsyncRead + AsyncWrite + Unpin + Send,
{
    let access = served.access.clone();
    let stop = served.stop.clone();
    let allowed = move || if !stop.is_cancelled() && *access.borrow() == Access::Full { Ok(()) } else { Err(FileError::NotAllowed) };
    let (root, target, check) = (served.root.clone(), path.clone(), allowed.clone());
    let (folder, part, file) = match blocking(move || {
        check()?;
        prepare(&root, &target, size, exists)
    }).await {
        Ok(ready) => ready,
        Err(error) => return refuse(stream, served, error).await,
    };
    info.total = size;
    report(info.clone());

    let received = {
        let mut meter = Meter::new(0);
        let progress = |done| {
            info.done = done;
            if let Some(speed) = meter.due(done) {
                info.speed = speed;
                report(info.clone());
            }
        };
        served.unless_stopped(async {
            write_message(stream, &Ready::Go { stamp: Stamp { size, modified: 0 } }).await?;
            receive(stream, Partial::new(file), size, &allowed, progress).await
        }).await
    };
    let stored = match received {
        Ok(()) => {
            let root = served.root.clone();
            blocking(move || {
                allowed()?;
                store(&root, &path, &folder, part, exists)
            }).await.map_err(Broken::from)
        }
        Err(broken) => {
            // Gone before the guest hears of it.
            drop(part);
            Err(broken)
        }
    };
    let answer = match &stored {
        Ok(name) => Some(Stored::Done { name: name.clone() }),
        Err(Broken::File(error)) => Some(Stored::Failed { error: *error }),
        Err(_) => None,
    };
    let failed = stored.is_err();
    finish(info, stored.map(|_| ()), report);
    if let Some(answer) = answer {
        let _ = served.unless_stopped(async {
            write_message(stream, &answer).await?;
            if failed {
                drain(stream).await;
            }
            Ok(())
        }).await;
    }
}

fn prepare(root: &ShareRoot, path: &RelPath, size: u64, exists: IfExists) -> Result<(Held, PartFile, fs::File), FileError> {
    let (parent, name) = path.parent_and_name()?;
    let folder = root.hold(&parent)?;
    if !folder.file.metadata()?.is_dir() {
        return Err(FileError::NotFound);
    }
    match (exists, fs::symlink_metadata(folder.path.join(name))) {
        (IfExists::Refuse, Ok(_)) => return Err(FileError::Exists),
        (IfExists::Replace, Ok(old)) if old.is_dir() => return Err(FileError::Exists),
        _ => (),
    }
    if free_space(&folder.path)? < size {
        return Err(FileError::DiskFull);
    }
    let (part, file) = PartFile::create(&folder.path, name)?;
    Ok((folder, part, file))
}

fn store(root: &ShareRoot, path: &RelPath, folder: &Held, part: PartFile, exists: IfExists) -> Result<String, FileError> {
    let (_, name) = path.parent_and_name()?;
    reveal(&part.path);
    if exists == IfExists::KeepBoth {
        return move_free(&part.path, &folder.path, name);
    }
    if exists == IfExists::Replace {
        recycle_old(root, path)?;
    }
    move_new(&part.path, &folder.path.join(name))?;
    Ok(name.to_owned())
}

fn recycle_old(root: &ShareRoot, path: &RelPath) -> Result<(), FileError> {
    let old = match root.hold(path) {
        Err(FileError::NotFound) => return Ok(()),
        old => old?,
    };
    if old.file.metadata()?.is_dir() {
        return Err(FileError::Exists);
    }
    drop(old.file);
    recycle(Path::new(&old.path))
}

async fn refuse<S: AsyncRead + AsyncWrite + Unpin>(stream: &mut S, served: &Served, error: FileError) {
    let _ = served.unless_stopped(async {
        write_message(stream, &Ready::Failed { error }).await?;
        drain(stream).await;
        Ok(())
    }).await;
}

/// Closing with unread data resets the connection, and the guest would miss the answer.
async fn drain(stream: &mut (impl AsyncRead + Unpin)) {
    let mut buffer = vec![0; 64 * 1024];
    let _ = timeout(DRAIN, async { while matches!(stream.read(&mut buffer).await, Ok(1..)) {} }).await;
}

fn finish(mut info: TransferInfo, result: Result<(), Broken>, report: impl Fn(TransferInfo)) {
    info.speed = 0;
    info.state = match result {
        Ok(()) => TransferState::Done,
        // The host cannot tell a cancel from a lost connection.
        Err(Broken::Cancelled | Broken::Link) => TransferState::Cancelled,
        Err(Broken::File(error)) => TransferState::Failed { error },
    };
    report(info);
}
