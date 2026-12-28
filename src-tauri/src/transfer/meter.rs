use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

const STEP: Duration = Duration::from_millis(200);
const WINDOW: Duration = Duration::from_secs(3);

/// Limits progress reports and measures the speed over the last seconds.
pub struct Meter {
    samples: VecDeque<(Instant, u64)>,
}

impl Meter {
    pub fn new(done: u64) -> Self {
        Self { samples: VecDeque::from([(Instant::now(), done)]) }
    }

    /// The speed in bytes per second, when a report is due.
    pub fn due(&mut self, done: u64) -> Option<u64> {
        let now = Instant::now();
        if self.samples.back().is_some_and(|(at, _)| now.duration_since(*at) < STEP) {
            return None;
        }
        self.samples.push_back((now, done));
        while self.samples.len() > 2 && now.duration_since(self.samples[0].0) > WINDOW {
            self.samples.pop_front();
        }
        let (since, before) = self.samples[0];
        let millis = now.duration_since(since).as_millis().max(1);
        Some((u128::from(done.saturating_sub(before)) * 1000 / millis) as u64)
    }
}
