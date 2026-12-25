//! Defects of a connection, to try a game as if players were far away.

use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use network_types::{Fate, LinkEffect, LinkEffects, Random};
use std::time::Duration;

#[derive(Default)]
struct EffectsPlugin;

export_plugin!(EffectsPlugin);

impl LogicPlugin for EffectsPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("network_effects", env!("CARGO_PKG_VERSION")).depends_on("network")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.provide::<LinkEffects>(Box::new(Delay));
        registrar.provide::<LinkEffects>(Box::new(Jitter));
        registrar.provide::<LinkEffects>(Box::new(Loss));
        registrar.provide::<LinkEffects>(Box::new(Duplication));
        registrar.provide::<LinkEffects>(Box::new(Bandwidth));
    }
}

/// How long a transport waits for an answer before it sends again, twice as long each time.
/// It is the smallest one of Linux.
const RETRY: Duration = Duration::from_millis(200);
/// The connection is as good as dead after that.
const MOST_RETRIES: u32 = 6;
/// What a router keeps when packets come faster than they can go. The others are lost.
const LONGEST_QUEUE: Duration = Duration::from_millis(500);

/// A duration. A negative one is 0.
///
/// # Arguments
///
/// * `amount` - Its number of milliseconds.
fn milliseconds(amount: f32) -> Duration {
    Duration::from_secs_f64(f64::from(amount.max(0.0)) / 1000.0)
}

/// The same time for every packet, in milliseconds and one way.
struct Delay;

impl LinkEffect for Delay {
    fn id(&self) -> &'static str {
        "delay"
    }

    fn order(&self) -> i32 {
        0
    }

    fn largest(&self) -> f32 {
        1000.0
    }

    fn apply(&self, amount: f32, fate: &mut Fate, _: &mut Random) {
        for copy in &mut fate.copies {
            *copy += milliseconds(amount);
        }
    }
}

/// Another time for each packet, up to this many milliseconds. Some then overtake others.
struct Jitter;

impl LinkEffect for Jitter {
    fn id(&self) -> &'static str {
        "jitter"
    }

    fn order(&self) -> i32 {
        10
    }

    fn largest(&self) -> f32 {
        500.0
    }

    fn apply(&self, amount: f32, fate: &mut Fate, random: &mut Random) {
        for copy in &mut fate.copies {
            *copy += milliseconds(amount * random.draw());
        }
    }
}

/// Packets that never arrive, in percent.
struct Loss;

impl LinkEffect for Loss {
    fn id(&self) -> &'static str {
        "loss"
    }

    fn order(&self) -> i32 {
        20
    }

    fn largest(&self) -> f32 {
        100.0
    }

    fn apply(&self, amount: f32, fate: &mut Fate, random: &mut Random) {
        let mut is_lost = || random.draw() * 100.0 < amount;
        if !fate.is_stream {
            return fate.copies.retain(|_| !is_lost());
        }
        for copy in &mut fate.copies {
            let retries = (0..MOST_RETRIES).take_while(|_| is_lost());
            *copy += retries
                .map(|retry| RETRY * 2_u32.pow(retry))
                .sum::<Duration>();
        }
    }
}

/// Packets that arrive twice, in percent.
struct Duplication;

impl LinkEffect for Duplication {
    fn id(&self) -> &'static str {
        "duplication"
    }

    fn order(&self) -> i32 {
        30
    }

    fn largest(&self) -> f32 {
        100.0
    }

    /// A stream only gives each packet once, so nothing happens there.
    fn apply(&self, amount: f32, fate: &mut Fate, random: &mut Random) {
        if !fate.is_stream && random.draw() * 100.0 < amount {
            fate.copies.extend_from_within(..);
        }
    }
}

/// The most that goes through, in kilobits per second.
struct Bandwidth;

impl LinkEffect for Bandwidth {
    fn id(&self) -> &'static str {
        "bandwidth"
    }

    fn order(&self) -> i32 {
        40
    }

    fn largest(&self) -> f32 {
        10_000.0
    }

    /// One thousand bits per second is one bit per millisecond.
    fn apply(&self, amount: f32, fate: &mut Fate, _: &mut Random) {
        if fate.busy > LONGEST_QUEUE && !fate.is_stream {
            return fate.copies.clear();
        }
        fate.busy += milliseconds(fate.size as f32 * 8.0 / amount.max(1.0));
        for copy in &mut fate.copies {
            *copy += fate.busy;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A packet of 1000 bytes that would arrive at once.
    ///
    /// # Arguments
    ///
    /// * `is_stream` - Whether the transport sends again what is lost.
    fn fate(is_stream: bool) -> Fate {
        Fate {
            copies: vec![Duration::ZERO],
            size: 1000,
            is_stream,
            busy: Duration::ZERO,
        }
    }

    #[test]
    fn a_share_of_the_packets_is_lost() {
        let mut random = Random::new(1);
        let mut count = |amount| {
            let lost = (0..1000).filter(|_| {
                let mut fate = fate(false);
                Loss.apply(amount, &mut fate, &mut random);
                fate.copies.is_empty()
            });
            lost.count()
        };
        assert!((250..350).contains(&count(30.0)));
        assert_eq!(count(100.0), 1000);
    }

    /// It sends again after 200 ms, then after 400, up to 6 times.
    #[test]
    fn a_stream_is_late_instead_of_losing() {
        let mut random = Random::new(1);
        let mut late = fate(true);
        Loss.apply(100.0, &mut late, &mut random);
        assert_eq!(late.copies, [RETRY * 63]);
        let mut fate = fate(true);
        Duplication.apply(100.0, &mut fate, &mut random);
        assert_eq!(fate.copies.len(), 1);
    }

    #[test]
    fn packets_wait_for_each_other_on_a_slow_link() {
        let mut random = Random::new(1);
        let mut first = fate(false);
        Bandwidth.apply(100.0, &mut first, &mut random);
        assert_eq!(first.copies, [Duration::from_millis(80)]);
        let mut second = fate(false);
        second.busy = first.busy;
        Bandwidth.apply(100.0, &mut second, &mut random);
        assert_eq!(second.copies, [Duration::from_millis(160)]);
        let mut last = fate(false);
        last.busy = Duration::from_secs(1);
        Bandwidth.apply(100.0, &mut last, &mut random);
        assert!(last.copies.is_empty());
    }
}
