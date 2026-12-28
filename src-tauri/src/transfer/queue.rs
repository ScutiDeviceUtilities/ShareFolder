use std::{
    fs,
    future::pending,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
};

use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

use super::{
    info::{Direction, TransferInfo, TransferState},
    place::part_name,
    task::{self, Task},
};
use crate::{
    files::{error::FileError, list::Kind, names::{RelPath, PART}},
    guest::client::GuestSession,
    link::message::{IfExists, Stamp},
    storage::settings::{Interrupted, Store},
};

const MOST_FINISHED: usize = 200;

#[derive(Clone, Debug)]
pub struct UploadItem {
    pub source: PathBuf,
    pub name: String,
    pub exists: IfExists,
}

/// The transfers of one guest, one at a time. Without a session it only keeps the interrupted ones. Dropping the last clone stops them.
#[derive(Clone)]
pub struct Queue(Arc<Handle>);

struct Handle(Arc<Inner>);

impl Drop for Handle {
    fn drop(&mut self) {
        self.0.stop.cancel();
    }
}

pub(super) struct Inner {
    session: Option<GuestSession>,
    pub store: Arc<Store>,
    pub stop: CancellationToken,
    changed: Box<dyn Fn(Vec<TransferInfo>) + Send + Sync>,
    telling: Mutex<()>,
    state: Mutex<State>,
    wake: Notify,
}

struct State {
    rows: Vec<Row>,
    next: u32,
}

struct Row {
    info: TransferInfo,
    job: Job,
    cancel: CancellationToken,
    file: Option<PathBuf>,
}

#[derive(Clone)]
pub(super) enum Job {
    /// `saved` is what an earlier try left on the disk.
    File { path: RelPath, saved: Option<Interrupted> },
    Folder { path: RelPath },
    Upload { item: UploadItem, into: RelPath },
}

impl Queue {
    pub fn start(session: Option<GuestSession>, store: Arc<Store>, changed: impl Fn(Vec<TransferInfo>) + Send + Sync + 'static) -> Self {
        let inner = Arc::new(Inner {
            session,
            store,
            stop: CancellationToken::new(),
            changed: Box::new(changed),
            telling: Mutex::new(()),
            state: Mutex::new(State { rows: Vec::new(), next: 1 }),
            wake: Notify::new(),
        });
        tokio::spawn(work(inner.clone()));
        Self(Arc::new(Handle(inner)))
    }

    pub fn download(&self, items: Vec<(RelPath, Kind)>) -> Vec<u32> {
        self.add(items.into_iter().filter_map(|(path, kind)| {
            let name = path.parts().last()?.clone();
            let job = match kind {
                Kind::File => Job::File { path, saved: None },
                Kind::Folder => Job::Folder { path },
                Kind::Link | Kind::Unavailable => return None,
            };
            Some((name, job))
        }).collect())
    }

    pub fn upload(&self, items: Vec<UploadItem>, into: RelPath) -> Vec<u32> {
        self.add(items.into_iter().map(|item| (item.name.clone(), Job::Upload { item, into: into.clone() })).collect())
    }

    pub fn cancel(&self, id: u32) {
        let left = {
            let mut state = self.0.0.state();
            let Some(row) = state.row(id) else { return };
            match row.info.state {
                TransferState::Running => {
                    row.cancel.cancel();
                    return;
                }
                TransferState::Waiting | TransferState::Interrupted => row.info.state = TransferState::Cancelled,
                _ => return,
            }
            row.take_saved()
        };
        self.discard(left);
        self.0.0.tell();
    }

    /// Goes on with an interrupted download.
    pub fn resume(&self, id: u32) {
        self.again(id, |state| matches!(state, TransferState::Interrupted));
    }

    /// Starts from zero, unless a part file is still there.
    pub fn retry(&self, id: u32) {
        self.again(id, |state| !matches!(state, TransferState::Waiting | TransferState::Running | TransferState::Done));
    }

    pub fn list(&self) -> Vec<TransferInfo> {
        self.0.0.list()
    }

    /// Only a file that this queue wrote completely.
    pub fn finished_file(&self, id: u32) -> Option<PathBuf> {
        self.0.0.state().row(id)?.file.clone()
    }

    pub fn active(&self) -> bool {
        self.0.0.state().rows.iter().any(|row| matches!(row.info.state, TransferState::Waiting | TransferState::Running))
    }

    /// Shows the downloads that an earlier session left unfinished.
    pub fn restore(&self) {
        for saved in self.0.0.store.interrupted() {
            let mut state = self.0.0.state();
            if state.rows.iter().any(|row| row.saved().is_some_and(|own| own.part == saved.part)) {
                continue;
            }
            let Some(name) = saved.path.parts().last().cloned() else { continue };
            let done = fs::metadata(&saved.part).map_or(0, |part| part.len()).min(saved.stamp.size);
            let id = state.add(name, Job::File { path: saved.path.clone(), saved: Some(saved.clone()) });
            if let Some(row) = state.row(id) {
                row.info.state = TransferState::Interrupted;
                row.info.done = done;
                row.info.total = saved.stamp.size;
            }
        }
        self.0.0.tell();
    }

    pub fn clear_interrupted(&self) {
        let used: Vec<PathBuf> = {
            let mut state = self.0.0.state();
            state.rows.retain(|row| row.info.state != TransferState::Interrupted);
            let open = state.rows.iter().filter(|row| matches!(row.info.state, TransferState::Waiting | TransferState::Running));
            open.filter_map(|row| row.saved().map(|saved| saved.part.clone())).collect()
        };
        for saved in self.0.0.store.interrupted() {
            if !used.contains(&saved.part) {
                self.discard(Some(saved));
            }
        }
        self.0.0.tell();
    }

    fn add(&self, jobs: Vec<(String, Job)>) -> Vec<u32> {
        let ids = {
            let mut state = self.0.0.state();
            jobs.into_iter().map(|(name, job)| state.add(name, job)).collect()
        };
        self.0.0.tell();
        self.0.0.wake.notify_one();
        ids
    }

    fn again(&self, id: u32, from: impl Fn(TransferState) -> bool) {
        {
            let mut state = self.0.0.state();
            let Some(row) = state.row(id).filter(|row| from(row.info.state)) else { return };
            row.info.state = TransferState::Waiting;
            row.info.failures.clear();
            row.cancel = CancellationToken::new();
        }
        self.0.0.tell();
        self.0.0.wake.notify_one();
    }

    fn discard(&self, saved: Option<Interrupted>) {
        if let Some(saved) = saved {
            discard(&self.0.0.store, &saved.part);
        }
    }
}

pub(super) fn discard(store: &Store, part: &Path) {
    let ours = part.file_name().is_some_and(|name| name.to_string_lossy().ends_with(PART));
    if ours {
        let _ = fs::remove_file(part);
    }
    let _ = store.forget_interrupted(part);
}

impl Row {
    fn saved(&self) -> Option<&Interrupted> {
        match &self.job {
            Job::File { saved, .. } => saved.as_ref(),
            _ => None,
        }
    }

    fn take_saved(&mut self) -> Option<Interrupted> {
        match &mut self.job {
            Job::File { saved, .. } => saved.take(),
            _ => None,
        }
    }
}

impl State {
    fn row(&mut self, id: u32) -> Option<&mut Row> {
        self.rows.iter_mut().find(|row| row.info.id == id)
    }

    fn add(&mut self, name: String, job: Job) -> u32 {
        let id = self.next;
        self.next += 1;
        let direction = if matches!(job, Job::Upload { .. }) { Direction::Upload } else { Direction::Download };
        let info = TransferInfo {
            id,
            direction,
            name,
            guest: None,
            state: TransferState::Waiting,
            done: 0,
            total: 0,
            speed: 0,
            failures: Vec::new(),
        };
        self.rows.push(Row { info, job, cancel: CancellationToken::new(), file: None });
        id
    }

    fn trim(&mut self) {
        let finished = |row: &Row| matches!(row.info.state, TransferState::Done | TransferState::Cancelled | TransferState::Failed { .. });
        let mut extra = self.rows.iter().filter(|row| finished(row)).count().saturating_sub(MOST_FINISHED);
        self.rows.retain(|row| {
            let drop = extra > 0 && finished(row);
            extra -= usize::from(drop);
            !drop
        });
    }
}

impl Inner {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn list(&self) -> Vec<TransferInfo> {
        self.state().rows.iter().map(|row| row.info.clone()).collect()
    }

    fn tell(&self) {
        // Keeps the lists in order when two threads report.
        let _telling = self.telling.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if !self.stop.is_cancelled() {
            (self.changed)(self.list());
        }
    }

    pub fn update(&self, id: u32, change: impl FnOnce(&mut TransferInfo)) {
        if let Some(row) = self.state().row(id) {
            change(&mut row.info);
        }
        self.tell();
    }

    pub fn set_job(&self, id: u32, job: Job) {
        if let Some(row) = self.state().row(id) {
            row.job = job;
        }
    }

    pub fn finish(&self, id: u32, state: TransferState, file: Option<PathBuf>) {
        {
            let mut all = self.state();
            if let Some(row) = all.row(id) {
                row.info.state = state;
                row.info.speed = 0;
                row.file = file;
                if state == TransferState::Done {
                    row.info.done = row.info.total;
                }
            }
            all.trim();
        }
        self.tell();
    }

    fn next(&self) -> Option<(u32, Job, CancellationToken)> {
        let mut state = self.state();
        let row = state.rows.iter_mut().find(|row| row.info.state == TransferState::Waiting)?;
        row.info.state = TransferState::Running;
        Some((row.info.id, row.job.clone(), row.cancel.clone()))
    }

    /// The session is over, so nothing that waits can start any more.
    fn lost(&self) {
        let downloads = self.store.settings().downloads;
        let mut any = false;
        for row in self.state().rows.iter_mut().filter(|row| row.info.state == TransferState::Waiting) {
            any = true;
            if row.info.direction == Direction::Upload {
                row.info.state = TransferState::Failed { error: FileError::Lost };
                continue;
            }
            row.info.state = TransferState::Interrupted;
            if let Job::File { path, saved: saved @ None } = &mut row.job {
                *saved = placeholder(path, &row.info.name, &downloads);
                if let Some(saved) = saved {
                    let _ = self.store.keep_interrupted(saved);
                }
            }
        }
        if any {
            self.tell();
        }
    }
}

/// Lets a download that never started be continued in the next session.
fn placeholder(path: &RelPath, name: &str, downloads: &Path) -> Option<Interrupted> {
    Some(Interrupted {
        path: path.clone(),
        part: downloads.join(part_name(name).ok()?),
        target: downloads.join(name),
        stamp: Stamp { size: 0, modified: 0 },
    })
}

async fn work(inner: Arc<Inner>) {
    loop {
        let session = inner.session.clone().filter(|session| session.ended().is_none());
        if let Some(session) = &session {
            if let Some((id, job, cancel)) = inner.next() {
                task::run(Task { inner: inner.clone(), session: session.clone(), id, cancel }, job).await;
                if inner.stop.is_cancelled() {
                    return;
                }
                continue;
            }
        } else {
            inner.lost();
        }
        let closed = async {
            match &session {
                Some(session) => session.closed().await,
                None => pending().await,
            }
        };
        tokio::select! {
            _ = inner.stop.cancelled() => return,
            _ = closed => (),
            _ = inner.wake.notified() => (),
        }
    }
}
