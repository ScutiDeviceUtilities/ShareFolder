#![allow(dead_code)]

use std::{fs, net::{Ipv4Addr, SocketAddrV4}, sync::Arc, time::Duration};

use sharefolder::{
    files::names::RelPath,
    guest::{client::GuestSession, join::{join, JoinError}},
    host::server::{HostEvent, HostOptions, HostSession},
    link::{identity::Identity, limits::Limits, message::Access, person::Person},
};
use tokio::{sync::mpsc, time::timeout};
use tokio_util::sync::CancellationToken;

pub struct Host { pub session: HostSession, pub events: mpsc::Receiver<HostEvent>, pub at: SocketAddrV4, pub dir: tempfile::TempDir }

pub fn limits() -> Limits {
    Limits { handshake: Duration::from_secs(5), answer: Duration::from_millis(600), ping: Duration::from_millis(100), lost: Duration::from_millis(600) }
}

pub async fn host() -> Host {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a.txt"), "a").unwrap();
    let (send, events) = mpsc::channel(64);
    let options = HostOptions { folder: dir.path().into(), name: "Host".into(), avatar: 2, addresses: vec![SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0)], limits: limits(), watch_network: false };
    let session = HostSession::start(options, Arc::new(Identity::new().unwrap()), send).await.unwrap();
    Host { at: SocketAddrV4::new(Ipv4Addr::LOCALHOST, session.port()), session, events, dir }
}

impl Host {
    pub async fn next(&mut self) -> HostEvent { timeout(Duration::from_secs(5), self.events.recv()).await.unwrap().unwrap() }
    pub async fn asked(&mut self) -> (u32, String) {
        loop { if let HostEvent::Asked(info) = self.next().await { return (info.id, info.code) } }
    }
    pub async fn left(&mut self) { while !matches!(self.next().await, HostEvent::Left(_)) {} }
}

pub fn guest(at: SocketAddrV4, cancel: CancellationToken) -> (tokio::task::JoinHandle<Result<GuestSession, JoinError>>, mpsc::UnboundedReceiver<String>) {
    let (send, code) = mpsc::unbounded_channel();
    let me = Person { name: "Guest".into(), avatar: 1 };
    let identity = Arc::new(Identity::new().unwrap());
    (tokio::spawn(join(at, me, identity, limits(), move |step| { let _ = send.send(step.code); }, cancel)), code)
}

pub async fn joined(access: Access) -> (Host, GuestSession, u32) {
    let mut host = host().await;
    let (session, id) = join_again(&mut host, access).await;
    (host, session, id)
}

pub async fn join_again(host: &mut Host, access: Access) -> (GuestSession, u32) {
    let (joining, mut code) = guest(host.at, CancellationToken::new());
    let (id, shown) = host.asked().await;
    assert_eq!(code.recv().await.unwrap(), shown);
    host.session.answer(id, Some(access));
    let session = joining.await.unwrap().unwrap();
    while !matches!(host.next().await, HostEvent::Joined(_)) {}
    (session, id)
}

pub fn rel(name: &str) -> RelPath { RelPath::parse(vec![name.into()]).unwrap() }
