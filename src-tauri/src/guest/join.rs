use std::{net::SocketAddrV4, sync::Arc, time::Duration};

use tokio::{net::TcpStream, time::timeout};
use tokio_util::sync::CancellationToken;

use super::client::{GuestSession, TransferStream};
use crate::link::{
    code,
    error::LinkError,
    frame::{read_message, write_message},
    identity::{peer_id, server_name, Identity, PeerId},
    limits::Limits,
    message::{Decision, Hello, Refusal, VERSION},
    person::{clean_name, Person},
};

#[derive(Clone, Debug)]
pub struct JoinStep {
    pub code: String,
    pub host: Person,
}

#[derive(Debug, thiserror::Error)]
pub enum JoinError {
    #[error("{}", refusal_message(.0))]
    Refused(Refusal),
    #[error("Could not reach the host at this address.")]
    Unreachable,
    #[error("The request was cancelled.")]
    Cancelled,
    #[error("The secure connection failed.")]
    Broken,
}

impl From<LinkError> for JoinError {
    fn from(_: LinkError) -> Self {
        Self::Broken
    }
}

fn refusal_message(why: &Refusal) -> String {
    match why {
        Refusal::Version { host } if *host < VERSION => {
            "The host has an older version; ask them to update ShareFolder.".into()
        }
        Refusal::Version { .. } => "Your version is older; update ShareFolder and try again.".into(),
        Refusal::Busy => "The host is busy; try again in a moment.".into(),
        Refusal::Wait { seconds: 1 } => "Wait 1 second and try again.".into(),
        Refusal::Wait { seconds } => format!("Wait {seconds} seconds and try again."),
        Refusal::Declined => "The host declined; check with them before trying again.".into(),
        Refusal::Expired => "The request expired; try again when the host is ready.".into(),
        Refusal::Stopped => "Ask the host to start sharing again.".into(),
        Refusal::NotAccepted => "Ask to join the host again.".into(),
    }
}

pub fn parse_address(text: &str) -> Option<SocketAddrV4> {
    let text = text.trim();
    if let Ok(address) = text.parse::<SocketAddrV4>() {
        return (address.port() != 0).then_some(address);
    }
    Some(SocketAddrV4::new(text.parse().ok()?, crate::PORT))
}

pub async fn join(
    to: SocketAddrV4,
    me: Person,
    identity: Arc<Identity>,
    limits: Limits,
    on_code: impl FnOnce(JoinStep) + Send,
    cancel: CancellationToken,
) -> Result<GuestSession, JoinError> {
    let (mut stream, peer, step) = tokio::select! {
        biased;
        _ = cancel.cancelled() => return Err(JoinError::Cancelled),
        result = timeout(limits.handshake, handshake(to, &me, &identity)) => {
            result.map_err(|_| JoinError::Unreachable)??
        }
    };
    let person = step.host.clone();
    on_code(step);

    let wait = limits.answer + Duration::from_secs(5);
    let decision = tokio::select! {
        biased;
        _ = cancel.cancelled() => return Err(JoinError::Cancelled),
        result = timeout(wait, read_message::<Decision>(&mut stream)) => {
            result.map_err(|_| JoinError::Broken)??
        }
    };
    match decision {
        Decision::Refused { why } => Err(JoinError::Refused(why)),
        Decision::Accepted { folder, access } => {
            let host = JoinedHost { person, folder: clean_name(&folder), limits, to, identity, peer };
            Ok(GuestSession::start(host, stream, access))
        }
    }
}

async fn handshake(
    to: SocketAddrV4,
    me: &Person,
    identity: &Identity,
) -> Result<(TransferStream, PeerId, JoinStep), JoinError> {
    let (mut stream, peer) = connect(to, identity).await?;
    let nonce = code::random32()?;
    let secret = code::secret(stream.get_ref().1)?;
    let hello = Hello::Control { version: VERSION, commit: code::commit(&nonce) };
    write_message(&mut stream, &hello).await?;
    let (host, code) = code::guest_code(&mut stream, &secret, &nonce, me)
        .await?
        .map_err(JoinError::Refused)?;
    Ok((stream, peer, JoinStep { code, host }))
}

async fn connect(to: SocketAddrV4, identity: &Identity) -> Result<(TransferStream, PeerId), JoinError> {
    let tcp = TcpStream::connect(to).await.map_err(|_| JoinError::Unreachable)?;
    let stream = identity
        .connector()
        .connect(server_name(), tcp)
        .await
        .map_err(|_| JoinError::Broken)?;
    let peer = peer_id(stream.get_ref().1)?;
    Ok((stream, peer))
}

pub(super) struct JoinedHost {
    pub person: Person,
    pub folder: String,
    pub limits: Limits,
    to: SocketAddrV4,
    identity: Arc<Identity>,
    peer: PeerId,
}

impl JoinedHost {
    pub(super) async fn reconnect(&self) -> Result<TransferStream, JoinError> {
        let (stream, peer) = connect(self.to, &self.identity).await?;
        if peer != self.peer {
            return Err(JoinError::Broken);
        }
        Ok(stream)
    }
}
