//! What is between a game and its transport: the defects that the user wants to try.

use engine_api::{Extensions, SharedExtension};
use network_types::{
    Endpoint, Fate, LinkConditions, LinkEffect, LinkEffects, NetworkError, Peer, Random,
    TransportEvent,
};
use std::collections::BTreeMap;
use std::time::Duration;

/// An endpoint that gives and takes packets when the simulated network does.
pub struct Link {
    endpoint: Box<dyn Endpoint>,
    is_stream: bool,
    /// In the order in which they apply.
    effects: Vec<(&'static str, SharedExtension<dyn LinkEffect>)>,
    random: Random,
    going: Lane,
    coming: Lane,
}

/// One direction.
#[derive(Default)]
struct Lane {
    /// By time of arrival, then in the order in which they left.
    waiting: BTreeMap<(Duration, u64), TransportEvent>,
    count: u64,
    /// When the packets that wait for each other are gone.
    busy: Duration,
    /// When the last one arrives. In a stream, none overtakes it.
    last: Duration,
}

/// Any number does, as long as it is always the same.
const SEED: u64 = 42;

impl Link {
    /// A link whose defects are the effects of the plugins.
    ///
    /// # Arguments
    ///
    /// * `endpoint` - What the transport opened.
    /// * `is_stream` - Whether every packet arrives, in order.
    /// * `extensions` - Where the effects are.
    pub fn new(endpoint: Box<dyn Endpoint>, is_stream: bool, extensions: &Extensions) -> Self {
        let effects = extensions.get::<LinkEffects>().filter_map(|effect| {
            let (order, id) = effect.call(|it| (it.order(), it.id()))?;
            Some((order, id, effect.share()))
        });
        let mut effects: Vec<_> = effects.collect();
        effects.sort_by_key(|(order, id, _)| (*order, *id));
        let effects = effects.into_iter().map(|(_, id, effect)| (id, effect));
        Self {
            endpoint,
            is_stream,
            effects: effects.collect(),
            random: Random::new(SEED),
            going: Lane::default(),
            coming: Lane::default(),
        }
    }

    /// Where the link is, as the transport writes it.
    pub fn address(&self) -> String {
        self.endpoint.address()
    }

    /// Forgets someone.
    ///
    /// # Arguments
    ///
    /// * `peer` - The other end.
    pub fn close(&mut self, peer: Peer) {
        self.endpoint.close(peer);
    }

    /// Sends a packet at once and without the defects, for the last words.
    ///
    /// # Arguments
    ///
    /// * `peer` - The other end.
    /// * `packet` - The packet.
    pub fn send_now(&mut self, peer: Peer, packet: &[u8]) {
        _ = self.endpoint.send(peer, packet);
    }

    /// Prepares a packet, which leaves with [`Self::flush`] once its delay is over.
    ///
    /// # Arguments
    ///
    /// * `peer` - The other end.
    /// * `packet` - The packet.
    /// * `now` - Time since the start of the session.
    /// * `conditions` - The defects of the link.
    pub fn send(
        &mut self,
        peer: Peer,
        packet: Vec<u8>,
        now: Duration,
        conditions: &LinkConditions,
    ) {
        let copies = self.fates(true, packet.len(), now, conditions);
        let event = TransportEvent::Packet(peer, packet);
        self.going.add(event, &copies, self.is_stream);
    }

    /// Gives to the transport what had to wait until now. Returns who cannot be reached.
    ///
    /// # Arguments
    ///
    /// * `now` - Time since the start of the session.
    pub fn flush(&mut self, now: Duration) -> Vec<(Peer, NetworkError)> {
        let mut unreachable = Vec::new();
        for event in self.going.take(now) {
            if let TransportEvent::Packet(peer, packet) = event {
                let sent = self.endpoint.send(peer, &packet);
                unreachable.extend(sent.err().map(|error| (peer, error)));
            }
        }
        unreachable
    }

    /// What arrived, once its delay is over. The end of a link comes after everything
    /// that was sent before.
    ///
    /// # Arguments
    ///
    /// * `now` - Time since the start of the session.
    /// * `conditions` - The defects of the link.
    pub fn receive(&mut self, now: Duration, conditions: &LinkConditions) -> Vec<TransportEvent> {
        for event in self.endpoint.receive() {
            let copies = match &event {
                TransportEvent::Packet(_, packet) => {
                    self.fates(false, packet.len(), now, conditions)
                }
                TransportEvent::Closed(_) => vec![self.coming.last.max(now)],
            };
            self.coming.add(event, &copies, self.is_stream);
        }
        self.coming.take(now)
    }

    /// When each copy of a packet arrives. An effect that panics is stopped by the
    /// engine, and changes nothing more.
    ///
    /// # Arguments
    ///
    /// * `is_going` - Whether the packet leaves. If not, it comes.
    /// * `size` - Size of the packet, in bytes.
    /// * `now` - Time since the start of the session.
    /// * `conditions` - The defects of the link.
    fn fates(
        &mut self,
        is_going: bool,
        size: usize,
        now: Duration,
        conditions: &LinkConditions,
    ) -> Vec<Duration> {
        let lane = match is_going {
            true => &mut self.going,
            false => &mut self.coming,
        };
        let mut fate = Fate {
            copies: vec![Duration::ZERO],
            size,
            is_stream: self.is_stream,
            busy: lane.busy.saturating_sub(now),
        };
        for (id, effect) in &self.effects {
            let amount = conditions.amounts.get(*id).copied().unwrap_or(0.0);
            if amount > 0.0 {
                effect.call(|effect| effect.apply(amount, &mut fate, &mut self.random));
            }
        }
        lane.busy = now + fate.busy;
        fate.copies.iter().map(|delay| now + *delay).collect()
    }
}

impl Lane {
    /// Adds an event once for each copy.
    ///
    /// # Arguments
    ///
    /// * `event` - The event.
    /// * `times` - When each copy arrives.
    /// * `is_stream` - Whether a copy cannot arrive before those that were added earlier.
    fn add(&mut self, event: TransportEvent, times: &[Duration], is_stream: bool) {
        for time in times {
            let time = match is_stream {
                true => self.last.max(*time),
                false => *time,
            };
            self.last = self.last.max(time);
            self.waiting.insert((time, self.count), event.clone());
            self.count += 1;
        }
    }

    /// Takes out what arrives until now, in the order of the times.
    ///
    /// # Arguments
    ///
    /// * `now` - Time since the start of the session.
    fn take(&mut self, now: Duration) -> Vec<TransportEvent> {
        let later = self.waiting.split_off(&(now + Duration::from_nanos(1), 0));
        let ready = std::mem::replace(&mut self.waiting, later);
        ready.into_values().collect()
    }
}
