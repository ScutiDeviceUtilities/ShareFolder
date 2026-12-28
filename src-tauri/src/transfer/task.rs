use std::{future::Future, path::PathBuf, sync::Arc, time::Duration};

use tokio::time::sleep;
use tokio_util::sync::CancellationToken;

use super::{
    broken::Broken,
    download, upload,
    info::{Failure, TransferState},
    meter::Meter,
    queue::{Inner, Job},
};
use crate::{
    files::error::FileError,
    guest::client::{GuestSession, TransferStream},
    link::{
        frame::read_message,
        message::{Ready, Refusal, Stamp, TransferStart},
    },
};

const BUSY_TRIES: u32 = 50;
const BUSY_PAUSE: Duration = Duration::from_millis(100);

/// The transfer that runs now.
pub(super) struct Task {
    pub inner: Arc<Inner>,
    pub session: GuestSession,
    pub id: u32,
    pub cancel: CancellationToken,
}

pub(super) async fn run(task: Task, job: Job) {
    task.update(|_| ());
    let is_upload = matches!(job, Job::Upload { .. });
    let result = match job {
        Job::File { path, saved } => download::file(&task, path, saved).await.map(Some),
        Job::Folder { path } => download::folder(&task, path).await.map(|()| None),
        Job::Upload { item, into } => upload::upload(&task, item, into).await.map(|()| None),
    };
    let (state, file) = match result {
        Ok(file) => (TransferState::Done, file),
        Err(Broken::Cancelled) => (TransferState::Cancelled, None),
        Err(Broken::File(error)) => (TransferState::Failed { error }, None),
        Err(Broken::Link) if is_upload => (TransferState::Failed { error: FileError::Lost }, None),
        Err(Broken::Link) => (TransferState::Interrupted, None),
    };
    task.inner.finish(task.id, state, file);
}

impl Task {
    pub fn update(&self, change: impl FnOnce(&mut super::info::TransferInfo)) {
        self.inner.update(self.id, change);
    }

    pub fn show_failures(&self, failures: Vec<Failure>) {
        self.update(|info| info.failures = failures);
    }

    pub async fn guard<T>(&self, work: impl Future<Output = Result<T, Broken>>) -> Result<T, Broken> {
        tokio::select! {
            biased;
            // Closing the app keeps what is there, like a lost connection.
            _ = self.inner.stop.cancelled() => Err(Broken::Link),
            _ = self.cancel.cancelled() => Err(Broken::Cancelled),
            _ = self.session.closed() => Err(Broken::Link),
            result = work => result,
        }
    }

    pub async fn open(&self, start: TransferStart) -> Result<(TransferStream, Stamp), Broken> {
        for _ in 0..BUSY_TRIES {
            let mut stream = self.session.open_transfer(start.clone()).await?;
            match read_message(&mut stream).await? {
                Ready::Go { stamp } => return Ok((stream, stamp)),
                Ready::Failed { error } => return Err(error.into()),
                // The host is still closing the transfer before this one.
                Ready::Refused { why: Refusal::Busy } => sleep(BUSY_PAUSE).await,
                Ready::Refused { .. } => return Err(Broken::Link),
            }
        }
        Err(Broken::Link)
    }

    pub fn downloads(&self) -> PathBuf {
        self.inner.store.settings().downloads
    }
}

/// Progress of the whole transfer, over all its files.
pub(super) struct Progress<'a> {
    task: &'a Task,
    meter: Meter,
    before: u64,
}

impl<'a> Progress<'a> {
    pub fn new(task: &'a Task, done: u64) -> Self {
        Self { task, meter: Meter::new(done), before: 0 }
    }

    pub fn at(&mut self, done: u64) {
        let done = self.before + done;
        if let Some(speed) = self.meter.due(done) {
            self.task.update(|info| (info.done, info.speed) = (done, speed));
        }
    }

    pub fn next_file(&mut self, size: u64) {
        self.before += size;
        self.at(0);
    }
}

/// Errors that every further file would meet too.
pub(super) fn ends_all(broken: Broken) -> bool {
    matches!(broken, Broken::Link | Broken::Cancelled | Broken::File(FileError::NotAllowed | FileError::DiskFull))
}
