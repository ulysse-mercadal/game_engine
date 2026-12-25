//! How much goes through a session.

use network_types::Traffic;
use std::collections::VecDeque;
use std::time::Duration;

/// Counts what goes through.
#[derive(Default)]
pub(super) struct Meter {
    total: Traffic,
    latest: VecDeque<(Duration, usize)>,
}

impl Meter {
    pub(super) const PERIOD: Duration = Duration::from_secs(1);

    /// Counts a packet.
    ///
    /// # Arguments
    ///
    /// * `now` - Time since the game started.
    /// * `size` - Its size, in bytes.
    pub(super) fn add(&mut self, now: Duration, size: usize) {
        self.total.packets += 1;
        self.total.bytes += size as u64;
        self.latest.push_back((now, size));
    }

    /// What went through until now, and how much for each second.
    ///
    /// # Arguments
    ///
    /// * `now` - Time since the game started.
    pub(super) fn read(&mut self, now: Duration) -> Traffic {
        let is_old = |time: Duration| now.saturating_sub(time) > Self::PERIOD;
        while self.latest.front().is_some_and(|(time, _)| is_old(*time)) {
            self.latest.pop_front();
        }
        let bytes: usize = self.latest.iter().map(|(_, size)| size).sum();
        Traffic {
            rate: bytes as f32 / Self::PERIOD.as_secs_f32(),
            ..self.total
        }
    }
}
