use std::{
    collections::HashMap,
    future::Future,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};

use tokio::{
    io::{split, ReadHalf, WriteHalf},
    sync::{broadcast, mpsc, oneshot},
    time::{interval_at, timeout, Instant, MissedTickBehavior},
};
use tokio_util::sync::CancellationToken;

use super::join::JoinedHost;
use crate::{
    files::{list::{Kind, Page}, names::RelPath},
    link::{
        frame::{read_message, write_message},
        limits::Limits,
        message::{Access, Answer, Ask, Ending, Hello, ToGuest, ToHost, TransferStart, VERSION},
        person::Person,
    },
};

const MAX_QUESTIONS: usize = 64;
const PAGE_SIZE: usize = 500;

pub type TransferStream = tokio_rustls::client::TlsStream<tokio::net::TcpStream>;

#[derive(Debug, thiserror::Error)]
#[error("The connection to the host was lost.")]
pub struct SessionLost;

#[derive(Clone, Debug)]
pub enum GuestEvent {
    Access(Access),
    Ended(Option<Ending>),
}

#[derive(Clone)]
pub struct GuestSession(Arc<Connection>);

struct Connection {
    host: JoinedHost,
    outgoing: mpsc::Sender<ToHost>,
    shared: Arc<Shared>,
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.shared.finish(Some(Ending::Disconnected));
    }
}

// Only this part is held by the two tasks.
struct Shared {
    state: Mutex<State>,
    events: broadcast::Sender<GuestEvent>,
    leaving: CancellationToken,
    closed: CancellationToken,
}

struct State {
    access: Access,
    ended: Option<Option<Ending>>,
    next_id: u32,
    pending: HashMap<u32, oneshot::Sender<Answer>>,
}

impl GuestSession {
    pub(super) fn start(host: JoinedHost, stream: TransferStream, access: Access) -> Self {
        let limits = host.limits;
        let (outgoing, messages) = mpsc::channel(MAX_QUESTIONS);
        let shared = Arc::new(Shared {
            state: Mutex::new(State { access, ended: None, next_id: 1, pending: HashMap::new() }),
            events: broadcast::channel(16).0,
            leaving: CancellationToken::new(),
            closed: CancellationToken::new(),
        });
        let (read, write) = split(stream);
        let reader = shared.clone();
        tokio::spawn(async move { reader.run(reader.read_loop(read, limits.lost)).await });
        let writer = shared.clone();
        tokio::spawn(async move { writer.run(writer.write_loop(write, messages, limits)).await });
        Self(Arc::new(Connection { host, outgoing, shared }))
    }

    pub fn folder(&self) -> &str {
        &self.0.host.folder
    }

    pub fn host(&self) -> &Person {
        &self.0.host.person
    }

    pub fn access(&self) -> Access {
        self.0.shared.state().access
    }

    pub fn events(&self) -> broadcast::Receiver<GuestEvent> {
        self.0.shared.events.subscribe()
    }

    pub fn ended(&self) -> Option<Option<Ending>> {
        self.0.shared.state().ended
    }

    pub async fn ask(&self, what: Ask) -> Result<Answer, SessionLost> {
        let parent = match &what {
            Ask::List { path, .. } => path.clone(),
            _ => RelPath::root(),
        };
        let reply = {
            let mut state = self.0.shared.state();
            if state.ended.is_some()
                || self.0.shared.leaving.is_cancelled()
                || state.pending.len() >= MAX_QUESTIONS
            {
                return Err(SessionLost);
            }
            let id = state.next_id;
            state.next_id = id.checked_add(1).ok_or(SessionLost)?;
            let (send, receive) = oneshot::channel();
            self.0.outgoing.try_send(ToHost::Ask { id, what }).map_err(|_| SessionLost)?;
            state.pending.insert(id, send);
            receive
        };
        let mut answer = reply.await.map_err(|_| SessionLost)?;
        if let Answer::Page(page) = &mut answer {
            check_page(page, &parent);
        }
        Ok(answer)
    }

    pub async fn open_transfer(&self, start: TransferStart) -> Result<TransferStream, SessionLost> {
        let host = &self.0.host;
        let open = async {
            let mut stream = host.reconnect().await.map_err(|_| SessionLost)?;
            let hello = Hello::Transfer { version: VERSION, start };
            write_message(&mut stream, &hello).await.map_err(|_| SessionLost)?;
            Ok(stream)
        };
        tokio::select! {
            biased;
            _ = self.0.shared.closed.cancelled() => Err(SessionLost),
            _ = self.0.shared.leaving.cancelled() => Err(SessionLost),
            result = timeout(host.limits.handshake, open) => result.map_err(|_| SessionLost)?,
        }
    }

    pub async fn closed(&self) {
        self.0.shared.closed.cancelled().await;
    }

    pub async fn leave(&self) {
        self.0.shared.leaving.cancel();
        self.0.shared.closed.cancelled().await;
    }
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn finish(&self, why: Option<Ending>) {
        let mut state = self.state();
        if state.ended.is_some() {
            return;
        }
        state.ended = Some(why);
        state.pending.clear();
        let _ = self.events.send(GuestEvent::Ended(why));
        self.closed.cancel();
    }

    async fn run(&self, task: impl Future<Output = Option<Ending>>) {
        tokio::select! {
            biased;
            _ = self.closed.cancelled() => (),
            why = task => self.finish(why),
        }
    }

    async fn read_loop(&self, mut stream: ReadHalf<TransferStream>, lost: Duration) -> Option<Ending> {
        loop {
            let message = timeout(lost, read_message::<ToGuest>(&mut stream)).await.ok()?.ok()?;
            let mut state = self.state();
            if state.ended.is_some() {
                return None;
            }
            match message {
                ToGuest::Answer { id, result } => {
                    if let Some(reply) = state.pending.remove(&id) {
                        let _ = reply.send(result);
                    }
                }
                ToGuest::Access { access } => {
                    state.access = access;
                    let _ = self.events.send(GuestEvent::Access(access));
                }
                ToGuest::Ended { why } => return Some(why),
                ToGuest::Ping => {}
            }
        }
    }

    async fn write_loop(
        &self,
        mut stream: WriteHalf<TransferStream>,
        mut messages: mpsc::Receiver<ToHost>,
        limits: Limits,
    ) -> Option<Ending> {
        if limits.ping.is_zero() {
            return None;
        }
        let mut ping = interval_at(Instant::now() + limits.ping, limits.ping);
        ping.set_missed_tick_behavior(MissedTickBehavior::Skip);
        loop {
            let message = tokio::select! {
                biased;
                _ = self.leaving.cancelled() => ToHost::Leave,
                _ = ping.tick() => ToHost::Ping,
                message = messages.recv() => message?,
            };
            if self.closed.is_cancelled() {
                return None;
            }
            timeout(limits.lost, write_message(&mut stream, &message)).await.ok()?.ok()?;
            if matches!(message, ToHost::Leave) {
                return Some(Ending::Disconnected);
            }
        }
    }
}

fn check_page(page: &mut Page, parent: &RelPath) {
    page.entries.truncate(PAGE_SIZE);
    page.entries.retain_mut(|entry| {
        if entry.kind == Kind::Unavailable {
            entry.name = display_name(&entry.name);
            return true;
        }
        parent.child(&entry.name).is_ok()
    });
    page.next = page.next.take().filter(|next| page.entries.iter().any(|entry| &entry.name == next));
}

fn display_name(name: &str) -> String {
    name.chars()
        .take(255)
        .map(|c| {
            let direction = matches!(c,
                '\u{61c}' | '\u{200e}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{206f}'
            );
            if c.is_control() || direction { '\u{fffd}' } else { c }
        })
        .collect()
}
