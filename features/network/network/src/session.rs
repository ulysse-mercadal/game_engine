//! A game that talks with others, from its start to its end.

use crate::codec::Codec;
use crate::connection::{Connection, TIMEOUT};
use crate::host::{Host, Outgoing};
use crate::link::Link;
use crate::packet::{Data, Packet, Refusal};
use crate::script::Script;
use engine_api::ecs::{Value, World, catch_panic};
use engine_api::{Extensions, Launch};
use network_types::{
    Direction, LinkConditions, LinkState, LoggedMessage, Moment, NetworkError, NetworkProblem,
    NetworkStatus, Peer, PeerStatus, Side, Traffic, TransportEvent, Transports,
};
use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::time::Duration;

pub struct Session {
    side: Side,
    link: Link,
    is_stream: bool,
    largest_packet: usize,
    codec: Arc<Codec>,
    script: Script,
    /// Since the start.
    time: Duration,
    next_tick: Duration,
    others: BTreeMap<Peer, Other>,
    /// Of this game.
    player: Option<u32>,
    /// When a client last asked to join.
    asked: Option<Duration>,
    /// `on_start` was called.
    has_started: bool,
    conditions: LinkConditions,
    /// What happened during a step, for the status.
    messages: Vec<LoggedMessage>,
    problems: Vec<NetworkProblem>,
}

/// Someone who plays, or the server.
struct Other {
    player: Option<u32>,
    connection: Connection,
    sent: Meter,
    received: Meter,
}

/// Counts what goes through.
#[derive(Default)]
struct Meter {
    total: Traffic,
    latest: VecDeque<(Duration, usize)>,
}

/// How often a client asks to join, until it is answered.
const ASK_PERIOD: Duration = Duration::from_millis(250);
const MOST_PLAYERS: usize = 64;
/// More ticks than that in a frame would make the next one even later.
const MOST_TICKS: u32 = 8;

impl Meter {
    const PERIOD: Duration = Duration::from_secs(1);

    fn add(&mut self, now: Duration, size: usize) {
        self.total.packets += 1;
        self.total.bytes += size as u64;
        self.latest.push_back((now, size));
    }

    fn read(&mut self, now: Duration) -> Traffic {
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

impl Session {
    /// `name` is the path of the script.
    pub fn start(
        launch: &Launch,
        name: &str,
        text: &str,
        extensions: &Extensions,
    ) -> Result<Self, NetworkError> {
        let (script, protocol) = Script::load(name, text, extensions)?;
        let codec = Arc::new(Codec::new(protocol, extensions)?);
        let wanted = &codec.protocol.transport;
        let mut transports = extensions.get::<Transports>();
        let transport = transports.find(|it| it.call(|it| it.id() == wanted) == Some(true));
        let unknown = || NetworkError::new(format!("there is no transport `{wanted}`"));
        let transport = transport.ok_or_else(unknown)?;
        let opened = transport.call(|transport| {
            let (side, endpoint) = match launch {
                Launch::Host(address) => (Side::Server, transport.listen(address)?),
                Launch::Join(address) => (Side::Client, transport.connect(address)?),
                Launch::Alone => return Err(NetworkError::new("nobody else plays")),
            };
            let limits = (transport.is_stream(), transport.largest_packet());
            Ok((side, endpoint, limits))
        });
        let stopped = || Err(NetworkError::new("the plugin of the transport stopped"));
        let (side, endpoint, (is_stream, largest_packet)) = opened.unwrap_or_else(stopped)?;
        Ok(Self {
            side,
            link: Link::new(endpoint, is_stream, extensions),
            is_stream,
            largest_packet,
            codec,
            script,
            time: Duration::ZERO,
            next_tick: Duration::ZERO,
            others: BTreeMap::new(),
            player: None,
            asked: None,
            has_started: false,
            conditions: LinkConditions::default(),
            messages: Vec::new(),
            problems: Vec::new(),
        })
    }

    /// Runs one frame. After an error, the session is over.
    pub fn step(&mut self, world: &mut World, delta: Duration) -> Result<(), NetworkError> {
        self.time += delta;
        let conditions = world.resource::<LinkConditions>();
        self.conditions = conditions.map(|it| it.clone()).unwrap_or_default();
        let entities = Host::find_entities(world);
        // Functions of Lua can only keep what they own.
        self.script.enter(Host {
            world: std::mem::take(world),
            side: self.side,
            player: self.player,
            players: self.players(),
            time: self.time,
            delta,
            ping: None,
            codec: self.codec.clone(),
            largest_packet: self.largest_packet,
            outbox: Vec::new(),
            logs: Vec::new(),
            entities,
        });
        let result = catch_panic(|| self.run_frame(delta));
        if let Some(host) = self.script.leave() {
            *world = host.world;
        }
        if let Some(mut status) = world.resource_mut::<NetworkStatus>() {
            self.report(&mut status);
        }
        result.unwrap_or_else(|panic| Err(NetworkError::new(panic)))
    }

    fn players(&self) -> Vec<u32> {
        let players = self.others.values().filter_map(|other| other.player);
        let mut players: Vec<_> = players.collect();
        players.sort_unstable();
        players
    }

    fn is_ready(&self) -> bool {
        self.side == Side::Server || self.player.is_some()
    }

    fn run_frame(&mut self, delta: Duration) -> Result<(), NetworkError> {
        for event in self.link.receive(self.time, &self.conditions) {
            match event {
                TransportEvent::Packet(peer, bytes) => self.receive(peer, &bytes)?,
                TransportEvent::Closed(peer) => self.lose(peer, "the connection was closed")?,
            }
        }
        let now = self.time;
        let others = self.others.iter();
        let gone = others.filter(|(_, other)| other.connection.is_gone(now));
        let gone: Vec<_> = gone.map(|(peer, _)| *peer).collect();
        for peer in gone {
            self.lose(peer, "the server does not answer anymore")?;
        }
        if self.is_ready() {
            if !std::mem::replace(&mut self.has_started, true) {
                self.next_tick = self.time;
                self.run_script(Moment::Start, Some(self.side.name()), &[]);
            }
            self.run_script(Moment::Frame, Some(self.side.name()), &[]);
            self.run_ticks();
            self.script.host(|host| host.delta = delta);
        } else {
            self.ask()?;
        }
        for (peer, error) in self.link.flush(self.time) {
            self.lose(peer, &error.to_string())?;
        }
        Ok(())
    }

    fn run_ticks(&mut self) {
        let period = Duration::from_secs_f64(1.0 / self.codec.protocol.rate);
        self.script.host(|host| host.delta = period);
        for _ in 0..MOST_TICKS {
            if self.next_tick > self.time {
                return;
            }
            self.next_tick += period;
            self.run_script(Moment::Tick, Some(self.side.name()), &[]);
            self.send_packets();
        }
        self.next_tick = self.time + period;
    }

    /// Asks the server to join.
    fn ask(&mut self) -> Result<(), NetworkError> {
        if self.time > TIMEOUT {
            return Err(NetworkError::new("the server does not answer"));
        }
        let is_late = |asked| self.time.saturating_sub(asked) >= ASK_PERIOD;
        if self.asked.is_none_or(is_late) {
            self.asked = Some(self.time);
            self.send(Peer::SERVER, &Packet::Hello(self.codec.protocol.digest()));
        }
        Ok(())
    }

    fn send(&mut self, peer: Peer, packet: &Packet) {
        let bytes = packet.write();
        if let Some(other) = self.others.get_mut(&peer) {
            other.sent.add(self.time, bytes.len());
        }
        self.link.send(peer, bytes, self.time, &self.conditions);
    }

    fn send_packets(&mut self) {
        let mut packets = Vec::new();
        for (peer, other) in &mut self.others {
            let ready = other.connection.packets(self.time).into_iter();
            packets.extend(ready.map(|data| (*peer, Packet::Data(data))));
        }
        for (peer, packet) in packets {
            self.send(peer, &packet);
        }
    }

    /// Whatever comes, the server goes on.
    fn receive(&mut self, peer: Peer, bytes: &[u8]) -> Result<(), NetworkError> {
        if let Some(other) = self.others.get_mut(&peer) {
            other.received.add(self.time, bytes.len());
        }
        let is_known = self.others.contains_key(&peer);
        match (self.side, Packet::read(bytes)) {
            (Side::Server, Ok(Packet::Hello(digest))) => self.welcome(peer, digest),
            (Side::Client, Ok(Packet::Welcome(player))) if !is_known => {
                self.add(peer, None);
                self.player = Some(player);
                self.script.host(|host| host.player = Some(player));
            }
            (Side::Client, Ok(Packet::Refused(refusal))) if !is_known => {
                return Err(NetworkError::new(refusal.text()));
            }
            (_, Ok(Packet::Data(data))) if is_known => self.receive_data(peer, data)?,
            (_, Ok(Packet::Goodbye)) if is_known => self.lose(peer, "the server stopped")?,
            // Comes from another program.
            (Side::Server, _) if !is_known => self.link.close(peer),
            _ => {}
        }
        Ok(())
    }

    fn add(&mut self, peer: Peer, player: Option<u32>) {
        let protocol = &self.codec.protocol;
        let connection = Connection::new(protocol, self.is_stream, self.largest_packet, self.time);
        self.others.insert(
            peer,
            Other {
                player,
                connection,
                sent: Meter::default(),
                received: Meter::default(),
            },
        );
    }

    fn welcome(&mut self, peer: Peer, digest: u64) {
        // The answer may have been lost.
        if let Some(other) = self.others.get_mut(&peer) {
            other.connection.hear(self.time);
            if let Some(player) = other.player {
                self.send(peer, &Packet::Welcome(player));
            }
            return;
        }
        let refusal = if digest != self.codec.protocol.digest() {
            Some(Refusal::OtherProtocol)
        } else if self.others.len() >= MOST_PLAYERS {
            Some(Refusal::Full)
        } else {
            None
        };
        if let Some(refusal) = refusal {
            // It is not closed, for this to arrive. The client leaves by itself.
            return self.send(peer, &Packet::Refused(refusal));
        }
        let players = self.players();
        let free = (1..).find(|number| !players.contains(number));
        let player = free.unwrap_or(1);
        self.add(peer, Some(player));
        self.send(peer, &Packet::Welcome(player));
        self.update_players();
        self.run_script(Moment::Join, None, &[player.into()]);
    }

    fn update_players(&self) {
        let players = self.players();
        self.script.host(|host| host.players = players);
    }

    /// Someone is gone. For a client it is the server, and the game is over.
    fn lose(&mut self, peer: Peer, reason: &str) -> Result<(), NetworkError> {
        let other = self.others.remove(&peer);
        self.link.close(peer);
        if self.side == Side::Client {
            return Err(NetworkError::new(match self.player {
                Some(_) => reason,
                None => "nobody answers at this address",
            }));
        }
        self.update_players();
        if let Some(player) = other.and_then(|other| other.player) {
            self.run_script(Moment::Leave, None, &[player.into()]);
        }
        Ok(())
    }

    fn receive_data(&mut self, peer: Peer, data: Data) -> Result<(), NetworkError> {
        let Some(other) = self.others.get_mut(&peer) else {
            return Ok(());
        };
        let player = other.player;
        let messages = match other.connection.receive(data, self.time) {
            Ok(messages) => messages,
            Err(error) => {
                self.complain(error);
                return self.lose(peer, "the server sent something wrong");
            }
        };
        let codec = self.codec.clone();
        for (index, bytes) in messages {
            let message = &codec.protocol.messages[index];
            let sender = match self.side {
                Side::Server => Side::Client,
                Side::Client => Side::Server,
            };
            // The other end may be a program made to cheat.
            let is_allowed = message.sender.allows(sender);
            let values = is_allowed.then(|| codec.decode(index, &bytes));
            let refused = || NetworkError::new(format!("`{}` may not come here", message.name));
            match values.unwrap_or_else(|| Err(refused())) {
                Ok(values) => {
                    self.log(Direction::Received, player, index, &values, bytes);
                    let given = [values, player.into()];
                    self.run_script(Moment::Receive, Some(&message.name), &given);
                }
                Err(error) => self.complain(error),
            }
        }
        Ok(())
    }

    fn run_script(&mut self, moment: Moment, choice: Option<&str>, given: &[Value]) {
        let ping = self.others.values().next();
        let ping = ping.and_then(|other| other.connection.ping());
        let is_client = self.side == Side::Client;
        self.script
            .host(|host| host.ping = ping.filter(|_| is_client));
        for problem in self.script.run(moment, choice, given) {
            self.complain(problem);
        }
        let done = self.script.host(|host| {
            let logs = std::mem::take(&mut host.logs);
            (std::mem::take(&mut host.outbox), logs)
        });
        let (outbox, logs) = done.unwrap_or_default();
        self.problems
            .extend(logs.into_iter().map(|text| NetworkProblem {
                time: self.time,
                is_error: false,
                text,
            }));
        for message in outbox {
            self.post(message);
        }
    }

    /// Gives a message to the connections, which send it with the next packets.
    fn post(&mut self, message: Outgoing) {
        let mut errors = Vec::new();
        let mut players = Vec::new();
        for other in self.others.values_mut() {
            if message.player.is_none() || message.player == other.player {
                let sent = other.connection.send(message.message, message.body.clone());
                errors.extend(sent.err());
                players.push(other.player);
            }
        }
        for player in players {
            let Outgoing {
                message,
                values,
                body,
                ..
            } = &message;
            self.log(Direction::Sent, player, *message, values, body.clone());
        }
        errors.into_iter().for_each(|error| self.complain(error));
    }

    fn log(
        &mut self,
        direction: Direction,
        player: Option<u32>,
        message: usize,
        values: &Value,
        bytes: Vec<u8>,
    ) {
        self.messages.push(LoggedMessage {
            time: self.time,
            direction,
            side: self.side,
            player,
            name: self.codec.protocol.messages[message].name.clone(),
            values: values.clone(),
            bytes,
        });
    }

    fn complain(&mut self, error: NetworkError) {
        self.problems.push(NetworkProblem {
            time: self.time,
            is_error: true,
            text: error.to_string(),
        });
    }

    fn report(&mut self, status: &mut NetworkStatus) {
        status.state = match (self.side, self.player) {
            (Side::Server, _) => LinkState::Listening,
            (Side::Client, None) => LinkState::Connecting,
            (Side::Client, Some(_)) => LinkState::Connected,
        };
        if self.side == Side::Server {
            status.address = self.link.address();
        }
        status.player = self.player;
        if status.protocol.is_none() {
            status.protocol = Some(self.codec.protocol.clone());
        }
        let now = self.time;
        let peers = self.others.iter_mut().map(|(peer, other)| {
            let status = PeerStatus {
                player: other.player,
                ping: other.connection.ping(),
                loss: other.connection.loss(),
                sent: other.sent.read(now),
                received: other.received.read(now),
            };
            (*peer, status)
        });
        status.peers = peers.collect();
        for message in self.messages.drain(..) {
            status.log_message(message);
        }
        for problem in self.problems.drain(..) {
            status.log_problem(problem);
        }
    }
}

impl Drop for Session {
    /// The others know it at once, instead of waiting for nothing.
    fn drop(&mut self) {
        let goodbye = Packet::Goodbye.write();
        for peer in self.others.keys() {
            self.link.send_now(*peer, &goodbye);
        }
    }
}
