use std::io;

#[derive(Debug, thiserror::Error)]
pub enum LinkError {
    #[error("The connection was lost.")]
    Io(#[from] io::Error),
    #[error("The secure connection failed.")]
    Tls(#[from] rustls::Error),
    #[error("The certificate could not be made.")]
    Certificate(#[from] rcgen::Error),
    #[error("The other laptop sent something that could not be read.")]
    Message(#[from] serde_json::Error),
    #[error("The other laptop sent too much at once.")]
    TooLarge,
    #[error("The security check failed.")]
    Code,
    #[error("The other laptop did not answer in time.")]
    Timeout,
}
