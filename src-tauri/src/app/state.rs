use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};

use tokio::{sync::Notify, task::{spawn_blocking, JoinHandle}, time::{sleep, timeout}};
use tokio_util::sync::CancellationToken;

use super::{
    files::Plan,
    hosting::Hosting,
    joining::{Joined, Looking},
    snapshot::{SessionView, TransferView},
};
use crate::{
    guest::client::GuestSession,
    link::{identity::Identity, message::Ending},
    storage::settings::Store,
    transfer::{info::{TransferInfo, TransferState}, queue::Queue},
};

/// The page draws no faster than this.
const PAUSE: Duration = Duration::from_millis(80);
const GOODBYE: Duration = Duration::from_secs(3);

pub enum Event {
    Session(SessionView),
    Transfers(Vec<TransferView>),
    /// A download that the user wanted to open is complete.
    Open(PathBuf),
}

pub struct App {
    pub store: Arc<Store>,
    pub(super) identity: Arc<Identity>,
    tell: Box<dyn Fn(Event) + Send + Sync>,
    /// Off in tests: listening for hosts makes Windows Firewall ask.
    pub(super) discover: bool,
    /// One change of mode at a time.
    pub(super) turn: tokio::sync::Mutex<()>,
    state: Mutex<State>,
    session_changed: Notify,
    transfers_changed: Notify,
}

pub(super) struct State {
    pub mode: Mode,
    /// Belongs to `mode`. Tasks of an older mode see it cancelled and change nothing.
    pub alive: CancellationToken,
    /// Also there without a session, for the interrupted downloads.
    pub queue: Option<Queue>,
    /// Transfers of guests, kept after hosting ends.
    pub served: Vec<TransferInfo>,
    pub open: HashSet<u32>,
    pub picked: Option<PathBuf>,
    pub plan: Option<Plan>,
    pub next_plan: u32,
}

pub(super) enum Mode {
    Idle { reason: Option<String> },
    Hosting(Hosting),
    Looking(Looking),
    Joined(Joined),
}

impl App {
    pub async fn start(store: Arc<Store>, identity: Identity, discover: bool, tell: impl Fn(Event) + Send + Sync + 'static) -> Arc<Self> {
        let app = Arc::new(Self {
            store,
            identity: Arc::new(identity),
            tell: Box::new(tell),
            discover,
            turn: tokio::sync::Mutex::new(()),
            state: Mutex::new(State {
                mode: Mode::Idle { reason: None },
                alive: CancellationToken::new(),
                queue: None,
                served: Vec::new(),
                open: HashSet::new(),
                picked: None,
                plan: None,
                next_plan: 1,
            }),
            session_changed: Notify::new(),
            transfers_changed: Notify::new(),
        });
        app.new_queue(None).await;
        let sessions = app.clone();
        tokio::spawn(async move {
            loop {
                sessions.session_changed.notified().await;
                (sessions.tell)(Event::Session(sessions.session()));
                sleep(PAUSE).await;
            }
        });
        let transfers = app.clone();
        tokio::spawn(async move {
            loop {
                transfers.transfers_changed.notified().await;
                (transfers.tell)(Event::Transfers(transfers.transfers()));
                sleep(PAUSE).await;
            }
        });
        app
    }

    pub fn session(&self) -> SessionView {
        match &self.state().mode {
            Mode::Idle { reason } => SessionView::Idle { reason: reason.clone() },
            Mode::Hosting(hosting) => hosting.view(),
            Mode::Looking(looking) => looking.view(),
            Mode::Joined(joined) => joined.view(),
        }
    }

    pub fn transfers(&self) -> Vec<TransferView> {
        let (queue, served) = {
            let state = self.state();
            (state.queue.clone(), state.served.clone())
        };
        let own = queue.map(|queue| queue.list()).unwrap_or_default();
        served.into_iter().chain(own).map(TransferView::from).collect()
    }

    /// Whether closing the window would break something off.
    pub fn busy(&self) -> bool {
        let state = self.state();
        match &state.mode {
            Mode::Hosting(hosting) => !hosting.guests.is_empty(),
            Mode::Joined(_) => true,
            _ => false,
        }
    }

    /// Says goodbye to the other laptops and lets a download save how far it is.
    pub async fn quit(&self) {
        let _ = timeout(GOODBYE, async {
            let _turn = self.turn.lock().await;
            self.replace(Mode::Idle { reason: None }).await;
            while self.queue().is_some_and(|queue| queue.active()) {
                sleep(Duration::from_millis(50)).await;
            }
        }).await;
    }

    pub fn pick(&self, folder: PathBuf) {
        self.state().picked = Some(folder);
    }

    pub(super) fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(super) fn queue(&self) -> Option<Queue> {
        self.state().queue.clone()
    }

    pub(super) fn show_session(&self) {
        self.session_changed.notify_one();
    }

    pub(super) fn show_transfers(&self) {
        self.transfers_changed.notify_one();
    }

    /// Changes the mode and ends the old one completely.
    pub(super) async fn replace(&self, next: Mode) -> CancellationToken {
        let (old, alive) = self.state().set(next);
        self.show_session();
        match old {
            Mode::Hosting(Hosting { session, events, .. }) => {
                session.stop(Ending::Stopped).await;
                let _ = events.await;
            }
            Mode::Joined(joined) => joined.session.leave().await,
            Mode::Idle { .. } | Mode::Looking(_) => (),
        }
        alive
    }

    /// Changes the mode when the one that `alive` belongs to ended by itself.
    pub(super) fn follow(&self, alive: &CancellationToken, next: Mode) -> Option<CancellationToken> {
        let mut state = self.state();
        if alive.is_cancelled() {
            return None;
        }
        let (old, alive) = state.set(next);
        drop(state);
        drop(old);
        self.show_session();
        Some(alive)
    }

    /// Changes something in the mode that `alive` belongs to.
    pub(super) fn change(&self, alive: &CancellationToken, change: impl FnOnce(&mut Mode)) {
        {
            let mut state = self.state();
            if alive.is_cancelled() {
                return;
            }
            change(&mut state.mode);
        }
        self.show_session();
    }

    pub(super) async fn new_queue(self: &Arc<Self>, session: Option<GuestSession>) {
        let app = Arc::downgrade(self);
        let queue = Queue::start(session, self.store.clone(), move |list| {
            if let Some(app) = app.upgrade() {
                app.queue_changed(&list);
            }
        });
        {
            let mut state = self.state();
            state.queue = Some(queue.clone());
            state.open.clear();
            state.plan = None;
        }
        let _ = spawn_blocking(move || queue.restore()).await;
    }

    pub(super) fn queue_changed(&self, list: &[TransferInfo]) {
        self.show_transfers();
        let (queue, ended) = {
            let mut state = self.state();
            if state.open.is_empty() {
                return;
            }
            let ended: Vec<u32> = list.iter()
                .filter(|info| state.open.contains(&info.id) && !matches!(info.state, TransferState::Waiting | TransferState::Running))
                .map(|info| info.id)
                .collect();
            state.open.retain(|id| !ended.contains(id));
            (state.queue.clone(), ended)
        };
        for file in ended.into_iter().filter_map(|id| queue.as_ref()?.finished_file(id)) {
            (self.tell)(Event::Open(file));
        }
    }
}

impl State {
    fn set(&mut self, next: Mode) -> (Mode, CancellationToken) {
        self.alive.cancel();
        self.alive = CancellationToken::new();
        (std::mem::replace(&mut self.mode, next), self.alive.clone())
    }
}

pub(super) type Task = JoinHandle<()>;
