#![allow(deprecated)] // rustls marks `ring` as old only because it has no post-quantum keys

use std::{net::Ipv4Addr, sync::Arc};

use rcgen::{CertificateParams, DistinguishedName, DnType, KeyPair};
use ring::digest::{digest, SHA256};
use rustls::{
    client::Resumption,
    crypto::ring::default_provider,
    pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName},
    server::NoServerSessionStorage,
    version::TLS13,
    ClientConfig, CommonState, Error, ServerConfig,
};
use tokio_rustls::{TlsAcceptor, TlsConnector};

use super::{code::random32, error::LinkError, verifier::AnyCertificate};

/// SHA-256 of the certificate.
pub type PeerId = [u8; 32];

/// A new certificate and key for each start of the app, in memory only.
pub struct Identity {
    id: PeerId,
    acceptor: TlsAcceptor,
    connector: TlsConnector,
}

impl Identity {
    pub fn new() -> Result<Self, LinkError> {
        let key = KeyPair::generate()?;
        let mut params = CertificateParams::new(Vec::new())?;
        params.distinguished_name = DistinguishedName::new();
        let name: String = random32()?[..8].iter().map(|byte| format!("{byte:02x}")).collect();
        params.distinguished_name.push(DnType::CommonName, name);
        let certificate = params.self_signed(&key)?.der().clone();
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der()));

        let provider = Arc::new(default_provider());
        let verifier = Arc::new(AnyCertificate::new(provider.clone()));
        let mut server = ServerConfig::builder_with_provider(provider.clone())
            .with_protocol_versions(&[&TLS13])?
            .with_client_cert_verifier(verifier.clone())
            .with_single_cert(vec![certificate.clone()], key.clone_key())?;
        server.session_storage = Arc::new(NoServerSessionStorage {});
        server.send_tls13_tickets = 0;
        let mut client = ClientConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&TLS13])?
            .dangerous()
            .with_custom_certificate_verifier(verifier)
            .with_client_auth_cert(vec![certificate.clone()], key)?;
        client.resumption = Resumption::disabled();

        Ok(Self {
            id: fingerprint(&certificate),
            acceptor: TlsAcceptor::from(Arc::new(server)),
            connector: TlsConnector::from(Arc::new(client)),
        })
    }

    pub fn id(&self) -> PeerId {
        self.id
    }

    pub fn acceptor(&self) -> TlsAcceptor {
        self.acceptor.clone()
    }

    pub fn connector(&self) -> TlsConnector {
        self.connector.clone()
    }
}

pub fn peer_id(state: &CommonState) -> Result<PeerId, LinkError> {
    let certificate = state.peer_certificates().and_then(|chain| chain.first()).ok_or(Error::NoCertificatesPresented)?;
    Ok(fingerprint(certificate))
}

/// TLS asks for a name. An address is never sent, and nothing checks it.
pub fn server_name() -> ServerName<'static> {
    ServerName::IpAddress(Ipv4Addr::LOCALHOST.into())
}

fn fingerprint(certificate: &CertificateDer<'_>) -> PeerId {
    let mut id = [0; 32];
    id.copy_from_slice(digest(&SHA256, certificate).as_ref());
    id
}
