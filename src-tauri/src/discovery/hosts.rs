use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::time::Instant;

use crate::discovery::beacon::Beacon;
use crate::link::person::{clean_avatar, clean_name};

const MAX_HOSTS: usize = 50;

/// A host discovered on the network, keyed by id and sender address.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SeenHost {
    pub id: String,
    pub name: String,
    pub avatar: u8,
    pub address: SocketAddrV4,
}

/// Hosts seen through beacons, with their last-seen time.
pub struct HostList {
    hosts: HashMap<(String, Ipv4Addr), Entry>,
}

struct Entry {
    host: SeenHost,
    seen_at: Instant,
}

impl HostList {
    pub fn new() -> Self {
        Self {
            hosts: HashMap::new(),
        }
    }

    /// Record a beacon from `from` at `now`. Returns true when the list changed.
    pub fn seen(&mut self, packet: &[u8], from: Ipv4Addr, now: Instant) -> bool {
        let beacon = match Beacon::decode(packet) {
            Some(b) => b,
            None => return false,
        };
        let id = beacon.id.clone();
        let name = clean_name(&beacon.name);
        let avatar = clean_avatar(beacon.avatar);
        let address = SocketAddrV4::new(from, beacon.port);
        let host = SeenHost {
            id,
            name,
            avatar,
            address,
        };
        let key = (host.id.clone(), from);
        let changed = match self.hosts.get_mut(&key) {
            Some(entry) => {
                if entry.host.name != host.name
                    || entry.host.avatar != host.avatar
                    || entry.host.address != host.address
                {
                    entry.host = host;
                    entry.seen_at = now;
                    true
                } else {
                    entry.seen_at = now;
                    false
                }
            }
            None => {
                if self.hosts.len() >= MAX_HOSTS {
                    return false;
                }
                self.hosts.insert(key, Entry { host, seen_at: now });
                true
            }
        };
        changed
    }

    /// Remove hosts that have not been seen within 4 seconds. Returns true when the list changed.
    pub fn expire(&mut self, now: Instant) -> bool {
        let timeout = std::time::Duration::from_secs(4);
        let mut changed = false;
        self.hosts.retain(|_, entry| {
            let keep = now.duration_since(entry.seen_at) <= timeout;
            if !keep {
                changed = true;
            }
            keep
        });
        changed
    }

    /// All hosts sorted by name then address.
    pub fn hosts(&self) -> Vec<SeenHost> {
        let mut out: Vec<&SeenHost> = self.hosts.values().map(|e| &e.host).collect();
        out.sort_by(|a, b| {
            a.name
                .cmp(&b.name)
                .then_with(|| a.address.cmp(&b.address))
        });
        out.into_iter().cloned().collect()
    }
}
