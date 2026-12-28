use std::{
    collections::{hash_map::Entry, HashMap},
    net::Ipv4Addr,
    sync::{Arc, Mutex, MutexGuard},
};

use tokio::sync::{watch, Semaphore};
use tokio_util::sync::CancellationToken;

use crate::link::{identity::PeerId, message::Access, person::Person};

pub struct Guest {
    pub id: u32,
    pub person: Person,
    pub address: Ipv4Addr,
    access: watch::Sender<Access>,
    stop: CancellationToken,
    busy: Arc<Semaphore>,
}

#[derive(Clone)]
pub struct Ticket {
    pub guest: u32,
    pub access: watch::Receiver<Access>,
    pub stop: CancellationToken,
    pub busy: Arc<Semaphore>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GuestInfo {
    pub id: u32,
    pub name: String,
    pub avatar: u8,
    pub address: Ipv4Addr,
    pub access: Access,
}

#[derive(Default)]
pub struct GuestBook {
    guests: Mutex<HashMap<PeerId, Guest>>,
}

impl GuestBook {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(
        &self,
        peer: PeerId,
        id: u32,
        person: Person,
        address: Ipv4Addr,
        access: Access,
        stop: CancellationToken,
    ) -> bool {
        let mut guests = self.lock();
        let Entry::Vacant(entry) = guests.entry(peer) else {
            return false;
        };
        let (access, _) = watch::channel(access);
        entry.insert(Guest {
            id,
            person,
            address,
            access,
            stop,
            busy: Arc::new(Semaphore::new(1)),
        });
        true
    }

    pub fn remove(&self, peer: &PeerId) {
        let guest = self.lock().remove(peer);
        if let Some(guest) = guest {
            guest.stop.cancel();
        }
    }

    pub fn find(&self, peer: &PeerId) -> Option<Ticket> {
        let guests = self.lock();
        let guest = guests.get(peer)?;
        if guest.stop.is_cancelled() {
            return None;
        }
        Some(Ticket {
            guest: guest.id,
            access: guest.access.subscribe(),
            stop: guest.stop.clone(),
            busy: Arc::clone(&guest.busy),
        })
    }

    pub fn set_access(&self, id: u32, access: Access) -> bool {
        let sender = self.by_id(id, |guest| guest.access.clone());
        let Some(sender) = sender else {
            return false;
        };
        sender.send_replace(access);
        true
    }

    pub fn disconnect(&self, id: u32) -> bool {
        let stop = self.by_id(id, |guest| guest.stop.clone());
        let Some(stop) = stop else {
            return false;
        };
        // Keep the peer reserved until its control connection removes it.
        stop.cancel();
        true
    }

    pub fn list(&self) -> Vec<GuestInfo> {
        let mut guests: Vec<_> = self
            .lock()
            .values()
            .filter(|guest| !guest.stop.is_cancelled())
            .map(|guest| GuestInfo {
                id: guest.id,
                name: guest.person.name.clone(),
                avatar: guest.person.avatar,
                address: guest.address,
                access: *guest.access.borrow(),
            })
            .collect();
        guests.sort_unstable_by_key(|guest| guest.id);
        guests
    }

    fn by_id<T>(&self, id: u32, read: impl FnOnce(&Guest) -> T) -> Option<T> {
        self.lock()
            .values()
            .find(|guest| guest.id == id && !guest.stop.is_cancelled())
            .map(read)
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<PeerId, Guest>> {
        match self.guests.lock() {
            Ok(guests) => guests,
            Err(poisoned) => poisoned.into_inner(),
        }
    }
}
