use engine::Engine;
use engine_api::ecs::{Changed, Entity, Value};
use engine_api::{Assets, Key, Launch, LogicPlugin, LogicRegistrar, Manifest};
use glam::Vec3;
use network_types::{
    Direction, Endpoint, LinkConditions, LinkState, NetworkError, NetworkGame, NetworkPlayer,
    NetworkStatus, Peer, Transport, TransportEvent, Transports, WantedPlayer,
};
use scene_types::{DrawnMeshes, MeshInstance, Transform};
use std::net::{TcpListener, UdpSocket};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tempfile::TempDir;

const FRAME: Duration = Duration::from_millis(10);
const ANY_PORT: &str = "127.0.0.1:0";
/// The one of the example.
const EXAMPLE: &str = include_str!("../../../../assets/network/move.lua");

/// Games that run together, the server first.
struct Party {
    games: Vec<Engine>,
    folder: TempDir,
}

/// What a game tells about its network.
///
/// # Arguments
///
/// * `game` - The game.
fn status(game: &Engine) -> NetworkStatus {
    game.world().resource::<NetworkStatus>().unwrap().clone()
}

/// Where a player is, in one of the games.
///
/// # Arguments
///
/// * `game` - The game.
/// * `player` - Its number.
fn position(game: &Engine, player: u32) -> Vec3 {
    let players = game.world().query::<(&NetworkPlayer, &Transform)>();
    let mut players = players.iter();
    let (_, transform) = players.find(|(it, _)| it.number == player).unwrap();
    transform.translation
}

/// Content of the messages that a game remembers.
///
/// # Arguments
///
/// * `game` - The game.
/// * `name` - Name of the message.
/// * `direction` - Whether they came or went.
fn messages(game: &Engine, name: &str, direction: Direction) -> Vec<Value> {
    let messages = status(game).messages.into_iter();
    let wanted = messages.filter(|it| it.name == name && it.direction == direction);
    wanted.map(|it| it.values).collect()
}

/// What a game told to who makes it.
///
/// # Arguments
///
/// * `game` - The game.
fn texts(game: &Engine) -> Vec<String> {
    status(game)
        .problems
        .into_iter()
        .map(|it| it.text)
        .collect()
}

impl Party {
    /// A server alone, with a script.
    ///
    /// # Arguments
    ///
    /// * `script` - Text of the script.
    fn new(script: &str) -> Self {
        Self::at(ANY_PORT, script)
    }

    /// A server alone, at an address.
    ///
    /// # Arguments
    ///
    /// * `address` - Where it listens.
    /// * `script` - Text of the script.
    fn at(address: &str, script: &str) -> Self {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("game.lua"), script).unwrap();
        let mut party = Self {
            games: Vec::new(),
            folder,
        };
        party.add(Launch::Host(address.to_owned()));
        party.run(1);
        party
    }

    /// A server and those who join it.
    ///
    /// # Arguments
    ///
    /// * `script` - Text of the script.
    /// * `count` - How many join.
    fn with_clients(script: &str, count: usize) -> Self {
        let mut party = Self::new(script);
        for _ in 0..count {
            party.join();
        }
        party
    }

    /// Adds a game.
    ///
    /// # Arguments
    ///
    /// * `launch` - How it is played.
    fn add(&mut self, launch: Launch) {
        self.games.push(game(self.folder.path(), launch));
    }

    /// Adds a client, and waits until it plays.
    fn join(&mut self) {
        self.add(Launch::Join(status(&self.games[0]).address));
        for _ in 0..500 {
            self.run(1);
            if status(self.games.last().unwrap()).state == LinkState::Connected {
                return;
            }
        }
        panic!("{:?}", self.games.iter().map(status).collect::<Vec<_>>());
    }

    /// Runs all the games. They wait a bit after each frame, because the system may
    /// take a moment to give packets, even on the same computer.
    ///
    /// # Arguments
    ///
    /// * `frames` - How many frames.
    fn run(&mut self, frames: usize) {
        for _ in 0..frames {
            for game in &mut self.games {
                assert!(game.update(FRAME).is_empty());
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Gives defects to the links of the clients.
    ///
    /// # Arguments
    ///
    /// * `amounts` - Id and amount of each effect.
    fn simulate(&mut self, amounts: &[(&str, f32)]) {
        for game in &self.games[1..] {
            let mut conditions = game.world().resource_mut::<LinkConditions>().unwrap();
            let amounts = amounts
                .iter()
                .map(|(id, amount)| ((*id).to_owned(), *amount));
            conditions.amounts = amounts.collect();
        }
    }
}

/// A game with two players and a script. Its scene is saved, which gives the same
/// numbers in all games.
///
/// # Arguments
///
/// * `folder` - Folder of the assets.
/// * `launch` - How it is played.
fn game(folder: &Path, launch: Launch) -> Engine {
    let mut game = Engine::default();
    let plugins = [
        &scene::ENGINE_PLUGIN,
        &network::ENGINE_PLUGIN,
        &network_effects::ENGINE_PLUGIN,
        &network_library::ENGINE_PLUGIN,
        &network_sockets::ENGINE_PLUGIN,
    ];
    let plugins = plugins.iter().map(|plugin| (plugin.create)());
    game.install(plugins.collect()).expect("the plugins start");
    let world = game.world_mut();
    world.resource_mut::<Assets>().unwrap().folder = folder.to_owned();
    world.insert_resource(launch);
    let script = NetworkGame {
        script: "game.lua".to_owned(),
    };
    world.spawn(script).unwrap();
    for number in [1, 2] {
        let player = (NetworkPlayer { number }, Transform::default());
        world.spawn(player).unwrap();
    }
    world.save_scene().unwrap();
    game
}

const RELIABLE: &str = r#"
    rate(50)
    message("count", { from = "server", reliable = true, ordered = true,
        fields = { { "number", "u16" } } })
    local number = 0
    on_tick("server", function()
        if #players() > 0 and number < 60 then
            send("count", { number = number })
            number = number + 1
        end
    end)
"#;

#[test]
fn players_move_in_all_games() {
    let mut party = Party::with_clients(EXAMPLE, 2);
    assert_eq!(status(&party.games[0]).state, LinkState::Listening);
    let players = party.games.iter().map(|game| status(game).player);
    assert_eq!(players.collect::<Vec<_>>(), [None, Some(1), Some(2)]);

    party.games[2].input().keys.press(Key::Right);
    party.run(100);
    party.games[2].input().keys.release(Key::Right);
    party.run(100);
    for game in &party.games {
        assert_eq!(texts(game), Vec::<String>::new());
        assert_eq!(position(game, 1), Vec3::ZERO);
        let x = position(game, 2).x;
        assert!((2.5..3.5).contains(&x), "{x}");
    }
    let places = party.games.iter().map(|game| position(game, 2).x);
    let places: Vec<_> = places.collect();
    assert!((places[0] - places[1]).abs() < 0.01, "{places:?}");
}

/// The script of the server is the one of the example.
#[test]
fn a_client_that_cheats_moves_as_fast_as_the_others() {
    let script = EXAMPLE.replace("x = axis(\"Left\", \"Right\")", "x = 127");
    assert_ne!(script, EXAMPLE);
    let mut party = Party::with_clients(&script, 1);
    let start = position(&party.games[0], 1).x;
    party.run(100);
    let distance = position(&party.games[0], 1).x - start;
    assert!((2.5..3.5).contains(&distance), "{distance}");
}

#[test]
fn reliable_messages_survive_a_bad_link() {
    for transport in ["udp", "tcp"] {
        let script = format!("transport \"{transport}\"\n{RELIABLE}");
        let mut party = Party::with_clients(&script, 1);
        party.simulate(&[("loss", 30.0), ("delay", 40.0), ("jitter", 30.0)]);
        party.run(700);
        let received = messages(&party.games[1], "count", Direction::Received);
        let numbers = received.iter().map(|it| it["number"].as_u64().unwrap());
        assert!(numbers.eq(0..60), "{transport}: {received:?}");
    }
}

#[test]
fn delay_shows_in_the_ping_and_loss_is_measured() {
    let mut party = Party::with_clients(EXAMPLE, 1);
    party.simulate(&[("delay", 50.0), ("loss", 20.0)]);
    party.run(600);
    let peer = status(&party.games[1]).peers.into_values().next().unwrap();
    let ping = peer.ping.unwrap().as_millis();
    assert!((100..180).contains(&ping), "{ping}");
    let loss = peer.loss.unwrap();
    assert!((0.1..0.5).contains(&loss), "{loss}");
    assert!(peer.sent.rate > 0.0 && peer.received.rate > 0.0);
}

#[test]
fn a_client_with_another_protocol_is_refused() {
    let mut party = Party::new(EXAMPLE);
    let other = EXAMPLE.replace("i8", "f32");
    std::fs::write(party.folder.path().join("game.lua"), other).unwrap();
    party.add(Launch::Join(status(&party.games[0]).address));
    party.run(50);
    let LinkState::Failed(reason) = status(&party.games[1]).state else {
        panic!("it was accepted");
    };
    assert!(reason.contains("another version"), "{reason}");
    assert_eq!(status(&party.games[0]).peers.len(), 0);
}

/// Changes the script of games that run, and waits until everyone is back, which takes
/// longer on some systems.
///
/// # Arguments
///
/// * `party` - The games.
/// * `script` - Text of the script.
fn change_script(party: &mut Party, script: &str) {
    std::fs::write(party.folder.path().join("game.lua"), script).unwrap();
    party.run(80);
    let is_out = |game: &Engine| status(game).state == LinkState::Connecting;
    for _ in 0..500 {
        if !party.games.iter().any(is_out) {
            break;
        }
        party.run(1);
    }
    party.run(10);
}

/// With the same messages, everyone stays. A script that is wrong changes nothing. With
/// other messages, they join again.
///
/// Each game looks at the file at its own times, so the client can have the new script first. It
/// keeps talking, for the new script of the server to hear it too.
#[test]
fn a_new_script_is_used_while_the_games_run() {
    let script = r#"
        message("hello", { from = "client", reliable = true })
        on_start("server", function() log("start") end)
        on_join(function(player) log("in " .. player) end)
        on_leave(function(player) log("out " .. player) end)
        local has_heard = false
        on_receive("hello", function()
            if not has_heard then log("old") end
            has_heard = true
        end)
        on_tick("client", function() send("hello", {}) end)
    "#;
    for transport in ["udp", "tcp"] {
        let script = format!("transport \"{transport}\"\n{script}");
        let mut party = Party::with_clients(&script, 1);
        party.run(10);
        assert_eq!(texts(&party.games[0]), ["start", "in 1", "old"]);

        let new = script.replace("old", "new");
        change_script(&mut party, &new);
        assert_eq!(texts(&party.games[0])[3..], ["start", "in 1", "new"]);

        change_script(&mut party, "on_start(");
        assert!(texts(&party.games[0])[6].starts_with("game.lua:1: "));
        assert_eq!(status(&party.games[1]).state, LinkState::Connected);

        let other = new.replace("hello", "good_morning").replace("new", "other");
        change_script(&mut party, &other);
        assert_eq!(status(&party.games[1]).state, LinkState::Connected);
        assert_eq!(texts(&party.games[0])[7..], ["start", "in 1", "other"]);
        let protocol = status(&party.games[0]).protocol.unwrap();
        assert!(protocol.message("good_morning").is_some());
    }
}

/// A transport where another program takes the address as soon as nobody listens there.
#[derive(Default)]
struct Coveted(AtomicBool);

impl Transport for Coveted {
    fn id(&self) -> &'static str {
        "coveted"
    }

    fn is_stream(&self) -> bool {
        false
    }

    fn largest_packet(&self) -> usize {
        1000
    }

    fn listen(&self, _: &str) -> Result<Box<dyn Endpoint>, NetworkError> {
        match self.0.swap(true, Ordering::Relaxed) {
            true => Err(NetworkError::new("the address is taken")),
            false => Ok(Box::new(Silence)),
        }
    }

    fn connect(&self, _: &str) -> Result<Box<dyn Endpoint>, NetworkError> {
        Err(NetworkError::new("nobody can join"))
    }
}

/// An address where nobody comes.
struct Silence;

impl Endpoint for Silence {
    fn address(&self) -> String {
        "somewhere".to_owned()
    }

    fn send(&mut self, _: Peer, _: &[u8]) -> Result<(), NetworkError> {
        Ok(())
    }

    fn receive(&mut self) -> Vec<TransportEvent> {
        Vec::new()
    }

    fn close(&mut self, _: Peer) {}
}

struct CovetedPlugin;

impl LogicPlugin for CovetedPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("coveted", "1.0.0").depends_on("network")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.provide::<Transports>(Box::new(Coveted::default()));
    }
}

#[test]
fn a_server_keeps_its_address_when_only_messages_change() {
    let script = "transport \"coveted\"\nmessage(\"old\", { from = \"server\" })";
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("game.lua"), script).unwrap();
    let mut server = game(folder.path(), Launch::Host(ANY_PORT.to_owned()));
    server.install(vec![Box::new(CovetedPlugin)]).unwrap();
    let mut party = Party {
        games: vec![server],
        folder,
    };
    party.run(1);
    assert_eq!(status(&party.games[0]).state, LinkState::Listening);
    change_script(&mut party, &script.replace("old", "new"));
    assert_eq!(status(&party.games[0]).state, LinkState::Listening);
    let protocol = status(&party.games[0]).protocol.unwrap();
    assert!(protocol.message("new").is_some());
}

/// A client that is slow gets the answer of the server and its first message in the same frame.
#[test]
fn a_client_starts_before_its_first_message() {
    let script = r#"
        transport "tcp"
        message("hello", { from = "server", reliable = true })
        on_join(function() send("hello", {}) end)
        on_start("client", function() log("start") end)
        on_receive("hello", function() log("hello") end)
    "#;
    let mut party = Party::new(script);
    let mut client = game(
        party.folder.path(),
        Launch::Join(status(&party.games[0]).address),
    );
    let start = Instant::now();
    while texts(&client).len() < 2 && start.elapsed() < Duration::from_secs(20) {
        assert!(client.update(FRAME).is_empty());
        party.run(20);
    }
    assert_eq!(texts(&client), ["start", "hello"]);
}

#[test]
fn a_new_script_can_choose_another_transport() {
    let (mut party, other) = party_and_listener();
    drop(other);
    party.join();
    change_script(&mut party, &EXAMPLE.replace("udp", "tcp"));
    assert_eq!(status(&party.games[0]).protocol.unwrap().transport, "tcp");
    for client in &party.games[1..] {
        assert_eq!(status(client).state, LinkState::Connected);
    }
    change_script(&mut party, EXAMPLE);
    assert_eq!(status(&party.games[0]).peers.len(), 2);
}

/// A party that plays over UDP, and another program that listens over TCP at the address of
/// the server. Windows keeps many ports for itself, not the same ones over both, and often
/// hundreds in a row. So the system chooses the port over TCP, then over UDP, in turn. The ports
/// that do not work stay taken, for the system to give another one.
fn party_and_listener() -> (Party, TcpListener) {
    let mut taken = Vec::new();
    for attempt in 0..100 {
        let chosen = (attempt % 2 == 1).then(|| UdpSocket::bind(ANY_PORT).unwrap());
        let wanted = chosen
            .as_ref()
            .map(|it| it.local_addr().unwrap().to_string());
        let listener = TcpListener::bind(wanted.as_deref().unwrap_or(ANY_PORT));
        let Ok(listener) = listener else {
            taken.push((chosen, None));
            continue;
        };
        drop(chosen);
        let address = listener.local_addr().unwrap().to_string();
        let mut party = Party::at(&address, EXAMPLE);
        if status(&party.games[0]).state == LinkState::Listening {
            party.join();
            return (party, listener);
        }
        taken.push((None, Some(listener)));
    }
    panic!("no port is free over both");
}

/// Another program listens at the address that the new transport needs. Nobody waits
/// for the server after that.
#[test]
fn a_transport_that_cannot_open_does_not_stop_the_games() {
    let (mut party, other) = party_and_listener();
    let is_playing = |party: &Party| {
        status(&party.games[1]).state == LinkState::Connected
            && status(&party.games[0]).peers.len() == 1
    };
    change_script(&mut party, &EXAMPLE.replace("udp", "tpc"));
    assert!(is_playing(&party));
    let problems = texts(&party.games[0]);
    assert!(problems.last().unwrap().contains("no transport `tpc`"));

    let address = status(&party.games[0]).address;
    change_script(&mut party, &EXAMPLE.replace("udp", "tcp"));
    assert!(is_playing(&party));
    assert!(texts(&party.games[0]).last().unwrap().contains(&address));

    party.run(400);
    assert!(is_playing(&party));
    drop(other);
    change_script(
        &mut party,
        &EXAMPLE.replace("udp", "tcp").replace("i8", "i16"),
    );
    assert!(is_playing(&party));
    assert_eq!(status(&party.games[0]).protocol.unwrap().transport, "tcp");
}

/// They send the beginning of a packet that asks to join, without the right token. They
/// get an answer, but do not play.
#[test]
fn those_who_do_not_join_leave_room_for_others() {
    let mut party = Party::new(EXAMPLE);
    let address = status(&party.games[0]).address;
    let mut hello = vec![0; 9];
    hello.extend(0x6e65_7403_u32.to_le_bytes());
    hello.extend([1; 9]);
    let sockets: Vec<_> = (0..1100)
        .map_while(|_| std::net::UdpSocket::bind(ANY_PORT).ok())
        .collect();
    for (index, socket) in sockets.iter().enumerate() {
        socket.send_to(&hello, &address).unwrap();
        if index % 100 == 0 {
            party.run(1);
        }
    }
    party.run(2);
    let mut answer = [0; 100];
    sockets[0].set_nonblocking(true).unwrap();
    let size = sockets[0].recv(&mut answer).unwrap();
    assert!(size <= hello.len());
    assert_eq!(status(&party.games[0]).peers.len(), 0);
    party.run(520);
    party.join();
}

/// When the server stops, the others know it at once.
#[test]
fn a_player_who_leaves_gives_its_number_back() {
    let script = r#"
        on_join(function(player) log("in " .. player) end)
        on_leave(function(player) log("out " .. player) end)
    "#;
    let mut party = Party::with_clients(script, 2);
    party.games.remove(1);
    party.run(20);
    party.join();
    assert_eq!(texts(&party.games[0]), ["in 1", "in 2", "out 1", "in 1"]);
    party.games.remove(0);
    party.run(20);
    for game in &party.games {
        let expected = LinkState::Failed("the server stopped".to_owned());
        assert_eq!(status(game).state, expected);
    }
}

/// The second one who asks for 3 gets another number, and nobody can have the largest
/// one. They keep it with another protocol, even if the first ones come back last.
#[test]
fn players_get_the_number_that_they_ask_for() {
    let mut party = Party::new(EXAMPLE);
    let address = status(&party.games[0]).address;
    for wanted in [3, 1, 3, u32::MAX, 0] {
        party.add(Launch::Join(address.clone()));
        let game = party.games.last_mut().unwrap();
        game.world_mut().insert_resource(WantedPlayer(wanted));
        while status(party.games.last().unwrap()).state != LinkState::Connected {
            party.run(1);
        }
    }
    let numbers = |party: &Party| -> Vec<_> {
        let clients = party.games[1..].iter();
        clients.map(|game| status(game).player.unwrap()).collect()
    };
    assert_eq!(numbers(&party), [3, 1, 2, 4, 5]);

    for (index, game) in party.games[1..].iter().enumerate() {
        let delay = 200.0 - 40.0 * index as f32;
        let mut conditions = game.world().resource_mut::<LinkConditions>().unwrap();
        conditions.amounts.insert("delay".to_owned(), delay);
    }
    change_script(&mut party, &EXAMPLE.replace("i8", "i16"));
    assert_eq!(numbers(&party), [3, 1, 2, 4, 5]);
    let protocol = status(&party.games[1]).protocol.unwrap();
    assert_eq!(protocol.messages[0].fields[0].kind, "i16");
}

#[test]
fn a_game_starts_again_from_nothing() {
    let mut party = Party::with_clients(EXAMPLE, 1);
    party.games[1].restart();
    assert_eq!(status(&party.games[1]).state, LinkState::Off);
    party.run(50);
    assert_eq!(status(&party.games[1]).state, LinkState::Connected);
    assert_eq!(status(&party.games[0]).peers.len(), 1);
}

#[test]
fn a_game_played_alone_opens_nothing() {
    let mut game = game(Path::new("missing"), Launch::Alone);
    game.update(FRAME);
    assert_eq!(status(&game).state, LinkState::Off);
}

/// Starts a server with a script. Gives why it stopped, or what went wrong.
///
/// # Arguments
///
/// * `script` - Text of the script.
fn problem_of(script: &str) -> String {
    let mut party = Party::new(script);
    party.run(3);
    match status(&party.games[0]).state {
        LinkState::Failed(reason) => reason,
        _ => texts(&party.games[0]).join("\n"),
    }
}

#[test]
fn problems_tell_where_they_are() {
    let start = |body: &str| format!("\non_start(\"server\", function() {body} end)");
    let sent = "message(\"a\", { from = \"server\", fields = { { \"x\", \"u8\" } } })";
    let send = |values: &str| sent.to_owned() + &start(&format!("send(\"a\", {values})"));
    let cases = [
        ("a b".to_owned(), "game.lua:1: "),
        ("\nerror(\"no\")".to_owned(), "game.lua:2: no"),
        ("transport \"pigeon\"".to_owned(), "no transport `pigeon`"),
        ("rate(0)".to_owned(), "the rate must be"),
        (
            "message(\"a\", { fields = { { \"x\", \"odd\" } } })".to_owned(),
            "`a.x`",
        ),
        (
            "message(\"a\", { form = \"server\" })".to_owned(),
            "game.lua:1: `a` has an unknown option `form`",
        ),
        (
            "on_receive(\"a\", function() end)".to_owned(),
            "there is no `a`",
        ),
        (
            "on_tick(\"sever\", function() end)".to_owned(),
            "there is no `sever`",
        ),
        (
            start("missing()"),
            "game.lua:2: attempt to call a nil value",
        ),
        (
            start("get(99, \"scene.transform\")"),
            "game.lua:2: get: there is no object 99",
        ),
        (
            start("rate(3)"),
            "game.lua:2: it can only be declared at the start",
        ),
        (send("{ x = 300 }"), "`a.x`: "),
        (send("{ y = 1 }"), "no field `y`"),
        (
            start("while true do end"),
            "game.lua:2: the script never ends",
        ),
        ("while true do end".to_owned(), "the script never ends"),
        (start("local t = {} t.t = t log(t)"), "too deep"),
        (
            start("local t = {} for _ = 1, 12 do t = { t, t, t, t, t, t, t, t } end log(t)"),
            "too large",
        ),
        (start("log((\"a\"):rep(9000000))"), "too large"),
        (start("setmetatable({}, { __gc = log })"), "`__gc`"),
        (
            "message(\"a\", { fields = { { \"x\", \"fixed\", min = 0/0 } } })".to_owned(),
            "`min` is not a number",
        ),
        (
            start("local s = \"x\" while true do s = s .. s end"),
            "memory",
        ),
        (
            "get(1, \"scene.transform\")".to_owned(),
            "only works inside",
        ),
    ];
    for (script, expected) in cases {
        let problem = problem_of(&script);
        assert!(problem.contains(expected), "{script}\n→ {problem}");
    }
}

#[test]
fn a_script_cannot_leave_its_box() {
    for name in [
        "os", "io", "require", "load", "dofile", "pcall", "debug", "package",
    ] {
        assert_eq!(problem_of(&format!("assert({name} == nil)")), "", "{name}");
    }
}

#[test]
fn a_server_does_not_trust_messages() {
    let script = r#"
        message("order", { from = "server", reliable = true })
        on_receive("order", function() log("obeyed") end)
        on_start("client", function() send("order", {}) end)
    "#;
    let mut party = Party::with_clients(script, 1);
    party.run(20);
    assert!(texts(&party.games[1])[0].contains("the client may not send `order`"));
    assert_eq!(texts(&party.games[0]), Vec::<String>::new());
}

#[test]
fn noise_does_not_disturb_the_server() {
    let mut party = Party::with_clients(EXAMPLE, 1);
    let socket = std::net::UdpSocket::bind(ANY_PORT).unwrap();
    let address = status(&party.games[0]).address;
    for size in 0..200_u8 {
        let noise: Vec<u8> = (0..size).map(|it| it.wrapping_mul(size)).collect();
        socket.send_to(&noise, &address).unwrap();
    }
    party.run(20);
    let status = status(&party.games[0]);
    assert_eq!(
        (status.state, status.peers.len()),
        (LinkState::Listening, 1)
    );
}

/// Lua writes an empty list and an empty table in the same way.
#[test]
fn a_script_can_empty_a_list() {
    let script = "on_tick(\"server\", function() set(1, \"scene.drawn_meshes\", nil, {}) end)";
    let mut party = Party::new(script);
    let world = party.games[0].world_mut();
    let entities: Vec<Entity> = world.entities().collect();
    for entity in &entities {
        let meshes = DrawnMeshes(vec![MeshInstance::default()]);
        world.insert(*entity, meshes).unwrap();
    }
    party.run(5);
    let world = party.games[0].world();
    let count = |entity: &Entity| world.get::<DrawnMeshes>(*entity).map(|it| it.0.len());
    assert!(entities.iter().filter_map(count).any(|count| count == 0));
}

#[test]
fn an_object_that_is_gone_is_an_error_of_the_script() {
    let script = "on_tick(\"server\", function() set(1, \"scene.transform\", \"scale.x\", 2) end)";
    let mut party = Party::new(script);
    party.run(5);
    let world = party.games[0].world_mut();
    let entities: Vec<Entity> = world.entities().collect();
    let scale = |entity: &Entity| world.get::<Transform>(*entity).map(|it| it.scale.x);
    assert!(entities.iter().filter_map(scale).any(|scale| scale == 2.0));
    for entity in &entities[1..] {
        world.despawn(*entity);
    }
    party.run(20);
    assert_eq!(
        texts(&party.games[0]),
        ["game.lua:1: set: there is no object 1"]
    );
}

/// Lua does not make a difference between 0 and 0.0.
#[test]
fn a_value_that_is_already_there_changes_nothing() {
    for (field, value) in [("translation.x", "0"), ("translation", "{ 0, 0, 0 }")] {
        let set = format!("set(1, \"scene.transform\", \"{field}\", {value})");
        let mut party = Party::new(&format!("on_tick(\"server\", function() {set} end)"));
        party.run(5);
        let moment = party.games[0].world().moment();
        party.run(20);
        assert_eq!(texts(&party.games[0]), Vec::<String>::new());
        let world = party.games[0].world();
        let changed = world.query_since::<(Entity, Changed<Transform>)>(moment);
        assert_eq!(changed.iter().count(), 0, "{field}");
    }
}

/// Tells this program to play the games whose output is read by the one that started it.
const TOLD_GAMES: &str = "NETWORK_TOLD_GAMES";

/// The program that plays has no editor to show what goes wrong. An error that comes again is
/// only told once.
#[test]
fn problems_are_told_without_the_editor() {
    if std::env::var_os(TOLD_GAMES).is_some() {
        return play_told_games();
    }
    let program = std::env::current_exe().unwrap();
    let output = Command::new(program)
        .args(["--exact", "problems_are_told_without_the_editor"])
        .arg("--nocapture")
        .env(TOLD_GAMES, "1")
        .output()
        .unwrap();
    let told = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{told}");
    for text in [
        "no object of the scene has a `NetworkGame`",
        "the script says hello",
        "there is no object 99",
    ] {
        assert_eq!(told.matches(text).count(), 1, "{text}\n→ {told}");
    }
}

/// Plays a game without a script, then one whose script talks and is wrong at each tick.
fn play_told_games() {
    let folder = tempfile::tempdir().unwrap();
    let mut server = game(folder.path(), Launch::Host(ANY_PORT.to_owned()));
    let world = server.world_mut();
    for entity in world.entities().collect::<Vec<_>>() {
        world.despawn(entity);
    }
    for _ in 0..3 {
        assert!(server.update(FRAME).is_empty());
    }
    let script = r#"
        on_start("server", function() log("the script says hello") end)
        on_tick("server", function() get(99, "scene.transform") end)
    "#;
    Party::new(script).run(20);
}
