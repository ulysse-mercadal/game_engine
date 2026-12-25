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
    /// `None` once another link has it.
    endpoint: Option<Box<dyn Endpoint>>,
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
    /// When the last one of each peer arrives. In a stream, none of the same peer overtakes it.
    last: BTreeMap<Peer, Duration>,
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
            endpoint: Some(endpoint),
            is_stream,
            effects: effects.collect(),
            random: Random::new(SEED),
            going: Lane::default(),
            coming: Lane::default(),
        }
    }

    /// Where the link is, as the transport writes it.
    pub fn address(&self) -> String {
        let endpoint = self.endpoint.as_ref();
        endpoint.map_or_else(String::new, |endpoint| endpoint.address())
    }

    /// Gives what the transport opened, without anyone, for another link to go on with it.
    /// Nothing goes through this one anymore.
    pub fn take_endpoint(&mut self) -> Option<Box<dyn Endpoint>> {
        let mut endpoint = self.endpoint.take()?;
        let known = std::mem::take(&mut self.coming.last).into_keys();
        known.for_each(|peer| endpoint.close(peer));
        Some(endpoint)
    }

    /// Forgets someone.
    ///
    /// # Arguments
    ///
    /// * `peer` - The other end.
    pub fn close(&mut self, peer: Peer) {
        self.going.last.remove(&peer);
        self.coming.last.remove(&peer);
        if let Some(endpoint) = &mut self.endpoint {
            endpoint.close(peer);
        }
    }

    /// Sends a packet at once and without the defects, for the last words.
    ///
    /// # Arguments
    ///
    /// * `peer` - The other end.
    /// * `packet` - The packet.
    pub fn send_now(&mut self, peer: Peer, packet: &[u8]) {
        if let Some(endpoint) = &mut self.endpoint {
            _ = endpoint.send(peer, packet);
        }
    }

    /// Prepares a packet, which leaves with [`Self::flush`] once its delay is over.
    ///
    /// # Arguments
    ///
    /// * `peer` - The other end.
    /// * `packet` - The packet.
    /// * `now` - Time since the game started.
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
        self.going.add(peer, event, &copies, self.is_stream);
    }

    /// Gives to the transport what had to wait until now. Returns who cannot be reached.
    ///
    /// # Arguments
    ///
    /// * `now` - Time since the game started.
    pub fn flush(&mut self, now: Duration) -> Vec<(Peer, NetworkError)> {
        let Some(endpoint) = &mut self.endpoint else {
            return Vec::new();
        };
        let mut unreachable = Vec::new();
        for event in self.going.take(now) {
            if let TransportEvent::Packet(peer, packet) = event {
                let sent = endpoint.send(peer, &packet);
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
    /// * `now` - Time since the game started.
    /// * `conditions` - The defects of the link.
    pub fn receive(&mut self, now: Duration, conditions: &LinkConditions) -> Vec<TransportEvent> {
        let endpoint = self.endpoint.as_mut();
        let events = endpoint.map_or_else(Vec::new, |endpoint| endpoint.receive());
        for event in events {
            let (peer, copies) = match &event {
                TransportEvent::Packet(peer, packet) => {
                    (*peer, self.fates(false, packet.len(), now, conditions))
                }
                TransportEvent::Closed(peer) => (*peer, vec![self.coming.after_last(*peer, now)]),
            };
            self.coming.add(peer, event, &copies, self.is_stream);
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
    /// * `now` - Time since the game started.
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
    /// * `peer` - Who it is about.
    /// * `event` - The event.
    /// * `times` - When each copy arrives.
    /// * `is_stream` - Whether a copy cannot arrive before those that were added earlier for the
    ///   same peer.
    fn add(&mut self, peer: Peer, event: TransportEvent, times: &[Duration], is_stream: bool) {
        for time in times {
            let last = self.after_last(peer, *time);
            self.last.insert(peer, last);
            let time = if is_stream { last } else { *time };
            self.waiting.insert((time, self.count), event.clone());
            self.count += 1;
        }
    }

    /// A time, or the one of the last event of a peer if it is later.
    ///
    /// # Arguments
    ///
    /// * `peer` - The peer.
    /// * `time` - The time.
    fn after_last(&self, peer: Peer, time: Duration) -> Duration {
        self.last.get(&peer).map_or(time, |last| time.max(*last))
    }

    /// Takes out what arrives until now, in the order of the times.
    ///
    /// # Arguments
    ///
    /// * `now` - Time since the game started.
    fn take(&mut self, now: Duration) -> Vec<TransportEvent> {
        let later = self.waiting.split_off(&(now + Duration::from_nanos(1), 0));
        let ready = std::mem::replace(&mut self.waiting, later);
        ready.into_values().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Adds a packet of a stream, which holds the time that it is given, in milliseconds.
    ///
    /// # Arguments
    ///
    /// * `lane` - Where it goes.
    /// * `peer` - The other end.
    /// * `time` - When it would arrive.
    fn add(lane: &mut Lane, peer: u64, time: u8) {
        let peer = Peer(peer);
        let arrival = Duration::from_millis(time.into());
        let event = TransportEvent::Packet(peer, vec![time]);
        lane.add(peer, event, &[arrival], true);
    }

    #[test]
    fn a_late_packet_of_a_stream_only_delays_those_of_its_peer() {
        let mut lane = Lane::default();
        add(&mut lane, 1, 200);
        add(&mut lane, 1, 10);
        add(&mut lane, 2, 20);
        let packet = |peer, time| TransportEvent::Packet(Peer(peer), vec![time]);
        assert_eq!(lane.take(Duration::from_millis(199)), [packet(2, 20)]);
        let late = lane.take(Duration::from_millis(200));
        assert_eq!(late, [packet(1, 200), packet(1, 10)]);
    }
}
