use ring::{
    digest::{digest, SHA256},
    hmac,
    rand::{SecureRandom, SystemRandom},
};
use rustls::{ConnectionCommon, Error};
use tokio::io::{AsyncRead, AsyncWrite};

use super::{
    error::LinkError,
    frame::{read_message, write_message},
    message::{Bytes32, HostHello, Refusal, Reveal},
    person::{clean_avatar, clean_name, Person},
};

const LABEL: &[u8] = b"EXPORTER-sharefolder-code-v1";

pub fn random32() -> Result<Bytes32, LinkError> {
    let mut bytes = [0; 32];
    SystemRandom::new().fill(&mut bytes).map_err(|_| Error::FailedToGetRandomBytes)?;
    Ok(bytes)
}

pub fn commit(nonce: &Bytes32) -> Bytes32 {
    let mut commit = [0; 32];
    commit.copy_from_slice(digest(&SHA256, nonce).as_ref());
    commit
}

pub fn code(secret: &[u8; 32], host: &Bytes32, guest: &Bytes32) -> String {
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret);
    let tag = hmac::sign(&key, &[b"sharefolder-code-v1".as_slice(), host, guest].concat());
    let mut first = [0; 8];
    first.copy_from_slice(&tag.as_ref()[..8]);
    format!("{:06}", u64::from_be_bytes(first) % 1_000_000)
}

/// Belongs to this one connection. Somebody in the middle has two connections, so two secrets.
pub fn secret<Data>(connection: &ConnectionCommon<Data>) -> Result<[u8; 32], LinkError> {
    Ok(connection.export_keying_material([0; 32], LABEL, None)?)
}

/// The guest is bound to `commit` before it sees the random value of the host, so nobody can search for a matching code.
pub async fn host_code<S: AsyncRead + AsyncWrite + Unpin>(stream: &mut S, secret: &[u8; 32], commit_seen: &Bytes32, me: &Person) -> Result<(Person, String), LinkError> {
    let nonce = random32()?;
    write_message(stream, &HostHello::Nonce { nonce, name: me.name.clone(), avatar: me.avatar }).await?;
    let reveal: Reveal = read_message(stream).await?;
    if commit(&reveal.nonce) != *commit_seen {
        return Err(LinkError::Code);
    }
    Ok((person(&reveal.name, reveal.avatar), code(secret, &nonce, &reveal.nonce)))
}

pub async fn guest_code<S: AsyncRead + AsyncWrite + Unpin>(stream: &mut S, secret: &[u8; 32], nonce: &Bytes32, me: &Person) -> Result<Result<(Person, String), Refusal>, LinkError> {
    match read_message(stream).await? {
        HostHello::Refused { why } => Ok(Err(why)),
        HostHello::Nonce { nonce: host, name, avatar } => {
            write_message(stream, &Reveal { nonce: *nonce, name: me.name.clone(), avatar: me.avatar }).await?;
            Ok(Ok((person(&name, avatar), code(secret, &host, nonce))))
        }
    }
}

fn person(name: &str, avatar: u8) -> Person {
    Person { name: clean_name(name), avatar: clean_avatar(avatar) }
}
