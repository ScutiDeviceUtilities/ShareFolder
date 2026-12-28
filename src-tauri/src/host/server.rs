use std::{
    collections::HashMap,
    io::ErrorKind,
    net::{Ipv4Addr, SocketAddr, SocketAddrV4},
    path::PathBuf,
    sync::{atomic::AtomicU32, Arc, Mutex, MutexGuard, OnceLock, Weak},
    time::{Duration, Instant},
};

use tokio::{
    net::TcpListener,
    sync::{mpsc, oneshot},
    task::{spawn_blocking, JoinHandle, JoinSet},
    time::{self, timeout},
};
use tokio_util::sync::CancellationToken;

pub use super::guests::GuestInfo;
use super::{control, guests::GuestBook, requests::RequestBook, watch};
use crate::{
    files::guard::ShareRoot,
    link::{
        identity::Identity,
        limits::Limits,
        message::{Access, Ending, Refusal},
        person::{clean_avatar, clean_name, Person},
    },
    transfer::info::TransferInfo,
};

pub struct HostOptions {
    pub folder: PathBuf,
    pub name: String,
    pub avatar: u8,
    pub addresses: Vec<SocketAddrV4>,
    pub limits: Limits,
    pub watch_network: bool,
}

#[derive(Clone, Debug)]
pub enum HostEvent {
    Asked(RequestInfo),
    Gone(u32),
    Joined(GuestInfo),
    Left(u32),
    Transfer(TransferInfo),
    Ended(Ending),
}

#[derive(Clone, Debug)]
pub struct RequestInfo {
    pub id: u32,
    pub name: String,
    pub avatar: u8,
    pub address: Ipv4Addr,
    pub code: String,
}

#[derive(Debug, thiserror::Error)]
pub enum HostError {
    #[error("TCP port 26517 is already in use.")]
    PortInUse,
    #[error("The folder could not be opened.")]
    Folder,
    #[error("No suitable network connection is available.")]
    Network,
    #[error("The certificate could not be made.")]
    Identity,
}

pub struct HostSession {
    host: Weak<Host>,
    task: JoinHandle<()>,
    port: u16,
}

pub(super) struct Host {
    pub identity: Arc<Identity>,
    pub me: Person,
    pub root: Arc<ShareRoot>,
    pub limits: Limits,
    pub guests: GuestBook,
    pub next_transfer: AtomicU32,
    pub stop: CancellationToken,
    ending: OnceLock<Ending>,
    events: mpsc::UnboundedSender<HostEvent>,
    pub starting: Mutex<Vec<Ipv4Addr>>,
    requests: Mutex<Requests>,
}

#[derive(Default)]
struct Requests {
    book: RequestBook,
    answers: HashMap<u32, oneshot::Sender<Option<Access>>>,
}

impl HostSession {
    pub async fn start(
        options: HostOptions,
        identity: Arc<Identity>,
        events: mpsc::Sender<HostEvent>,
    ) -> Result<Self, HostError> {
        let HostOptions { folder, name, avatar, addresses, limits, watch_network } = options;
        if addresses.is_empty() || addresses.iter().any(|a| a.ip().is_unspecified()) {
            return Err(HostError::Network);
        }
        let Ok(Ok(root)) = spawn_blocking(move || ShareRoot::open(&folder)).await else {
            return Err(HostError::Folder);
        };
        if watch_network && !watch::network_ok(&addresses).await {
            return Err(HostError::Network);
        }
        let (listeners, port) = bind(&addresses).await?;
        let (out, queue) = mpsc::unbounded_channel();
        let host = Arc::new(Host {
            identity,
            limits,
            root: Arc::new(root),
            me: Person { name: clean_name(&name), avatar: clean_avatar(avatar) },
            guests: GuestBook::new(),
            next_transfer: AtomicU32::new(1),
            stop: CancellationToken::new(),
            ending: OnceLock::new(),
            events: out,
            starting: Mutex::default(),
            requests: Mutex::default(),
        });
        let handle = Arc::downgrade(&host);
        let task = tokio::spawn(supervise(host, listeners, addresses, watch_network, queue, events));
        Ok(Self { host: handle, port, task })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn answer(&self, request: u32, accept: Option<Access>) {
        if let Some(host) = self.host.upgrade() {
            let reply = lock(&host.requests).answers.remove(&request);
            if let Some(reply) = reply {
                let _ = reply.send(accept);
            }
        }
    }

    pub fn set_access(&self, guest: u32, access: Access) {
        if let Some(host) = self.host.upgrade() {
            host.guests.set_access(guest, access);
        }
    }

    pub fn disconnect(&self, guest: u32) {
        if let Some(host) = self.host.upgrade() {
            host.guests.disconnect(guest);
        }
    }

    pub async fn stop(mut self, why: Ending) {
        if let Some(host) = self.host.upgrade() {
            host.end(why);
        }
        let _ = (&mut self.task).await;
    }
}

impl Drop for HostSession {
    fn drop(&mut self) {
        if let Some(host) = self.host.upgrade() {
            host.end(Ending::Stopped);
        }
    }
}

async fn bind(addresses: &[SocketAddrV4]) -> Result<(Vec<TcpListener>, u16), HostError> {
    let mut port = addresses.iter().map(SocketAddrV4::port).find(|p| *p != 0).unwrap_or(0);
    let mut listeners = Vec::new();
    for address in addresses {
        if address.port() != 0 && address.port() != port {
            return Err(HostError::Network);
        }
        let listener = TcpListener::bind((*address.ip(), port)).await.map_err(|e| match e.kind() {
            ErrorKind::AddrInUse => HostError::PortInUse,
            _ => HostError::Network,
        })?;
        port = listener.local_addr().map_err(|_| HostError::Network)?.port();
        listeners.push(listener);
    }
    Ok((listeners, port))
}

async fn supervise(
    host: Arc<Host>,
    listeners: Vec<TcpListener>,
    addresses: Vec<SocketAddrV4>,
    watch_network: bool,
    mut queue: mpsc::UnboundedReceiver<HostEvent>,
    events: mpsc::Sender<HostEvent>,
) {
    let mut running = JoinSet::new();
    for listener in listeners {
        running.spawn(listen(listener, host.clone()));
    }
    let forward = async {
        while let Some(event) = queue.recv().await {
            if events.send(event).await.is_err() {
                return;
            }
        }
    };
    tokio::pin!(forward);
    let reason = tokio::select! {
        _ = host.stop.cancelled() => Some(host.reason()),
        why = watch::monitor(host.root.clone(), &addresses, watch_network) => Some(why),
        _ = &mut forward => None,
    };
    host.end(reason.unwrap_or(Ending::Stopped));
    while running.join_next().await.is_some() {}
    host.emit(HostEvent::Ended(host.reason()));
    drop(host);
    if reason.is_some() {
        let _ = timeout(Duration::from_secs(1), forward).await;
    }
}

async fn listen(listener: TcpListener, host: Arc<Host>) {
    let mut connections = JoinSet::new();
    loop {
        tokio::select! {
            biased;
            _ = host.stop.cancelled() => break,
            _ = connections.join_next(), if !connections.is_empty() => (),
            accepted = listener.accept() => match accepted {
                Ok((tcp, SocketAddr::V4(from))) => {
                    if let Some(slot) = control::Slot::take(&host, *from.ip()) {
                        connections.spawn(control::run(tcp, slot));
                    }
                }
                Ok(_) => (),
                Err(_) => time::sleep(Duration::from_millis(50)).await,
            }
        }
    }
    drop(listener);
    while connections.join_next().await.is_some() {}
}

impl Host {
    fn end(&self, why: Ending) {
        let _ = self.ending.set(why);
        self.stop.cancel();
    }

    pub fn reason(&self) -> Ending {
        self.ending.get().copied().unwrap_or(Ending::Disconnected)
    }

    pub fn emit(&self, event: HostEvent) {
        let _ = self.events.send(event);
    }

    pub fn open(&self, address: Ipv4Addr) -> Result<Request<'_>, Refusal> {
        let id = lock(&self.requests).book.open(address.into(), Instant::now())?;
        Ok(Request { host: self, id, wait: false })
    }
}

pub(super) struct Request<'a> {
    host: &'a Host,
    pub id: u32,
    pub wait: bool,
}

impl Request<'_> {
    pub fn ask(&self, info: RequestInfo) -> oneshot::Receiver<Option<Access>> {
        let (tx, rx) = oneshot::channel();
        lock(&self.host.requests).answers.insert(self.id, tx);
        self.host.emit(HostEvent::Asked(info));
        rx
    }
}

impl Drop for Request<'_> {
    fn drop(&mut self) {
        let mut requests = lock(&self.host.requests);
        requests.answers.remove(&self.id);
        requests.book.close(self.id, self.wait, Instant::now());
        self.host.emit(HostEvent::Gone(self.id));
    }
}

pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}
