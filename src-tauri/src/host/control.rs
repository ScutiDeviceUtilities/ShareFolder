use std::{net::Ipv4Addr, sync::{atomic::Ordering, Arc}};

use tokio::{
    io::{split, AsyncReadExt},
    net::TcpStream,
    sync::{mpsc, OwnedSemaphorePermit},
    task::spawn_blocking,
    time::{interval_at, sleep, timeout, timeout_at, Instant, MissedTickBehavior},
};
use tokio_rustls::server::TlsStream;

use super::{
    answer::answer,
    guests::{GuestInfo, Ticket},
    server::{lock, Host, HostEvent, Request, RequestInfo},
};
use crate::{
    link::{
        code,
        error::LinkError,
        frame::{read_message, read_raw, write_message},
        identity::{peer_id, PeerId},
        message::{
            Access, Ask, Decision, Hello, HelloVersion, HostHello, Ready, Refusal,
            ToGuest, ToHost, TransferStart, VERSION,
        },
        person::Person,
    },
    transfer::serve::{serve, Served},
};

type Stream = TlsStream<TcpStream>;

pub(super) struct Slot {
    host: Arc<Host>,
    address: Ipv4Addr,
    deadline: Instant,
}

impl Slot {
    pub(super) fn take(host: &Arc<Host>, address: Ipv4Addr) -> Option<Self> {
        let mut starting = lock(&host.starting);
        if starting.len() >= 32 || starting.iter().filter(|ip| **ip == address).count() >= 4 {
            return None;
        }
        starting.push(address);
        Some(Self { host: host.clone(), address, deadline: Instant::now() + host.limits.handshake })
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        let mut starting = lock(&self.host.starting);
        if let Some(index) = starting.iter().position(|ip| *ip == self.address) {
            starting.swap_remove(index);
        }
    }
}

enum Route<'a> {
    Control(Request<'a>, Person, String),
    Transfer(TransferStart, Ticket, OwnedSemaphorePermit),
}

pub(super) async fn run(tcp: TcpStream, slot: Slot) {
    let host = slot.host.clone();
    let address = slot.address;
    let handshake = tokio::select! {
        biased;
        _ = host.stop.cancelled() => return,
        result = timeout_at(slot.deadline, negotiate(&host, tcp, address)) => result,
    };
    drop(slot);
    let Ok(Ok(Some((mut stream, peer, route)))) = handshake else { return };
    match route {
        Route::Transfer(start, ticket, _permit) => {
            let served = Served {
                id: host.next_transfer.fetch_add(1, Ordering::Relaxed),
                guest: ticket.guest,
                root: host.root.clone(),
                access: ticket.access,
                stop: ticket.stop,
            };
            serve(&mut stream, start, served, |info| host.emit(HostEvent::Transfer(info))).await;
        }
        Route::Control(request, person, code) => {
            let id = request.id;
            let info = RequestInfo { id, name: person.name.clone(), avatar: person.avatar, address, code };
            let Some(decision) = wait(&host, &mut stream, request, info).await else { return };
            let admission = decision.and_then(|access| {
                if host.stop.is_cancelled() {
                    return Err(Refusal::Stopped);
                }
                let stop = host.stop.child_token();
                if !host.guests.add(peer, id, person.clone(), address, access, stop) {
                    return Err(Refusal::Busy);
                }
                Ok(access)
            });
            let access = match admission {
                Ok(access) => access,
                Err(why) => {
                    let reply = Decision::Refused { why };
                    let _ = timeout(host.limits.lost, write_message(&mut stream, &reply)).await;
                    return;
                }
            };
            let _member = Member { host: &host, peer, id };
            let Some(ticket) = host.guests.find(&peer) else { return };
            let reply = Decision::Accepted { folder: host.root.name(), access };
            if !matches!(timeout(host.limits.lost, write_message(&mut stream, &reply)).await, Ok(Ok(()))) {
                return;
            }
            host.emit(HostEvent::Joined(GuestInfo { id, name: person.name, avatar: person.avatar, address, access }));
            online(&host, stream, ticket).await;
        }
    }
}

#[derive(serde::Deserialize)]
struct HelloKind {
    #[serde(rename = "type")]
    kind: String,
}

async fn negotiate(host: &Host, tcp: TcpStream, address: Ipv4Addr) -> Result<Option<(Stream, PeerId, Route<'_>)>, LinkError> {
    let mut stream = host.identity.acceptor().accept(tcp).await?;
    let raw = read_raw(&mut stream).await?;
    if serde_json::from_slice::<HelloVersion>(&raw)?.version != VERSION {
        let why = Refusal::Version { host: VERSION };
        if serde_json::from_slice::<HelloKind>(&raw).is_ok_and(|h| h.kind == "Transfer") {
            write_message(&mut stream, &Ready::Refused { why }).await?;
        } else {
            write_message(&mut stream, &HostHello::Refused { why }).await?;
        }
        return Ok(None);
    }
    let peer = peer_id(stream.get_ref().1)?;
    let route = match serde_json::from_slice(&raw)? {
        Hello::Control { commit, .. } => {
            let request = match host.open(address) {
                Ok(request) => request,
                Err(why) => {
                    write_message(&mut stream, &HostHello::Refused { why }).await?;
                    return Ok(None);
                }
            };
            let secret = code::secret(stream.get_ref().1)?;
            let (person, code) = code::host_code(&mut stream, &secret, &commit, &host.me).await?;
            Route::Control(request, person, code)
        }
        Hello::Transfer { start, .. } => {
            let Some(ticket) = host.guests.find(&peer) else {
                write_message(&mut stream, &Ready::Refused { why: Refusal::NotAccepted }).await?;
                return Ok(None);
            };
            let Ok(permit) = ticket.busy.clone().try_acquire_owned() else {
                write_message(&mut stream, &Ready::Refused { why: Refusal::Busy }).await?;
                return Ok(None);
            };
            Route::Transfer(start, ticket, permit)
        }
    };
    Ok(Some((stream, peer, route)))
}

async fn wait(
    host: &Host,
    stream: &mut Stream,
    mut request: Request<'_>,
    info: RequestInfo,
) -> Option<Result<Access, Refusal>> {
    let reply = request.ask(info);
    let mut byte = [0];
    let decision = tokio::select! {
        biased;
        _ = host.stop.cancelled() => Err(Refusal::Stopped),
        _ = sleep(host.limits.answer) => Err(Refusal::Expired),
        choice = reply => choice.ok()?.ok_or(Refusal::Declined),
        _ = stream.read(&mut byte) => return None,
    };
    request.wait = matches!(decision, Err(Refusal::Declined | Refusal::Expired));
    Some(decision)
}

struct Member<'a> {
    host: &'a Host,
    peer: PeerId,
    id: u32,
}

impl Drop for Member<'_> {
    fn drop(&mut self) {
        self.host.guests.remove(&self.peer);
        self.host.emit(HostEvent::Left(self.id));
    }
}

async fn online(host: &Host, stream: Stream, ticket: Ticket) {
    let (mut reader, mut writer) = split(stream);
    let (tx, mut rx) = mpsc::channel(64);
    let limits = host.limits;
    let incoming = async {
        let mut deadline = Instant::now() + limits.lost;
        while let Ok(Ok(message)) = timeout_at(deadline, read_message(&mut reader)).await {
            deadline = Instant::now() + limits.lost;
            match message {
                ToHost::Ping => (),
                ToHost::Leave => return,
                ToHost::Ask { id, what } => {
                    // Never waits: a slow delete must not hold up the pings behind it.
                    if tx.try_send((id, what)).is_err() {
                        return;
                    }
                }
            }
        }
    };
    let outgoing = async {
        let mut access = ticket.access.clone();
        let mut ping = interval_at(Instant::now() + limits.ping, limits.ping);
        ping.set_missed_tick_behavior(MissedTickBehavior::Skip);
        loop {
            let reply = next_answer(host, &ticket, &mut rx);
            tokio::pin!(reply);
            loop {
                let message = tokio::select! {
                    biased;
                    _ = ticket.stop.cancelled() => ToGuest::Ended { why: host.reason() },
                    changed = access.changed() => {
                        if changed.is_err() { return; }
                        ToGuest::Access { access: *access.borrow_and_update() }
                    }
                    _ = ping.tick() => ToGuest::Ping,
                    result = &mut reply => match result {
                        Some(message) => message,
                        None => return,
                    },
                };
                if !matches!(timeout(limits.lost, write_message(&mut writer, &message)).await, Ok(Ok(()))) {
                    return;
                }
                match message {
                    ToGuest::Ended { .. } => return,
                    ToGuest::Answer { .. } => break,
                    _ => (),
                }
            }
        }
    };
    tokio::select! {
        biased;
        _ = outgoing => (),
        _ = incoming => (),
    }
}

async fn next_answer(host: &Host, ticket: &Ticket, questions: &mut mpsc::Receiver<(u32, Ask)>) -> Option<ToGuest> {
    let (id, what) = questions.recv().await?;
    let root = host.root.clone();
    let access = ticket.access.clone();
    let stop = ticket.stop.clone();
    let result = spawn_blocking(move || {
        if stop.is_cancelled() {
            return None;
        }
        let current = *access.borrow();
        Some(answer(&root, current, what))
    }).await.ok()??;
    Some(ToGuest::Answer { id, result })
}
