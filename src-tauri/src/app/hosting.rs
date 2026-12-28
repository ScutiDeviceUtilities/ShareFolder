use std::{net::SocketAddrV4, path::{Path, PathBuf}, sync::Arc};

use tokio::{sync::{mpsc, oneshot}, task::spawn_blocking};

use super::{
    snapshot::SessionView,
    state::{App, Mode, Task},
};
use crate::{
    discovery::{beacon::{new_id, Beacon}, socket::announce},
    host::server::{GuestInfo, HostEvent, HostOptions, HostSession, RequestInfo},
    link::{limits::Limits, message::{Access, Ending}},
    platform::network::{adapters, usable},
    transfer::info::{TransferInfo, TransferState},
    PORT,
};

const NO_NETWORK: &str = "No Private network is connected. Connect to your network, set it to Private in the network settings, and try again.";
const MOST_SERVED: usize = 200;
/// Keeps these ids apart from those of the own queue.
const SERVED_IDS: u32 = 1 << 31;

pub(super) struct Hosting {
    pub session: HostSession,
    pub events: Task,
    pub folder: PathBuf,
    pub addresses: Vec<SocketAddrV4>,
    pub requests: Vec<RequestInfo>,
    pub guests: Vec<GuestInfo>,
}

impl Hosting {
    pub fn view(&self) -> SessionView {
        SessionView::Hosting {
            folder: self.folder.display().to_string(),
            addresses: self.addresses.iter().map(|address| address.ip().to_string()).collect(),
            requests: self.requests.iter().map(Into::into).collect(),
            guests: self.guests.iter().map(Into::into).collect(),
        }
    }
}

impl App {
    /// Shares the folder that the user picked last.
    pub async fn start_hosting(self: &Arc<Self>) -> Result<(), String> {
        let folder = self.state().picked.clone().ok_or("Choose a folder first.")?;
        let found = spawn_blocking(adapters).await.map_err(|error| error.to_string())?.map_err(|error| error.to_string())?;
        let addresses: Vec<_> = usable(&found).into_iter().map(|ip| SocketAddrV4::new(ip, PORT)).collect();
        if addresses.is_empty() {
            return Err(NO_NETWORK.into());
        }
        self.host(&folder, addresses, true).await
    }

    pub async fn host(self: &Arc<Self>, folder: &Path, addresses: Vec<SocketAddrV4>, watch_network: bool) -> Result<(), String> {
        let _turn = self.turn.lock().await;
        self.replace(Mode::Idle { reason: None }).await;
        let me = self.store.settings();
        let options = HostOptions {
            folder: folder.into(),
            name: me.name.clone(),
            avatar: me.avatar,
            addresses: addresses.clone(),
            limits: Limits::default(),
            watch_network,
        };
        let (send, events) = mpsc::channel(64);
        let session = HostSession::start(options, self.identity.clone(), send).await.map_err(|error| error.to_string())?;
        let id = new_id().ok_or("Windows gave no random numbers.")?;
        let beacon = Beacon { v: 1, id, name: me.name, avatar: me.avatar, port: session.port() };
        let ips = addresses.iter().map(|address| *address.ip()).collect();

        self.state().served.clear();
        self.show_transfers();
        // The task must know the token of the mode that holds the task.
        let (give, alive) = oneshot::channel();
        let app = self.clone();
        let events = tokio::spawn(async move { if let Ok(alive) = alive.await { app.serve(alive, events).await } });
        let hosting = Hosting { session, events, folder: folder.into(), addresses, requests: Vec::new(), guests: Vec::new() };
        let alive = self.replace(Mode::Hosting(hosting)).await;
        let _ = give.send(alive.clone());
        tokio::spawn(announce(beacon, ips, alive));
        Ok(())
    }

    pub async fn stop_hosting(&self) {
        let _turn = self.turn.lock().await;
        if matches!(self.state().mode, Mode::Hosting(_)) {
            self.replace(Mode::Idle { reason: None }).await;
        }
    }

    pub fn answer(&self, request: &str, access: Option<Access>) {
        self.with_host(request, |hosting, id| hosting.session.answer(id, access));
    }

    pub fn set_access(&self, guest: &str, access: Access) {
        self.with_host(guest, |hosting, id| {
            hosting.session.set_access(id, access);
            if let Some(guest) = hosting.guests.iter_mut().find(|guest| guest.id == id) {
                guest.access = access;
            }
        });
    }

    pub fn disconnect(&self, guest: &str) {
        self.with_host(guest, |hosting, id| hosting.session.disconnect(id));
    }

    /// A guest or request that is gone needs no answer: the page has already lost it.
    fn with_host(&self, id: &str, work: impl FnOnce(&mut Hosting, u32)) {
        if let (Mode::Hosting(hosting), Ok(id)) = (&mut self.state().mode, id.parse()) {
            work(hosting, id);
        }
        self.show_session();
    }

    async fn serve(&self, alive: tokio_util::sync::CancellationToken, mut events: mpsc::Receiver<HostEvent>) {
        while let Some(event) = events.recv().await {
            match event {
                // Also after the end, so that no row stays "running".
                HostEvent::Transfer(info) => self.served(info),
                HostEvent::Ended(why) => {
                    let reason = Some(ended(why).into());
                    self.follow(&alive, Mode::Idle { reason });
                }
                event => self.change(&alive, |mode| {
                    if let Mode::Hosting(hosting) = mode {
                        hosting.take(event);
                    }
                }),
            }
        }
    }

    fn served(&self, mut info: TransferInfo) {
        info.id |= SERVED_IDS;
        {
            let rows = &mut self.state().served;
            match rows.iter_mut().rev().find(|row| row.id == info.id) {
                Some(row) => *row = info,
                None => rows.push(info),
            }
            if rows.len() > MOST_SERVED {
                if let Some(old) = rows.iter().position(|row| row.state != TransferState::Running) {
                    rows.remove(old);
                }
            }
        }
        self.show_transfers();
    }
}

impl Hosting {
    fn take(&mut self, event: HostEvent) {
        match event {
            HostEvent::Asked(request) => self.requests.push(request),
            HostEvent::Gone(id) => self.requests.retain(|request| request.id != id),
            HostEvent::Joined(guest) => self.guests.push(guest),
            HostEvent::Left(id) => self.guests.retain(|guest| guest.id != id),
            HostEvent::Transfer(_) | HostEvent::Ended(_) => (),
        }
    }
}

fn ended(why: Ending) -> &'static str {
    match why {
        Ending::Stopped | Ending::Disconnected => "Sharing stopped because this laptop slept or its clock changed. Start it again.",
        Ending::FolderGone => "Sharing stopped because the folder is not there any more.",
        Ending::NetworkPublic => "Sharing stopped because the network was lost, changed or became Public.",
    }
}
