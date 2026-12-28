use std::{net::{Ipv4Addr, SocketAddrV4}, sync::Arc, time::Duration};

use tokio::{task::spawn_blocking, time::sleep};
use tokio_util::sync::CancellationToken;

use super::{
    snapshot::{spaced, PersonView, SessionView},
    state::{App, Mode},
};
use crate::{
    discovery::{hosts::SeenHost, socket::listen},
    guest::{client::GuestSession, join::{join, parse_address, JoinError, JoinStep}},
    link::{limits::Limits, message::Ending, person::Person},
    platform::network::{adapters, usable, Adapter},
};

const CHECK: Duration = Duration::from_secs(5);

#[derive(Default)]
pub(super) struct Looking {
    hosts: Vec<SeenHost>,
    public_network: bool,
    reason: Option<String>,
    waiting: Option<Waiting>,
}

struct Waiting {
    host: PersonView,
    code: Option<String>,
    cancel: CancellationToken,
}

impl Drop for Waiting {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

pub(super) struct Joined {
    pub session: GuestSession,
    host: PersonView,
}

impl Looking {
    pub fn view(&self) -> SessionView {
        if let Some(waiting) = &self.waiting {
            return SessionView::Waiting { host: waiting.host.clone(), code: waiting.code.clone() };
        }
        // A host with two connections sends the same id from both.
        let mut hosts: Vec<PersonView> = Vec::new();
        for host in &self.hosts {
            if hosts.iter().all(|known| known.id != host.id) {
                hosts.push(person(host));
            }
        }
        SessionView::Looking { hosts, public_network: self.public_network, reason: self.reason.clone() }
    }
}

impl Joined {
    pub fn view(&self) -> SessionView {
        SessionView::Joined { host: self.host.clone(), folder: self.session.folder().into(), access: self.session.access() }
    }
}

fn person(host: &SeenHost) -> PersonView {
    PersonView { id: host.id.clone(), name: host.name.clone(), avatar: host.avatar }
}

impl App {
    pub async fn start_looking(self: &Arc<Self>) {
        let _turn = self.turn.lock().await;
        let alive = self.replace(Mode::Looking(Looking::default())).await;
        tokio::spawn(self.clone().look(alive));
    }

    /// Ends looking, waiting and a joined session.
    pub async fn leave(&self) {
        let _turn = self.turn.lock().await;
        if matches!(self.state().mode, Mode::Looking(_) | Mode::Joined(_)) {
            self.replace(Mode::Idle { reason: None }).await;
        }
    }

    pub fn join(self: &Arc<Self>, id: &str) -> Result<(), String> {
        let found = match &self.state().mode {
            Mode::Looking(looking) => looking.hosts.iter().find(|host| host.id == id).cloned(),
            _ => None,
        };
        let host = found.ok_or("This host is not there any more.")?;
        self.ask(host.address, person(&host))
    }

    pub fn join_address(self: &Arc<Self>, address: &str) -> Result<(), String> {
        let to = parse_address(address).ok_or("Enter an address such as 192.168.1.10.")?;
        self.ask(to, PersonView { id: to.to_string(), name: to.ip().to_string(), avatar: 0 })
    }

    pub fn cancel_join(&self) {
        if let Mode::Looking(looking) = &mut self.state().mode {
            looking.waiting = None;
            looking.reason = None;
        }
        self.show_session();
    }

    fn ask(self: &Arc<Self>, to: SocketAddrV4, host: PersonView) -> Result<(), String> {
        let cancel = CancellationToken::new();
        match &mut self.state().mode {
            Mode::Looking(looking) if looking.waiting.is_none() => {
                looking.reason = None;
                looking.waiting = Some(Waiting { host: host.clone(), code: None, cancel: cancel.clone() });
            }
            _ => return Err("Press Join a host first.".into()),
        }
        self.show_session();
        tokio::spawn(self.clone().wait(to, host, cancel));
        Ok(())
    }

    async fn wait(self: Arc<Self>, to: SocketAddrV4, mut host: PersonView, cancel: CancellationToken) {
        let me = self.store.settings();
        let me = Person { name: me.name, avatar: me.avatar };
        let on_code = |step: JoinStep| {
            self.waiting(&cancel, |waiting| {
                waiting.code = Some(spaced(&step.code));
                waiting.host.name = step.host.name;
                waiting.host.avatar = step.host.avatar;
            });
        };
        let session = match join(to, me, self.identity.clone(), Limits::default(), on_code, cancel.clone()).await {
            Ok(session) => session,
            Err(JoinError::Cancelled) => return,
            Err(error) => {
                if let (Mode::Looking(looking), false) = (&mut self.state().mode, cancel.is_cancelled()) {
                    looking.waiting = None;
                    looking.reason = Some(error.to_string());
                }
                return self.show_session();
            }
        };
        host.name = session.host().name.clone();
        host.avatar = session.host().avatar;
        let _turn = self.turn.lock().await;
        // The user can press Cancel at the moment that the host accepts.
        if cancel.is_cancelled() {
            return session.leave().await;
        }
        self.new_queue(Some(session.clone())).await;
        let alive = self.state().alive.clone();
        let joined = Mode::Joined(Joined { session: session.clone(), host });
        if cancel.is_cancelled() {
            return session.leave().await;
        }
        match self.follow(&alive, joined) {
            Some(alive) => drop(tokio::spawn(self.clone().stay(alive, session))),
            None => session.leave().await,
        }
    }

    fn waiting(&self, cancel: &CancellationToken, change: impl FnOnce(&mut Waiting)) {
        if let Mode::Looking(Looking { waiting: Some(waiting), .. }) = &mut self.state().mode {
            if !cancel.is_cancelled() {
                change(waiting);
            }
        }
        self.show_session();
    }

    /// Follows a joined session to its end, then goes back to the radar with the reason.
    async fn stay(self: Arc<Self>, alive: CancellationToken, session: GuestSession) {
        let mut events = session.events();
        loop {
            tokio::select! {
                _ = alive.cancelled() => return,
                _ = session.closed() => break,
                _ = events.recv() => self.show_session(),
            }
        }
        let reason = Some(ended(session.ended().flatten()).into());
        if let Some(alive) = self.follow(&alive, Mode::Looking(Looking { reason, ..Default::default() })) {
            self.look(alive).await;
        }
    }

    /// Listens for hosts, and starts again when the network connections change.
    async fn look(self: Arc<Self>, alive: CancellationToken) {
        while self.discover && !alive.is_cancelled() {
            let found = connections().await;
            let public_network = usable(&found).is_empty();
            self.looking(&alive, |looking| {
                looking.public_network = public_network;
                looking.hosts.clear();
            });
            let ips: Vec<Ipv4Addr> = found.iter().map(|adapter| adapter.ip).collect();
            let app = self.clone();
            let own = alive.clone();
            let show = move |hosts| app.looking(&own, |looking| looking.hosts = hosts);
            tokio::select! {
                result = listen(ips, show, alive.clone()) => if result.is_err() {
                    self.looking(&alive, |looking| {
                        looking.reason.get_or_insert_with(|| "Hosts cannot be found, because UDP port 26517 is not free. Connect by address.".into());
                    });
                    tokio::select! { _ = alive.cancelled() => return, _ = changed(&found) => () }
                },
                _ = changed(&found) => (),
            }
        }
    }

    fn looking(&self, alive: &CancellationToken, change: impl FnOnce(&mut Looking)) {
        self.change(alive, |mode| {
            if let Mode::Looking(looking) = mode {
                change(looking);
            }
        });
    }
}

async fn connections() -> Vec<Adapter> {
    spawn_blocking(adapters).await.ok().and_then(Result::ok).unwrap_or_default()
}

async fn changed(before: &[Adapter]) {
    loop {
        sleep(CHECK).await;
        if connections().await != before {
            return;
        }
    }
}

fn ended(why: Option<Ending>) -> &'static str {
    match why {
        Some(Ending::Stopped) => "The host stopped sharing.",
        Some(Ending::Disconnected) => "The host ended the connection.",
        Some(Ending::FolderGone) => "The shared folder is not there any more.",
        Some(Ending::NetworkPublic) => "The network of the host was lost, changed or became Public.",
        None => "The connection to the host was lost.",
    }
}
