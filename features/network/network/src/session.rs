//! A game that talks with others, from its start to its end.

mod door;
mod meter;
mod players;
mod restart;

use self::door::Door;
use self::meter::Meter;
use crate::codec::Codec;
use crate::connection::Connection;
use crate::host::{Host, Outgoing};
use crate::link::Link;
use crate::packet::{Data, Packet, Refusal};
use crate::script::Script;
use crate::watch::Watch;
use engine_api::ecs::{Value, World, catch_panic};
use engine_api::{Extensions, Launch};
use network_types::{
    Direction, LinkConditions, LinkState, LoggedMessage, Moment, NetworkError, NetworkProblem,
    NetworkStatus, Peer, PeerStatus, Side, TransportEvent,
};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

pub struct Session {
    launch: Launch,
    side: Side,
    watch: Watch,
    link: Link,
    is_stream: bool,
    largest_packet: usize,
    codec: Arc<Codec>,
    script: Script,
    /// Since the start.
    time: Duration,
    next_tick: Duration,
    others: BTreeMap<Peer, Other>,
    /// Those who do not play yet, for a server.
    strangers: BTreeMap<Peer, Stranger>,
    /// Of this game.
    player: Option<u32>,
    /// The one that this game asks to be, or 0.
    wanted: u32,
    /// The one that the server gave to this client, or 0. See [`Packet`].
    token: u64,
    /// Since when a client tries to join.
    joining_since: Duration,
    /// It was connected before, with another version of the script.
    is_rejoining: bool,
    /// Why the server refused, if it may still change its mind.
    refusal: Option<Refusal>,
    /// When to start again, with the script that is now on the disk.
    restart: Option<Duration>,
    /// Where the next session listens, if it is not with the same transport.
    next_door: Option<Door>,
    /// The script on the disk has other messages. A client uses it once the server does.
    has_other_protocol: bool,
    /// When a client last asked to join.
    asked: Option<Duration>,
    /// `on_start` was called.
    has_started: bool,
    conditions: LinkConditions,
    /// What happened during a step, for the status.
    messages: Vec<LoggedMessage>,
    problems: Vec<NetworkProblem>,
}

/// How a session starts.
pub struct Opening {
    launch: Launch,
    /// Goes on from one session to the next one.
    time: Duration,
    joining_since: Option<Duration>,
    /// What is already open. The one of the transport of the script is used.
    doors: Vec<Door>,
    /// The player to be, or 0 for any.
    wanted: u32,
}

impl Opening {
    /// The first session of a game.
    ///
    /// # Arguments
    ///
    /// * `launch` - How the game is played.
    /// * `wanted` - The number that the player would like, or 0.
    pub fn new(launch: Launch, wanted: u32) -> Self {
        Self {
            wanted,
            launch,
            time: Duration::ZERO,
            joining_since: None,
            doors: Vec::new(),
        }
    }
}

struct Stranger {
    since: Duration,
    token: u64,
}

/// Someone who plays, or the server.
struct Other {
    player: Option<u32>,
    token: u64,
    /// How many messages came since this time.
    messages: (Duration, usize),
    connection: Connection,
    sent: Meter,
    received: Meter,
}

/// How many messages a client may send in a second. It must not be able to stop the server.
const MOST_MESSAGES: usize = 10_000;
/// More ticks than that in a frame would make the next one even later.
const MOST_TICKS: u32 = 8;
/// How long a client waits before it comes back. The server must listen again: some systems take
/// long to tell that nobody does.
const RETURN_TIME: Duration = Duration::from_millis(200);

impl Other {
    /// Counts messages, and returns how many came during this second.
    ///
    /// # Arguments
    ///
    /// * `now` - Time since the game started.
    /// * `more` - How many just came.
    fn count_messages(&mut self, now: Duration, more: usize) -> usize {
        let (since, count) = &mut self.messages;
        if now.saturating_sub(*since) > Meter::PERIOD {
            (*since, *count) = (now, 0);
        }
        *count += more;
        *count
    }
}

impl Session {
    /// Reads the script, and opens the transport that it asks for.
    ///
    /// # Arguments
    ///
    /// * `opening` - How to start.
    /// * `watch` - Follows the file of the script.
    /// * `text` - What is in the script.
    /// * `extensions` - Where the plugins are.
    ///
    /// # Errors
    ///
    /// Fails if the script is wrong, or if the transport cannot open.
    pub fn start(
        opening: Opening,
        watch: Watch,
        text: &str,
        extensions: &Extensions,
    ) -> Result<Self, NetworkError> {
        let Opening {
            launch,
            time,
            joining_since,
            doors,
            wanted,
        } = opening;
        let (script, protocol) = Script::load(&watch.path, text, extensions)?;
        let codec = Arc::new(Codec::new(protocol, extensions)?);
        let transport = &codec.protocol.transport;
        let mut doors = doors.into_iter();
        let door = match doors.find(|door| door.transport == *transport) {
            Some(door) => door,
            None => Door::open(&launch, transport, extensions)?,
        };
        let side = match launch {
            Launch::Join(_) => Side::Client,
            _ => Side::Server,
        };
        Ok(Self {
            launch,
            side,
            watch,
            is_stream: door.is_stream,
            largest_packet: door.largest_packet,
            link: Link::new(door.endpoint, door.is_stream, extensions),
            codec,
            script,
            time,
            next_tick: time,
            others: BTreeMap::new(),
            strangers: BTreeMap::new(),
            player: None,
            wanted,
            token: 0,
            joining_since: joining_since.unwrap_or(time),
            is_rejoining: joining_since.is_some(),
            refusal: None,
            restart: None,
            next_door: None,
            has_other_protocol: false,
            asked: None,
            has_started: false,
            conditions: LinkConditions::default(),
            messages: Vec::new(),
            problems: Vec::new(),
        })
    }

    /// What is in the script, if it changed. `None` too if it cannot be read, which is
    /// remembered as a problem.
    pub fn changed_script(&mut self) -> Option<String> {
        match self.watch.read(self.time)? {
            Ok(text) => Some(text),
            Err(error) => {
                self.complain(error);
                None
            }
        }
    }

    /// Runs one frame. After an error, the session is over. The script holds the world
    /// meanwhile, because functions of Lua can only keep what they own.
    ///
    /// # Arguments
    ///
    /// * `world` - The world of the game.
    /// * `delta` - Time since the last frame.
    ///
    /// # Errors
    ///
    /// Fails if something panicked. For a client, also if the server stopped, refused
    /// the player, does not answer, sent something wrong or cannot follow, or if the
    /// connection was closed.
    pub fn step(&mut self, world: &mut World, delta: Duration) -> Result<(), NetworkError> {
        self.time += delta;
        let conditions = world.resource::<LinkConditions>();
        self.conditions = conditions.map(|it| it.clone()).unwrap_or_default();
        let entities = Host::find_entities(world);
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

    fn is_ready(&self) -> bool {
        self.side == Side::Server || self.player.is_some()
    }

    /// Reads what arrived, runs the script, then sends what it asked for.
    ///
    /// # Arguments
    ///
    /// * `delta` - Time since the last frame.
    fn run_frame(&mut self, delta: Duration) -> Result<(), NetworkError> {
        let events = self.link.receive(self.time, &self.conditions);
        if self.restart.is_some() {
            self.announce_restart();
            return Ok(());
        }
        self.start_script_if_ready();
        for event in events {
            if self.restart.is_some() {
                return Ok(());
            }
            match event {
                TransportEvent::Packet(peer, bytes) => self.receive(peer, &bytes)?,
                TransportEvent::Closed(peer) => self.lose(peer, "the connection was closed")?,
            }
            self.start_script_if_ready();
        }
        let now = self.time;
        let others = self.others.iter();
        let gone = others.filter(|(_, other)| other.connection.is_gone(now));
        let gone: Vec<_> = gone.map(|(peer, _)| *peer).collect();
        for peer in gone {
            self.lose(peer, "the server does not answer anymore")?;
        }
        self.forget_strangers();
        if self.is_ready() {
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

    /// Tells the script that the game starts, once, before anything else happens. A new version
    /// of the script does not know who is there.
    fn start_script_if_ready(&mut self) {
        if !self.is_ready() || std::mem::replace(&mut self.has_started, true) {
            return;
        }
        self.next_tick = self.time;
        self.run_script(Moment::Start, Some(self.side.name()), &[]);
        if self.side == Side::Server {
            for player in self.players() {
                self.run_script(Moment::Join, None, &[player.into()]);
            }
        }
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

    /// Sends a packet, with the token of the link.
    ///
    /// # Arguments
    ///
    /// * `peer` - The other end.
    /// * `packet` - The packet.
    fn send(&mut self, peer: Peer, packet: &Packet) {
        let stranger = self.strangers.get(&peer);
        let mut token = stranger.map_or(self.token, |stranger| stranger.token);
        if let Some(other) = self.others.get(&peer) {
            token = other.token;
        }
        let bytes = packet.write(token);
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

    /// Reads what arrived. Whatever comes, the server goes on. What has the token of
    /// someone else is ignored, and the link of another program is closed.
    ///
    /// A client gets more time once the server gives it a token. A refusal is not the
    /// end for one that comes back, because the server may not have the new script yet.
    ///
    /// # Arguments
    ///
    /// * `peer` - The other end.
    /// * `bytes` - What arrived.
    fn receive(&mut self, peer: Peer, bytes: &[u8]) -> Result<(), NetworkError> {
        if let Some(other) = self.others.get_mut(&peer) {
            other.received.add(self.time, bytes.len());
        }
        let known = self.others.get(&peer).map(|other| other.token);
        let (token, packet) = match Packet::read(bytes) {
            Ok((token, packet)) => (token, Some(packet)),
            Err(_) => (0, None),
        };
        if known.is_some_and(|known| known != token) {
            return Ok(());
        }
        let is_known = known.is_some();
        let is_mine = token != 0 && token == self.token;
        match (self.side, packet) {
            (Side::Server, Some(Packet::Hello(hello))) => self.answer_hello(peer, token, hello),
            (Side::Client, Some(Packet::Token)) if !is_known => {
                if self.token == 0 {
                    self.joining_since = self.time;
                }
                self.token = token;
                self.say_hello();
            }
            (Side::Client, Some(Packet::Welcome(player))) if !is_known && is_mine => {
                self.add(peer, None, token);
                self.player = Some(player);
                self.script.host(|host| host.player = Some(player));
            }
            (Side::Client, Some(Packet::Refused(refusal))) if !is_known && is_mine => {
                if !self.is_rejoining {
                    return Err(NetworkError::new(refusal.text()));
                }
                self.refusal = Some(refusal);
            }
            (Side::Client, Some(Packet::Restart)) if is_known => {
                self.restart = Some(self.time + RETURN_TIME);
            }
            (_, Some(Packet::Data(data))) if is_known => self.receive_data(peer, data)?,
            (_, Some(Packet::Goodbye)) if is_known => self.lose(peer, "the server stopped")?,
            (Side::Server, _) if !is_known => {
                self.strangers.remove(&peer);
                self.link.close(peer);
            }
            _ => {}
        }
        Ok(())
    }

    /// Gives the messages of someone to the script. They are checked first, because the
    /// other end may be a program made to cheat.
    ///
    /// # Arguments
    ///
    /// * `peer` - The other end.
    /// * `data` - What arrived.
    fn receive_data(&mut self, peer: Peer, data: Data) -> Result<(), NetworkError> {
        let Some(other) = self.others.get_mut(&peer) else {
            return Ok(());
        };
        let player = other.player;
        let received = other.connection.receive(data, self.time);
        let answer = other.connection.urgent_answer(self.time);
        let count = received.as_ref().map_or(0, Vec::len);
        if self.side == Side::Server && other.count_messages(self.time, count) > MOST_MESSAGES {
            let text = format!("player {} sends too much", player.unwrap_or(0));
            self.complain(NetworkError::new(text));
            return self.lose(peer, "");
        }
        if let Some(answer) = answer {
            self.send(peer, &Packet::Data(answer));
        }
        let messages = match received {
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

    /// Calls what the script gave for a moment, then does what it asked for.
    ///
    /// # Arguments
    ///
    /// * `moment` - When it happens.
    /// * `choice` - The side or the message that the functions were declared for, if the moment has one.
    /// * `given` - What to give to the functions.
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
    ///
    /// # Arguments
    ///
    /// * `message` - The message, and who it is for.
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

    /// Remembers a message, for the editor.
    ///
    /// # Arguments
    ///
    /// * `direction` - Whether it comes or goes.
    /// * `player` - The one at the other end, for the server.
    /// * `message` - Place of the message in the protocol.
    /// * `values` - Its content.
    /// * `bytes` - Its content, as it goes on the network.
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

    /// Remembers a problem, for the editor.
    ///
    /// # Arguments
    ///
    /// * `error` - What went wrong.
    fn complain(&mut self, error: NetworkError) {
        self.problems.push(NetworkProblem {
            time: self.time,
            is_error: true,
            text: error.to_string(),
        });
    }

    /// Tells how the session goes. What the script says and what goes wrong are also printed,
    /// because only the editor shows the status. An error that is still in the status is not
    /// printed again.
    ///
    /// # Arguments
    ///
    /// * `status` - Where to write it.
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
        if status.protocol.as_ref() != Some(&self.codec.protocol) {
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
            let is_known = |it: &NetworkProblem| it.is_error && it.text == problem.text;
            if !problem.is_error || !status.problems.iter().any(is_known) {
                eprintln!("network: {}", problem.text);
            }
            status.log_problem(problem);
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.say_goodbye();
    }
}
