//! Makes messages arrive as the protocol asks, over a transport that may lose them.

use crate::packet::{Answer, Data, SentMessage};
use network_types::{NetworkError, Protocol};
use std::collections::{BTreeMap, VecDeque};
use std::time::Duration;

/// What was agreed with one other game.
pub struct Connection {
    /// The transport loses nothing and keeps the order.
    is_stream: bool,
    /// In bytes, for a packet.
    largest: usize,
    channels: Vec<Channel>,
    waiting: VecDeque<Waiting>,
    next_packet: u32,
    /// Those that may still be answered, oldest first.
    sent: VecDeque<SentPacket>,
    received: Option<Received>,
    /// Something arrived that the other end wants to know about.
    owes_answer: bool,
    last_sent: Option<Duration>,
    last_heard: Duration,
    /// When the other end last told about new packets.
    last_answer: Duration,
    /// Packets that arrived since the last answer.
    unanswered: u32,
    /// Something that had to arrive could not be sent.
    is_broken: bool,
    ping: Option<Duration>,
    /// Whether each of the latest packets arrived.
    arrivals: VecDeque<bool>,
}

/// The messages of one kind.
#[derive(Default)]
struct Channel {
    is_reliable: bool,
    is_ordered: bool,
    next_sent: u32,
    /// The first one that did not arrive yet.
    next_received: u32,
    /// Those that arrived before it. They are empty if they were already given.
    early: BTreeMap<u32, Vec<u8>>,
}

/// A message to send, or to send again.
struct Waiting {
    message: SentMessage,
    sent: Option<Duration>,
    /// How many times it left.
    tries: u32,
}

struct SentPacket {
    number: u32,
    time: Duration,
    /// The reliable messages inside, by kind and number.
    reliable: Vec<(usize, u32)>,
}

struct Received {
    last: u32,
    before: u64,
    time: Duration,
}

/// Even with nothing to say, for the other end to know that this one is there.
const LONGEST_SILENCE: Duration = Duration::from_millis(500);
/// Without news for that long, the other end is gone.
pub const TIMEOUT: Duration = Duration::from_secs(5);
/// Before a reliable message is sent again, while the ping is not known.
const FIRST_RETRY: Duration = Duration::from_millis(250);
const SHORTEST_RETRY: Duration = Duration::from_millis(50);
/// Each retry waits twice as long as the one before, up to this many times.
const LONGER_RETRIES: u32 = 3;
/// How much can leave at once, in bytes. Systems lose what comes faster than they read it.
const MOST_AT_ONCE: usize = 1 << 16;
/// How many reliable messages of a kind may be on their way. The others wait here.
const WINDOW: u32 = 1024;
/// Past that, the other end cannot follow.
const MOST_WAITING: usize = 1 << 14;
/// What an [`Answer`] tells about.
const ANSWERED: u32 = 64;
/// An answer leaves without waiting for the next tick after that many packets, before some of
/// them are too old for it.
const MOST_UNANSWERED: u32 = ANSWERED / 2;
/// Share of the latest measure in the ping.
const PING_WEIGHT: f64 = 0.125;
const MOST_ARRIVALS: usize = 200;
/// The token and the numbers of a packet and of an answer, then those of a message.
const PACKET_HEADER: usize = 34;
const MESSAGE_HEADER: usize = 15;

impl Connection {
    /// A connection that has just been made.
    ///
    /// # Arguments
    ///
    /// * `protocol` - The messages that can go through it.
    /// * `is_stream` - Whether the transport already sends again what is lost, and keeps the order.
    /// * `largest` - Size of the largest packet that the transport takes.
    /// * `now` - Time since the game started.
    pub fn new(protocol: &Protocol, is_stream: bool, largest: usize, now: Duration) -> Self {
        let channels = protocol.messages.iter().map(|message| Channel {
            is_reliable: message.is_reliable,
            is_ordered: message.is_ordered,
            ..Channel::default()
        });
        Self {
            is_stream,
            largest,
            channels: channels.collect(),
            waiting: VecDeque::new(),
            next_packet: 0,
            sent: VecDeque::new(),
            received: None,
            owes_answer: false,
            last_sent: None,
            last_heard: now,
            last_answer: now,
            unanswered: 0,
            is_broken: false,
            ping: None,
            arrivals: VecDeque::new(),
        }
    }

    /// How large the fields of a message can be together.
    ///
    /// # Arguments
    ///
    /// * `largest_packet` - Size of the largest packet that the transport takes.
    ///
    /// # Panics
    ///
    /// Panics in debug builds if `largest_packet` is smaller than the headers, which
    /// take 49 bytes.
    pub fn largest_message(largest_packet: usize) -> usize {
        largest_packet - PACKET_HEADER - MESSAGE_HEADER
    }

    /// Time for a packet to go and for its answer to come back. `None` before the first
    /// answer.
    pub fn ping(&self) -> Option<Duration> {
        self.ping
    }

    /// Share of the latest packets that did not arrive, from 0 to 1. `None` if the
    /// transport hides it, or if no packet has been judged yet.
    pub fn loss(&self) -> Option<f32> {
        if self.is_stream || self.arrivals.is_empty() {
            return None;
        }
        let lost = self.arrivals.iter().filter(|it| !**it).count();
        Some(lost as f32 / self.arrivals.len() as f32)
    }

    /// Whether the other end does not speak, does not listen, or cannot follow.
    ///
    /// # Arguments
    ///
    /// * `now` - Time since the game started.
    pub fn is_gone(&self, now: Duration) -> bool {
        let is_silent = now.saturating_sub(self.last_heard) > TIMEOUT;
        let is_deaf = now.saturating_sub(self.last_answer) > 2 * TIMEOUT;
        is_silent || is_deaf || self.is_broken
    }

    /// The other end gave a sign of life.
    ///
    /// # Arguments
    ///
    /// * `now` - Time since the game started.
    pub fn hear(&mut self, now: Duration) {
        self.last_heard = now;
    }

    /// Adds a message to those that leave with the next packets.
    ///
    /// # Arguments
    ///
    /// * `message` - Place of the message in the protocol.
    /// * `body` - Its content.
    ///
    /// # Errors
    ///
    /// Fails if too many messages are already waiting. If this one had to arrive, the
    /// connection is then broken, because the other end would never see the hole.
    ///
    /// # Panics
    ///
    /// Panics if there is no message at this place in the protocol.
    pub fn send(&mut self, message: usize, body: Vec<u8>) -> Result<(), NetworkError> {
        if self.waiting.len() >= MOST_WAITING {
            self.is_broken |= self.channels[message].is_reliable;
            return Err(NetworkError::new("messages come faster than they can go"));
        }
        let channel = &mut self.channels[message];
        let number = channel.next_sent;
        channel.next_sent += 1;
        self.waiting.push_back(Waiting {
            message: SentMessage {
                message,
                number,
                body,
            },
            sent: None,
            tries: 0,
        });
        Ok(())
    }

    /// An answer to send at once, if there are many packets to tell about.
    ///
    /// # Arguments
    ///
    /// * `now` - Time since the game started.
    pub fn urgent_answer(&mut self, now: Duration) -> Option<Data> {
        (self.unanswered >= MOST_UNANSWERED).then(|| self.packet(Vec::new(), now))
    }

    /// The packets to send now.
    ///
    /// # Arguments
    ///
    /// * `now` - Time since the game started.
    pub fn packets(&mut self, now: Duration) -> Vec<Data> {
        let mut packets = Vec::new();
        let mut messages = Vec::new();
        let mut size = PACKET_HEADER;
        for message in self.take_due(now) {
            let more = message.body.len() + MESSAGE_HEADER;
            if size + more > self.largest && !messages.is_empty() {
                packets.push(self.packet(std::mem::take(&mut messages), now));
                size = PACKET_HEADER;
            }
            size += more;
            messages.push(message);
        }
        let is_silent = |last| now.saturating_sub(last) >= LONGEST_SILENCE;
        let must_speak = self.owes_answer || self.last_sent.is_none_or(is_silent);
        if !messages.is_empty() || (packets.is_empty() && must_speak) {
            packets.push(self.packet(messages, now));
        }
        packets
    }

    /// Messages that never left, or that should have been answered by now. Some of the
    /// reliable ones have to wait, but not the others, which are only useful now. Those
    /// that are not reliable leave for good. On a stream, which loses nothing, all of
    /// them leave at once and for good.
    ///
    /// # Arguments
    ///
    /// * `now` - Time since the game started.
    fn take_due(&mut self, now: Duration) -> Vec<SentMessage> {
        let retry = self.ping.map_or(FIRST_RETRY, |ping| ping.mul_f64(1.5));
        let retry = retry.max(SHORTEST_RETRY);
        let mut firsts = BTreeMap::new();
        let mut due = Vec::new();
        let mut size = 0;
        for waiting in &mut self.waiting {
            let message = &waiting.message;
            let first = *firsts.entry(message.message).or_insert(message.number);
            let is_reliable = self.channels[message.message].is_reliable && !self.is_stream;
            let is_early = is_reliable && message.number - first >= WINDOW;
            let is_early = is_early || size > MOST_AT_ONCE && is_reliable;
            let retry = retry * 2_u32.pow(waiting.tries.saturating_sub(1).min(LONGER_RETRIES));
            let is_late = |sent| now.saturating_sub(sent) >= retry;
            if !is_early && waiting.sent.is_none_or(is_late) {
                waiting.sent = Some(now);
                waiting.tries += 1;
                size += message.body.len() + MESSAGE_HEADER;
                due.push(message.clone());
            }
        }
        let (channels, is_stream) = (&self.channels, self.is_stream);
        self.waiting.retain(|waiting| {
            let is_kept = channels[waiting.message.message].is_reliable && !is_stream;
            is_kept || waiting.sent.is_none()
        });
        due
    }

    /// Puts messages in a packet, with the answer to what arrived.
    ///
    /// # Arguments
    ///
    /// * `messages` - The messages, which may be none.
    /// * `now` - Time since the game started.
    fn packet(&mut self, messages: Vec<SentMessage>, now: Duration) -> Data {
        let number = self.next_packet;
        self.next_packet += 1;
        let reliable = messages.iter().filter(|it| {
            let channel = &self.channels[it.message];
            channel.is_reliable && !self.is_stream
        });
        self.sent.push_back(SentPacket {
            number,
            time: now,
            reliable: reliable.map(|it| (it.message, it.number)).collect(),
        });
        self.last_sent = Some(now);
        self.owes_answer = false;
        self.unanswered = 0;
        Data {
            number,
            answer: self.received.as_ref().map(|received| Answer {
                last: received.last,
                before: received.before,
                held: now.saturating_sub(received.time).as_millis() as u32,
            }),
            messages,
        }
    }

    /// Gives the messages that can be used now, as their kind and their content.
    ///
    /// # Arguments
    ///
    /// * `packet` - What arrived.
    /// * `now` - Time since the game started.
    ///
    /// # Errors
    ///
    /// Fails if the packet makes no sense. The connection cannot go on after that.
    pub fn receive(
        &mut self,
        packet: Data,
        now: Duration,
    ) -> Result<Vec<(usize, Vec<u8>)>, NetworkError> {
        self.last_heard = now;
        if let Some(answer) = packet.answer {
            self.read_answer(answer, now)?;
        }
        if !self.is_new(packet.number, now) {
            return Ok(Vec::new());
        }
        if !packet.messages.is_empty() {
            self.owes_answer = true;
            self.unanswered += 1;
        }
        let mut ready = Vec::new();
        for message in packet.messages {
            let channel = self.channels.get_mut(message.message);
            let channel = channel.ok_or_else(|| NetworkError::new("a message is unknown"))?;
            if self.is_stream {
                ready.push((message.message, message.body));
            } else {
                channel.receive(message, &mut ready)?;
            }
        }
        Ok(ready)
    }

    /// Remembers a packet. It is not new if it arrived twice, or too late to tell. The
    /// packets before the last one are kept as bits, which move when another one
    /// becomes the last.
    ///
    /// # Arguments
    ///
    /// * `number` - Number of the packet.
    /// * `now` - Time since the game started.
    fn is_new(&mut self, number: u32, now: Duration) -> bool {
        let Some(received) = &mut self.received else {
            self.received = Some(Received {
                last: number,
                before: 0,
                time: now,
            });
            return true;
        };
        if number > received.last {
            let gap = number - received.last;
            let moved = received.before.checked_shl(gap).unwrap_or(0);
            received.before = moved | 1_u64.checked_shl(gap - 1).unwrap_or(0);
            received.last = number;
            received.time = now;
            return true;
        }
        let age = received.last - number;
        if age == 0 || age > ANSWERED {
            return false;
        }
        let bit = 1_u64 << (age - 1);
        let is_new = received.before & bit == 0;
        received.before |= bit;
        is_new
    }

    /// Forgets what arrived at the other end, and measures the link.
    ///
    /// # Arguments
    ///
    /// * `answer` - What the other end tells about the packets that it got.
    /// * `now` - Time since the game started.
    fn read_answer(&mut self, answer: Answer, now: Duration) -> Result<(), NetworkError> {
        if answer.last >= self.next_packet {
            return Err(NetworkError::new("an answer comes before its packet"));
        }
        let mut unknown = VecDeque::new();
        for packet in std::mem::take(&mut self.sent) {
            let Some(age) = answer.last.checked_sub(packet.number) else {
                unknown.push_back(packet);
                continue;
            };
            let has_arrived = match age {
                0 => true,
                1..=ANSWERED => answer.before & (1_u64 << (age - 1)) != 0,
                _ => false,
            };
            if !has_arrived && age <= ANSWERED {
                unknown.push_back(packet);
                continue;
            }
            self.arrivals.push_back(has_arrived);
            if self.arrivals.len() > MOST_ARRIVALS {
                self.arrivals.pop_front();
            }
            if has_arrived {
                self.forget(&packet.reliable);
            }
            if age == 0 {
                self.last_answer = now;
                let held = Duration::from_millis(u64::from(answer.held));
                self.measure(now.saturating_sub(packet.time).saturating_sub(held));
            }
        }
        self.sent = unknown;
        Ok(())
    }

    /// These messages arrived.
    ///
    /// # Arguments
    ///
    /// * `reliable` - The messages, as their kind and their number.
    fn forget(&mut self, reliable: &[(usize, u32)]) {
        if !reliable.is_empty() {
            self.waiting
                .retain(|it| !reliable.contains(&(it.message.message, it.message.number)));
        }
    }

    /// Takes a new measure into account. The ping is an average, in which the latest
    /// measures count more.
    ///
    /// # Arguments
    ///
    /// * `ping` - The measure.
    fn measure(&mut self, ping: Duration) {
        self.ping = Some(self.ping.map_or(ping, |known| {
            known.mul_f64(1.0 - PING_WEIGHT) + ping.mul_f64(PING_WEIGHT)
        }));
    }
}

impl Channel {
    /// Adds the messages that can be used now. Those that are not reliable are never
    /// there twice, because packets that arrive twice were left out before.
    ///
    /// # Arguments
    ///
    /// * `message` - What arrived.
    /// * `ready` - Where to add the messages, as their kind and their content.
    fn receive(
        &mut self,
        message: SentMessage,
        ready: &mut Vec<(usize, Vec<u8>)>,
    ) -> Result<(), NetworkError> {
        let SentMessage {
            message: kind,
            number,
            body,
        } = message;
        if !self.is_reliable {
            if !self.is_ordered || number >= self.next_received {
                self.next_received = number.saturating_add(1);
                ready.push((kind, body));
            }
            return Ok(());
        }
        let is_known = number < self.next_received || self.early.contains_key(&number);
        if is_known {
            return Ok(());
        }
        if number - self.next_received >= WINDOW {
            return Err(NetworkError::new("a message comes too early"));
        }
        let body = match self.is_ordered {
            true => body,
            false => {
                ready.push((kind, body));
                Vec::new()
            }
        };
        self.early.insert(number, body);
        while let Some(body) = self.early.remove(&self.next_received) {
            self.next_received += 1;
            if self.is_ordered {
                ready.push((kind, body));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packet::Packet;
    use network_types::{Message, Random, Sender};

    const TICK: Duration = Duration::from_millis(20);
    const LARGEST: usize = 300;

    /// A protocol with one message.
    ///
    /// # Arguments
    ///
    /// * `is_reliable` - Whether the message always arrives.
    /// * `is_ordered` - Whether it arrives in order.
    fn protocol(is_reliable: bool, is_ordered: bool) -> Protocol {
        Protocol {
            messages: vec![Message {
                name: "test".to_owned(),
                sender: Sender::Any,
                is_reliable,
                is_ordered,
                fields: Vec::new(),
            }],
            ..Protocol::default()
        }
    }

    /// A copy of a packet that has not arrived yet.
    struct Copy {
        arrival: Duration,
        /// Place of the end that gets it.
        to: usize,
        bytes: Vec<u8>,
    }

    /// Sends a packet through a link that delays, loses and copies packets.
    ///
    /// # Arguments
    ///
    /// * `packet` - The packet.
    /// * `to` - Place of the end that gets it.
    /// * `now` - When it leaves.
    /// * `random` - Decides what the link does.
    fn copies(packet: Data, to: usize, now: Duration, random: &mut Random) -> Vec<Copy> {
        let bytes = Packet::Data(packet).write(0);
        assert!(bytes.len() <= LARGEST);
        let count = [0.7, 0.1].iter().filter(|it| random.draw() < **it).count();
        let copies = (0..count).map(|_| Copy {
            arrival: now + Duration::from_secs_f32(0.02 + random.draw() * 0.1),
            to,
            bytes: bytes.clone(),
        });
        copies.collect()
    }

    /// The numbers that an end can use once a packet arrives.
    ///
    /// # Arguments
    ///
    /// * `copy` - The packet.
    /// * `end` - The one that gets it.
    /// * `now` - When it arrives.
    fn numbers_of(copy: &Copy, end: &mut Connection, now: Duration) -> Vec<u32> {
        let Ok((_, Packet::Data(packet))) = Packet::read(&copy.bytes) else {
            panic!("it is not what was sent");
        };
        let messages = end.receive(packet, now).unwrap().into_iter();
        let numbers = messages.map(|(_, body)| u32::from_le_bytes(body.try_into().unwrap()));
        numbers.collect()
    }

    /// Sends 200 numbers through a link that delays, loses and copies packets. Gives those
    /// that arrive.
    ///
    /// # Arguments
    ///
    /// * `is_reliable` - Whether the numbers must all arrive.
    /// * `is_ordered` - Whether they must arrive in order.
    fn exchange(is_reliable: bool, is_ordered: bool) -> Vec<u32> {
        let protocol = protocol(is_reliable, is_ordered);
        let mut ends = [0, 1].map(|_| Connection::new(&protocol, false, LARGEST, Duration::ZERO));
        let mut random = Random::new(7);
        let mut on_the_way = Vec::new();
        let mut arrived = Vec::new();
        for tick in 0..600_u32 {
            let now = TICK * tick;
            if tick < 100 {
                for number in [tick * 2, tick * 2 + 1] {
                    ends[0].send(0, number.to_le_bytes().to_vec()).unwrap();
                }
            }
            for (from, end) in ends.iter_mut().enumerate() {
                for packet in end.packets(now) {
                    on_the_way.extend(copies(packet, 1 - from, now, &mut random));
                }
            }
            on_the_way.sort_by_key(|copy| copy.arrival);
            let later = on_the_way.split_off(on_the_way.partition_point(|it| it.arrival <= now));
            for copy in std::mem::replace(&mut on_the_way, later) {
                arrived.extend(numbers_of(&copy, &mut ends[copy.to], now));
            }
        }
        let loss = ends[0].loss().unwrap();
        assert!((0.1..0.5).contains(&loss), "{loss}");
        let ping = ends[0].ping().unwrap().as_millis();
        assert!((60..250).contains(&ping), "{ping}");
        assert!(ends[0].waiting.is_empty());
        arrived
    }

    /// Whether each number is larger than the one before.
    ///
    /// # Arguments
    ///
    /// * `numbers` - The numbers.
    fn is_sorted(numbers: &[u32]) -> bool {
        numbers.is_sorted_by(|a, b| a < b)
    }

    #[test]
    fn reliable_messages_all_arrive_once() {
        let in_order: Vec<u32> = (0..200).collect();
        assert_eq!(exchange(true, true), in_order);
        let mut arrived = exchange(true, false);
        assert!(!is_sorted(&arrived));
        arrived.sort_unstable();
        assert_eq!(arrived, in_order);
    }

    #[test]
    fn other_messages_can_be_lost_but_never_come_twice() {
        let ordered = exchange(false, true);
        assert!(is_sorted(&ordered));
        let mut arrived = exchange(false, false);
        assert!(!is_sorted(&arrived));
        assert!(ordered.len() < arrived.len() && arrived.len() < 200);
        arrived.sort_unstable();
        assert!(is_sorted(&arrived));
    }

    #[test]
    fn many_messages_do_not_fill_the_link_at_once() {
        let protocol = protocol(true, true);
        let mut ends = [0, 1].map(|_| Connection::new(&protocol, false, 1200, Duration::ZERO));
        for _ in 0..5000 {
            ends[0].send(0, vec![1; 10]).unwrap();
        }
        let mut arrived = 0;
        for tick in 0..30 {
            for from in [0, 1] {
                for packet in ends[from].packets(TICK * tick) {
                    let messages = ends[1 - from].receive(packet, TICK * tick).unwrap();
                    arrived += messages.len();
                }
            }
        }
        assert_eq!(arrived, 5000);
    }

    #[test]
    fn a_perfect_link_loses_nothing_even_when_it_is_full() {
        let protocol = protocol(true, true);
        let mut ends = [0, 1].map(|_| Connection::new(&protocol, false, 1200, Duration::ZERO));
        for _ in 0..1000 {
            ends[0].send(0, vec![1; 1100]).unwrap();
        }
        let (mut sent, mut arrived) = (0, 0);
        for tick in 0..40 {
            let now = TICK * tick;
            for packet in ends[0].packets(now) {
                sent += 1;
                arrived += ends[1].receive(packet, now).unwrap().len();
                if let Some(answer) = ends[1].urgent_answer(now) {
                    ends[0].receive(answer, now).unwrap();
                }
            }
            for packet in ends[1].packets(now) {
                ends[0].receive(packet, now).unwrap();
            }
        }
        assert_eq!(arrived, 1000);
        assert!(sent < 1050, "{sent}");
        assert_eq!(ends[0].loss(), Some(0.0));
    }

    /// The second one speaks, but never tells what it got.
    #[test]
    fn an_end_that_cannot_follow_is_gone() {
        let mut end = Connection::new(&protocol(true, true), false, LARGEST, Duration::ZERO);
        for _ in 0..MOST_WAITING {
            end.send(0, Vec::new()).unwrap();
        }
        assert!(!end.is_gone(Duration::ZERO));
        assert!(end.send(0, Vec::new()).is_err());
        assert!(end.is_gone(Duration::ZERO));
        let mut end = Connection::new(&protocol(true, true), false, LARGEST, Duration::ZERO);
        end.receive(Data::default(), TIMEOUT * 2).unwrap();
        assert!(end.is_gone(TIMEOUT * 2 + TICK));
    }

    #[test]
    fn a_silent_end_is_gone() {
        let mut end = Connection::new(&protocol(true, true), false, LARGEST, Duration::ZERO);
        assert!(!end.is_gone(TIMEOUT));
        assert!(end.is_gone(TIMEOUT + TICK));
        let packet = Data::default();
        end.receive(packet, TIMEOUT).unwrap();
        assert!(!end.is_gone(TIMEOUT * 2));
    }

    #[test]
    fn nonsense_is_refused() {
        let mut end = Connection::new(&protocol(true, true), false, LARGEST, Duration::ZERO);
        let message = |message, number| Data {
            messages: vec![SentMessage {
                message,
                number,
                body: Vec::new(),
            }],
            ..Data::default()
        };
        assert!(end.receive(message(9, 0), TICK).is_err());
        let mut far = message(0, u32::MAX);
        far.number = 1;
        assert!(end.receive(far, TICK).is_err());
        let answer = Answer {
            last: 100,
            before: 0,
            held: 0,
        };
        let answer = Data {
            answer: Some(answer),
            ..Data::default()
        };
        assert!(end.receive(answer, TICK).is_err());
    }
}
