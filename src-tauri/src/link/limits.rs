use std::time::Duration;

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// TLS, `Hello` and the code together.
    pub handshake: Duration,
    /// How long a request waits for the host.
    pub answer: Duration,
    pub ping: Duration,
    /// Without any message for this long, the other side counts as lost.
    pub lost: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            handshake: Duration::from_secs(10),
            answer: Duration::from_secs(60),
            ping: Duration::from_secs(3),
            lost: Duration::from_secs(10),
        }
    }
}
