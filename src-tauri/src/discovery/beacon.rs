use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};

const MAX_SIZE: usize = 512;
const VERSION: u16 = 1;
const ID_LEN: usize = 32;
const MAX_NAME: usize = 32;

/// A discovery beacon sent over UDP multicast.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Beacon {
    pub v: u16,
    pub id: String,
    pub name: String,
    pub avatar: u8,
    pub port: u16,
}

impl Beacon {
    /// Serialize the beacon to JSON bytes.
    pub fn encode(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("beacon serializes")
    }

    /// Parse and validate a beacon from raw packet bytes.
    pub fn decode(packet: &[u8]) -> Option<Self> {
        if packet.len() > MAX_SIZE {
            return None;
        }
        let beacon: Beacon = serde_json::from_slice(packet).ok()?;
        if beacon.v != VERSION {
            return None;
        }
        if !is_valid_id(&beacon.id) {
            return None;
        }
        if beacon.name.is_empty() || beacon.name.chars().count() > MAX_NAME {
            return None;
        }
        if beacon.port == 0 {
            return None;
        }
        Some(beacon)
    }
}

fn is_valid_id(id: &str) -> bool {
    id.len() == ID_LEN && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Generate a random 32-character lowercase hex session id from ring.
pub fn new_id() -> Option<String> {
    let rng = SystemRandom::new();
    let mut bytes = [0u8; 16];
    rng.fill(&mut bytes).ok()?;
    let mut id = String::with_capacity(32);
    for &b in &bytes {
        id.push(char::from_digit(u32::from(b >> 4), 16).unwrap());
        id.push(char::from_digit(u32::from(b & 0x0F), 16).unwrap());
    }
    Some(id)
}
