use std::{
    collections::{HashMap, VecDeque},
    net::IpAddr,
    time::{Duration, Instant},
};

use crate::link::message::Refusal;

const REQUEST_LIMIT: usize = 8;
const WAIT_LIMIT: usize = 1000;
const WAIT_TIME: Duration = Duration::from_secs(30);

#[derive(Default)]
pub struct RequestBook {
    pending: HashMap<u32, IpAddr>,
    waits: VecDeque<(IpAddr, Instant)>,
    last_id: u32,
}

impl RequestBook {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn open(&mut self, from: IpAddr, now: Instant) -> Result<u32, Refusal> {
        self.prune_waits(now);
        if let Some((_, since)) = self.waits.iter().find(|(address, _)| *address == from) {
            let left = WAIT_TIME.saturating_sub(now.saturating_duration_since(*since));
            let seconds = left.as_secs() + u64::from(left.subsec_nanos() != 0);
            return Err(Refusal::Wait {
                seconds: seconds.max(1),
            });
        }
        if self.pending.len() >= REQUEST_LIMIT || self.pending.values().any(|ip| *ip == from) {
            return Err(Refusal::Busy);
        }

        let id = self.last_id.checked_add(1).ok_or(Refusal::Busy)?;
        self.pending.insert(id, from);
        self.last_id = id;
        Ok(id)
    }

    pub fn close(&mut self, id: u32, wait: bool, now: Instant) {
        self.prune_waits(now);
        let Some(from) = self.pending.remove(&id) else {
            return;
        };
        if wait {
            let index = self.waits.partition_point(|&(_, since)| since <= now);
            self.waits.insert(index, (from, now));
            if self.waits.len() > WAIT_LIMIT {
                self.waits.pop_front();
            }
        }
    }

    fn prune_waits(&mut self, now: Instant) {
        while self
            .waits
            .front()
            .is_some_and(|&(_, since)| now.saturating_duration_since(since) >= WAIT_TIME)
        {
            self.waits.pop_front();
        }
    }
}
