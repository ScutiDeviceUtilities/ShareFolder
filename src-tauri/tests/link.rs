#![allow(deprecated)] // see `link/identity.rs`

use std::sync::Arc;

use rustls::{pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer}, ClientConfig};
use sharefolder::link::{code, error::LinkError, frame, identity::{peer_id, server_name, Identity}, message::{HostHello, Reveal}, person::Person};
use tokio::io::{duplex, AsyncWriteExt, DuplexStream};
use tokio_rustls::{client, server, TlsConnector};

type Pair = (server::TlsStream<DuplexStream>, client::TlsStream<DuplexStream>);

fn me(name: &str) -> Person { Person { name: name.into(), avatar: 1 } }

async fn connect(host: &Identity, guest: &Identity) -> Pair {
    let (a, b) = duplex(1 << 16);
    let (host, guest) = tokio::join!(host.acceptor().accept(a), guest.connector().connect(server_name(), b));
    (host.unwrap(), guest.unwrap())
}

async fn codes(host: &mut server::TlsStream<DuplexStream>, guest: &mut client::TlsStream<DuplexStream>) -> (String, String) {
    let nonce = code::random32().unwrap();
    let commit = code::commit(&nonce);
    let host_secret = code::secret(host.get_ref().1).unwrap();
    let guest_secret = code::secret(guest.get_ref().1).unwrap();
    let (host_me, guest_me) = (me("Host"), me("Guest"));
    let (a, b) = tokio::join!(code::host_code(host, &host_secret, &commit, &host_me), code::guest_code(guest, &guest_secret, &nonce, &guest_me));
    let ((seen_guest, a), (seen_host, b)) = (a.unwrap(), b.unwrap().unwrap());
    assert_eq!((seen_guest.name.as_str(), seen_host.name.as_str()), ("Guest", "Host"));
    (a, b)
}

#[tokio::test]
async fn both_sides_see_the_same_code_and_certificate() {
    let (host, guest) = (Identity::new().unwrap(), Identity::new().unwrap());
    let (mut a, mut b) = connect(&host, &guest).await;
    assert_eq!(peer_id(a.get_ref().1).unwrap(), guest.id());
    assert_eq!(peer_id(b.get_ref().1).unwrap(), host.id());
    let (x, y) = codes(&mut a, &mut b).await;
    assert_eq!(x, y);
    assert!(x.len() == 6 && x.bytes().all(|c| c.is_ascii_digit()));
}

#[test]
fn a_code_depends_on_every_part() {
    let base = code::code(&[1; 32], &[2; 32], &[3; 32]);
    assert_eq!(base, code::code(&[1; 32], &[2; 32], &[3; 32]));
    for other in [code::code(&[9; 32], &[2; 32], &[3; 32]), code::code(&[1; 32], &[9; 32], &[3; 32]), code::code(&[1; 32], &[2; 32], &[9; 32])] {
        assert_ne!(base, other);
    }
}

#[tokio::test]
async fn a_relay_has_two_different_secrets() {
    let (host, guest, relay) = (Identity::new().unwrap(), Identity::new().unwrap(), Identity::new().unwrap());
    let (to_host, _x) = connect(&host, &relay).await;
    let (to_guest, _y) = connect(&relay, &guest).await;
    assert_ne!(code::secret(to_host.get_ref().1).unwrap(), code::secret(to_guest.get_ref().1).unwrap());
}

#[tokio::test]
async fn a_changed_random_value_is_refused() {
    let (mut a, mut b) = duplex(4096);
    let guest = async {
        let _: HostHello = frame::read_message(&mut b).await.unwrap();
        frame::write_message(&mut b, &Reveal { nonce: [8; 32], name: "x".into(), avatar: 0 }).await.unwrap();
    };
    let (host, commit) = (me("Host"), code::commit(&[7; 32]));
    let (result, ()) = tokio::join!(code::host_code(&mut a, &[1; 32], &commit, &host), guest);
    assert!(matches!(result, Err(LinkError::Code)));
}

fn client(certificate: Option<(CertificateDer<'static>, PrivateKeyDer<'static>)>, versions: &[&'static rustls::SupportedProtocolVersion]) -> TlsConnector {
    #[derive(Debug)]
    struct Any;
    impl rustls::client::danger::ServerCertVerifier for Any {
        fn verify_server_cert(&self, _: &CertificateDer<'_>, _: &[CertificateDer<'_>], _: &rustls::pki_types::ServerName<'_>, _: &[u8], _: rustls::pki_types::UnixTime)
            -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> { Ok(rustls::client::danger::ServerCertVerified::assertion()) }
        fn verify_tls12_signature(&self, _: &[u8], _: &CertificateDer<'_>, _: &rustls::DigitallySignedStruct)
            -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> { Ok(rustls::client::danger::HandshakeSignatureValid::assertion()) }
        fn verify_tls13_signature(&self, _: &[u8], _: &CertificateDer<'_>, _: &rustls::DigitallySignedStruct)
            -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> { Ok(rustls::client::danger::HandshakeSignatureValid::assertion()) }
        fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
            rustls::crypto::ring::default_provider().signature_verification_algorithms.supported_schemes()
        }
    }
    #[derive(Debug)]
    struct Fixed(Arc<rustls::sign::CertifiedKey>);
    impl rustls::client::ResolvesClientCert for Fixed {
        fn resolve(&self, _: &[&[u8]], _: &[rustls::SignatureScheme]) -> Option<Arc<rustls::sign::CertifiedKey>> { Some(self.0.clone()) }
        fn has_certs(&self) -> bool { true }
    }
    let builder = ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider())).with_protocol_versions(versions).unwrap()
        .dangerous().with_custom_certificate_verifier(Arc::new(Any));
    TlsConnector::from(Arc::new(match certificate {
        None => builder.with_no_client_auth(),
        Some((certificate, key)) => {
            let key = rustls::crypto::ring::sign::any_supported_type(&key).unwrap();
            builder.with_client_cert_resolver(Arc::new(Fixed(Arc::new(rustls::sign::CertifiedKey::new(vec![certificate], key)))))
        }
    }))
}

async fn accepted(connector: TlsConnector) -> bool {
    let (a, b) = duplex(1 << 16);
    let host = Identity::new().unwrap();
    let acceptor = host.acceptor();
    let guest = async { if let Ok(mut stream) = connector.connect(server_name(), b).await { let _ = stream.write_all(b"x").await; let _ = stream.flush().await; } };
    tokio::join!(acceptor.accept(a), guest).0.is_ok()
}

fn pair() -> (CertificateDer<'static>, PrivateKeyDer<'static>) {
    let made = rcgen::generate_simple_self_signed(vec!["x".into()]).unwrap();
    (made.cert.der().clone(), PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(made.signing_key.serialize_der())))
}

#[tokio::test]
async fn only_the_owner_of_a_certificate_can_use_it() {
    let tls13 = &[&rustls::version::TLS13][..];
    let (mine, other) = (pair(), pair());
    assert!(accepted(client(Some((mine.0.clone(), mine.1)), tls13)).await);
    assert!(!accepted(client(Some((mine.0, other.1)), tls13)).await, "a certificate with the key of another");
    assert!(!accepted(client(None, tls13)).await, "no certificate");
}

#[tokio::test]
async fn sizes_are_checked_before_reading() {
    let (mut a, mut b) = duplex(64);
    b.write_all(&(1024 * 1024 + 1u32).to_be_bytes()).await.unwrap();
    assert!(matches!(frame::read_message::<Reveal>(&mut a).await, Err(LinkError::TooLarge)));
    let (mut a, mut b) = duplex(64);
    b.write_all(&(frame::CHUNK as u32 + 1).to_be_bytes()).await.unwrap();
    assert!(matches!(frame::read_chunk(&mut a, &mut Vec::new()).await, Err(LinkError::TooLarge)));
    let (mut a, mut b) = duplex(64);
    b.write_all(&[0, 0, 0, 9, b'{']).await.unwrap();
    drop(b);
    assert!(frame::read_message::<Reveal>(&mut a).await.is_err());
}

#[tokio::test]
async fn chunks_arrive_whole_and_empty_ends() {
    let (mut a, mut b) = duplex(1 << 20);
    frame::write_chunk(&mut b, &vec![5; frame::CHUNK]).await.unwrap();
    frame::write_chunk(&mut b, &[]).await.unwrap();
    b.flush().await.unwrap();
    let mut buffer = Vec::new();
    assert_eq!(frame::read_chunk(&mut a, &mut buffer).await.unwrap(), frame::CHUNK);
    assert!(buffer.iter().all(|byte| *byte == 5));
    assert_eq!(frame::read_chunk(&mut a, &mut buffer).await.unwrap(), 0);
}
