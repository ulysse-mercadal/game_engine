//! A game that talks with others, from its start to its end.

use crate::codec::Codec;
use crate::connection::{Connection, TIMEOUT};
use crate::host::{Host, Outgoing};
use crate::link::Link;
use crate::packet::{Data, Hello, Packet, Refusal};
use crate::script::Script;
use crate::watch::Watch;
use engine_api::ecs::{Value, World, catch_panic};
use engine_api::{Extension, Extensions, Launch};
use network_types::{
    Direction, Endpoint, LinkConditions, LinkState, LoggedMessage, Moment, NetworkError,
    NetworkProblem, NetworkStatus, Peer, PeerStatus, Side, Traffic, Transport, TransportEvent,
    Transports,
};
use std::collections::{BTreeMap, VecDeque};
use std::hash::{BuildHasher, Hasher, RandomState};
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

/// A way to talk with others that is open.
struct Door {
    /// The id of its transport.
    transport: String,
    endpoint: Box<dyn Endpoint>,
    is_stream: bool,
    largest_packet: usize,
}

impl Door {
    /// Opens a transport, to wait for others or to join them.
    ///
    /// # Arguments
    ///
    /// * `launch` - How the game is played.
    /// * `wanted` - Name of the transport.
    /// * `extensions` - Where the plugins are.
    fn open(launch: &Launch, wanted: &str, extensions: &Extensions) -> Result<Self, NetworkError> {
        let transport = find_transport(wanted, extensions)?;
        let opened = transport.call(|transport| {
            let endpoint = match launch {
                Launch::Host(address) => transport.listen(address)?,
                Launch::Join(address) => transport.connect(address)?,
                Launch::Alone => return Err(NetworkError::new("nobody else plays")),
            };
            Ok(Self {
                transport: wanted.to_owned(),
                endpoint,
                is_stream: transport.is_stream(),
                largest_packet: transport.largest_packet(),
            })
        });
        let stopped = || Err(NetworkError::new("the plugin of the transport stopped"));
        opened.unwrap_or_else(stopped)
    }
}

/// The transport that has a name.
///
/// # Arguments
///
/// * `wanted` - The name.
/// * `extensions` - Where the plugins are.
fn find_transport<'a>(
    wanted: &str,
    extensions: &'a Extensions,
) -> Result<Extension<'a, dyn Transport>, NetworkError> {
    let mut transports = extensions.get::<Transports>();
    let transport = transports.find(|it| it.call(|it| it.id() == wanted) == Some(true));
    transport.ok_or_else(|| NetworkError::new(format!("there is no transport `{wanted}`")))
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

/// Counts what goes through.
#[derive(Default)]
struct Meter {
    total: Traffic,
    latest: VecDeque<(Duration, usize)>,
}

/// How often a client asks to join, until it is answered.
const ASK_PERIOD: Duration = Duration::from_millis(250);
const MOST_PLAYERS: usize = 64;
/// How many messages a client may send in a second. It must not be able to stop the server.
const MOST_MESSAGES: usize = 10_000;
/// How long a server tells its clients that it starts again, before it does.
const RESTART_TIME: Duration = Duration::from_millis(100);
/// How long a client waits before it comes back. The server must listen again: some systems take
/// long to tell that nobody does.
const RETURN_TIME: Duration = Duration::from_millis(200);
/// More ticks than that in a frame would make the next one even later.
const MOST_TICKS: u32 = 8;

impl Meter {
    const PERIOD: Duration = Duration::from_secs(1);

    /// Counts a packet.
    ///
    /// # Arguments
    ///
    /// * `now` - Time since the game started.
    /// * `size` - Its size, in bytes.
    fn add(&mut self, now: Duration, size: usize) {
        self.total.packets += 1;
        self.total.bytes += size as u64;
        self.latest.push_back((now, size));
    }

    /// What went through until now, and how much for each second.
    ///
    /// # Arguments
    ///
    /// * `now` - Time since the game started.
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

/// Nobody can guess it.
///
/// The standard library asks the system for random keys.
fn random_token() -> u64 {
    let hasher = RandomState::new().build_hasher();
    hasher.finish().max(1)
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

    /// Goes on with another version of the script. One that is wrong changes nothing.
    /// If the messages or the transport are not the same, the session has to start
    /// again, because messages on their way have another meaning.
    ///
    /// # Arguments
    ///
    /// * `text` - What is in the script.
    /// * `extensions` - Where the plugins are.
    pub fn reload(&mut self, text: String, extensions: &Extensions) {
        let loaded = Script::load(&self.watch.path, &text, extensions);
        let loaded = loaded.and_then(|(script, protocol)| {
            let codec = Codec::new(protocol, extensions)?;
            Ok((script, codec))
        });
        let (script, codec) = match loaded {
            Ok(loaded) => loaded,
            Err(error) => return self.complain(error),
        };
        let (new, old) = (&codec.protocol, &self.codec.protocol);
        self.has_other_protocol = new.transport != old.transport || new.digest() != old.digest();
        if self.has_other_protocol {
            if let Err(error) = self.prepare_restart(&new.transport, extensions) {
                self.complain(error);
            }
            return;
        }
        self.script = script;
        self.codec = Arc::new(codec);
        self.has_started = false;
    }

    /// Tells when the next session starts. Fails if it could not start, while this one
    /// can still go on.
    ///
    /// A server that keeps its transport also keeps its address open, see
    /// [`Self::next_opening`]. A client that plays waits for the server to tell when, if it
    /// takes the new script too.
    ///
    /// # Arguments
    ///
    /// * `transport` - Name of the transport.
    /// * `extensions` - Where the plugins are.
    fn prepare_restart(
        &mut self,
        transport: &str,
        extensions: &Extensions,
    ) -> Result<(), NetworkError> {
        find_transport(transport, extensions)?;
        match self.side {
            Side::Server => {
                self.next_door = match transport == self.codec.protocol.transport {
                    true => None,
                    false => {
                        let launch = Launch::Host(self.link.address());
                        Some(Door::open(&launch, transport, extensions)?)
                    }
                };
                self.restart = Some(self.time + RESTART_TIME);
            }
            Side::Client if self.player.is_some() => {}
            Side::Client => self.restart = Some(self.time),
        }
        Ok(())
    }

    /// How to start the session that takes the place of this one, once it is time.
    ///
    /// The server keeps the port that the system may have chosen, and everyone stays
    /// who they were. Its address stays open, so that no other program can take it meanwhile.
    /// This session can only be dropped after that.
    pub fn next_opening(&mut self) -> Option<Opening> {
        if self.restart.is_none_or(|time| time > self.time) {
            return None;
        }
        let (launch, doors) = match self.side {
            Side::Server => (Launch::Host(self.link.address()), self.take_doors()),
            Side::Client => (self.launch.clone(), Vec::new()),
        };
        Some(Opening {
            launch,
            time: self.time,
            joining_since: Some(match self.is_rejoining && self.player.is_none() {
                true => self.joining_since,
                false => self.time,
            }),
            doors,
            wanted: self.player.unwrap_or(self.wanted),
        })
    }

    /// What is open, once everyone who uses it is gone: the transport of this session, and the
    /// one that was asked for since then.
    fn take_doors(&mut self) -> Vec<Door> {
        self.say_goodbye();
        let endpoint = self.link.take_endpoint();
        let current = endpoint.map(|endpoint| Door {
            transport: self.codec.protocol.transport.clone(),
            endpoint,
            is_stream: self.is_stream,
            largest_packet: self.largest_packet,
        });
        current.into_iter().chain(self.next_door.take()).collect()
    }

    /// Tells the others that this session is over, so that they do not wait for nothing.
    fn say_goodbye(&mut self) {
        for (peer, other) in &self.others {
            let goodbye = Packet::Goodbye.write(other.token);
            self.link.send_now(*peer, &goodbye);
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

    fn players(&self) -> Vec<u32> {
        let players = self.others.values().filter_map(|other| other.player);
        let mut players: Vec<_> = players.collect();
        players.sort_unstable();
        players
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

    /// The clients leave, and come back with the new script.
    fn announce_restart(&mut self) {
        if self.side == Side::Server {
            for (peer, other) in &self.others {
                let packet = Packet::Restart.write(other.token);
                self.link.send_now(*peer, &packet);
            }
        }
    }

    /// Someone who does not join takes the place of others.
    fn forget_strangers(&mut self) {
        let now = self.time;
        let (link, strangers) = (&mut self.link, &mut self.strangers);
        strangers.retain(|peer, stranger| {
            let is_kept = now.saturating_sub(stranger.since) <= TIMEOUT;
            if !is_kept {
                link.close(*peer);
            }
            is_kept
        });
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
        if self.time.saturating_sub(self.joining_since) > TIMEOUT {
            let refusal = self.refusal.map(Refusal::text);
            let reason = refusal.unwrap_or("the server does not answer");
            return Err(NetworkError::new(reason));
        }
        let is_late = |asked| self.time.saturating_sub(asked) >= ASK_PERIOD;
        if self.asked.is_none_or(is_late) {
            self.say_hello();
        }
        Ok(())
    }

    fn say_hello(&mut self) {
        self.asked = Some(self.time);
        let hello = Hello {
            digest: self.codec.protocol.digest(),
            wanted: self.wanted,
        };
        self.send(Peer::SERVER, &Packet::Hello(hello));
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

    /// Remembers someone who takes part in the game.
    ///
    /// # Arguments
    ///
    /// * `peer` - The other end.
    /// * `player` - Their number, for the server.
    /// * `token` - The token of the link.
    fn add(&mut self, peer: Peer, player: Option<u32>, token: u64) {
        let protocol = &self.codec.protocol;
        let connection = Connection::new(protocol, self.is_stream, self.largest_packet, self.time);
        self.others.insert(
            peer,
            Other {
                player,
                token,
                messages: (self.time, 0),
                connection,
                sent: Meter::default(),
                received: Meter::default(),
            },
        );
    }

    /// Someone wants to play. Nothing happens in the game until it proved where it is.
    ///
    /// # Arguments
    ///
    /// * `peer` - The other end.
    /// * `token` - The token that came with the packet.
    /// * `hello` - What they ask for.
    fn answer_hello(&mut self, peer: Peer, token: u64, hello: Hello) {
        let is_known = self.others.contains_key(&peer);
        let stranger = self.strangers.entry(peer).or_insert_with(|| Stranger {
            since: self.time,
            token: random_token(),
        });
        match is_known || stranger.token == token {
            true => self.welcome(peer, hello),
            false => self.send(peer, &Packet::Token),
        }
        if self.others.contains_key(&peer) {
            self.strangers.remove(&peer);
        }
    }

    /// Lets someone in, or tells them why not. Someone who is already in is told again,
    /// because the first answer may have been lost. A refusal does not close the link
    /// at once, for it to arrive.
    ///
    /// # Arguments
    ///
    /// * `peer` - The other end.
    /// * `hello` - What they ask for.
    fn welcome(&mut self, peer: Peer, hello: Hello) {
        if let Some(other) = self.others.get_mut(&peer) {
            other.connection.hear(self.time);
            if let Some(player) = other.player {
                self.send(peer, &Packet::Welcome(player));
            }
            return;
        }
        let refusal = if hello.digest != self.codec.protocol.digest() {
            Some(Refusal::OtherProtocol)
        } else if self.others.len() >= MOST_PLAYERS {
            Some(Refusal::Full)
        } else {
            None
        };
        if let Some(refusal) = refusal {
            return self.send(peer, &Packet::Refused(refusal));
        }
        let player = self.free_player(hello.wanted);
        let token = self.strangers.get(&peer).map_or(0, |it| it.token);
        self.add(peer, Some(player), token);
        self.send(peer, &Packet::Welcome(player));
        self.update_players();
        self.run_script(Moment::Join, None, &[player.into()]);
    }

    /// The number of a new player: the one that it wants if it is from 1 to 64 and
    /// nobody has it, or else the first free one.
    ///
    /// # Arguments
    ///
    /// * `wanted` - The number, or 0 if any is fine.
    fn free_player(&self, wanted: u32) -> u32 {
        let players = self.players();
        let is_free = |number: &u32| !players.contains(number);
        let is_possible = (1..=MOST_PLAYERS as u32).contains(&wanted);
        let wanted = Some(wanted).filter(|it| is_possible && is_free(it));
        wanted.or_else(|| (1..).find(is_free)).unwrap_or(1)
    }

    fn update_players(&self) {
        let players = self.players();
        self.script.host(|host| host.players = players);
    }

    /// Someone is gone. For a client it is the server, and the game is over, unless a
    /// new script makes the server start again: it may not listen yet, or could not
    /// tell it.
    ///
    /// # Arguments
    ///
    /// * `peer` - The other end.
    /// * `reason` - Why, for the player.
    fn lose(&mut self, peer: Peer, reason: &str) -> Result<(), NetworkError> {
        let other = self.others.remove(&peer);
        self.strangers.remove(&peer);
        self.link.close(peer);
        if self.side == Side::Client {
            let is_rejoining = self.is_rejoining && self.player.is_none();
            if is_rejoining || self.has_other_protocol {
                self.restart = Some(self.time + ASK_PERIOD);
                return Ok(());
            }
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

    /// Tells how the session goes.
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
            status.log_problem(problem);
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.say_goodbye();
    }
}
