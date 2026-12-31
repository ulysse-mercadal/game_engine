//! Games for several players, made and tried in their workspace.

use crate::assistant::Session;
use crate::scenes::Copy;
use crate::window::*;
use edit_mesh_types::{Domain, EditableMesh, ReplaceMesh, StoredMesh};
use editor_api::GameState;
use editor_api::egui::accesskit::Role;
use editor_api::egui::{Event, Key, Modifiers, PointerButton, Pos2, pos2, vec2};
use egui_kittest::kittest::Queryable;
use engine_api::{Assets, Command};
use glam::Vec3;
use material_types::PutMaterial;
use network_types::{LinkState, NetworkStatus};
use scene_types::{Material, Name, Transform};
use serde_json::{Value, json};
use skeleton_types::{Bone, Clip, ClipPlayer, Moves, Track, Values};
use std::path::Path;
use std::time::{Duration, Instant};

const SCRIPT: &str = "network/move.lua";
/// In the first game.
const FIRST: Pos2 = pos2(280.0, 300.0);
/// In the second one.
const SECOND: Pos2 = pos2(830.0, 300.0);

/// The workspace, with the scene that comes with the engine.
///
/// # Arguments
///
/// * `copy` - The copy of the project.
fn open_network(copy: &Copy) -> Window {
    let mut window = copy.open();
    let opened = window
        .state_mut()
        .open_scene(Path::new("scenes/network.scene"));
    opened.expect("the scene is valid");
    show_models(&mut window);
    open_workspace(&mut window, "Réseau");
    window
}

/// The text of a file of the project.
///
/// # Arguments
///
/// * `copy` - The copy of the project.
/// * `path` - The file, from the folder of the project.
fn script(copy: &Copy, path: &str) -> String {
    std::fs::read_to_string(copy.0.path().join(path)).expect("the script is there")
}

/// Runs the window until something happens. Packets take a little time to go through
/// the computer.
///
/// # Arguments
///
/// * `window` - The window.
/// * `what` - What to say if it takes too long.
/// * `is_done` - Whether it happened.
fn run_until(window: &mut Window, what: &str, is_done: impl Fn(&Window) -> bool) {
    let start = Instant::now();
    while !is_done(window) {
        if start.elapsed() > Duration::from_secs(20) {
            let party = window.state().party();
            let games = party.games().iter();
            let states =
                games.map(|game| game.world.resource::<NetworkStatus>().map(|it| it.clone()));
            let states: Vec<_> = states.collect();
            let messages: Vec<_> = window
                .state()
                .messages()
                .iter()
                .map(|it| &it.text)
                .collect();
            let problem = window
                .query_by_label("Aucun port de cet ordinateur n’est libre")
                .is_some();
            panic!("{what}: no port: {problem}, {messages:?}, {states:#?}");
        }
        std::thread::sleep(Duration::from_millis(2));
        window.run_steps(1);
    }
}

/// Starts the games, and waits until every player is connected.
///
/// # Arguments
///
/// * `window` - The window.
fn start(window: &mut Window) {
    click(window, "Lancer les jeux");
    run_until(window, "the players join", |window| {
        let party = window.state().party();
        let players = party.games().iter().skip(1);
        let mut states = players.map(|game| {
            let status = game.world.resource::<NetworkStatus>();
            status.map(|status| status.state.clone())
        });
        !party.games().is_empty() && states.all(|it| it == Some(LinkState::Connected))
    });
}

/// Where an object is in each game: the one of the server, then those of the players.
///
/// # Arguments
///
/// * `window` - The window.
/// * `name` - The name of the object.
fn places(window: &Window, name: &str) -> Vec<Vec3> {
    let party = window.state().party();
    let games = party.games().iter().map(|game| {
        let objects = game.world.query::<(&Name, &Transform)>();
        let mut objects = objects.iter();
        let found = objects.find(|(other, _)| other.0 == name);
        found.expect("the object is there").1.translation
    });
    games.collect()
}

/// The time that a packet of a player takes to go and come back. Zero if it is not
/// known yet.
///
/// # Arguments
///
/// * `window` - The window.
/// * `player` - The position of the game of the player. The first one is 1, after the server.
fn ping(window: &Window, player: usize) -> Duration {
    let party = window.state().party();
    let world = party.games()[player].world;
    let status = world.resource::<NetworkStatus>();
    let status = status.expect("the game is connected");
    let mut pings = status.peers.values().filter_map(|peer| peer.ping);
    pings.next().unwrap_or_default()
}

#[test]
fn a_field_with_wrong_options_does_not_stop_the_plugin() {
    for options in ["min = 200", "bits = 1000000000", "bits = 64"] {
        let copy = Copy::new();
        let mut window = open_network(&copy);
        let field = format!("{{ \"x\", \"fixed\", {options} }}");
        let text = format!("message(\"a\", {{ from = \"server\", fields = {{ {field} }} }})\n");
        std::fs::write(copy.0.path().join(SCRIPT), text).unwrap();
        click(&mut window, "Lancer les jeux");
        window.run_steps(5);
        let messages = window.state().messages();
        let mut texts = messages.iter().map(|message| &message.text);
        assert!(
            !texts.any(|text| text.contains("network_library")),
            "{options}"
        );
    }
}

/// The scene did not change.
#[test]
fn each_player_moves_its_object_in_every_game() {
    let copy = Copy::new();
    let mut window = open_network(&copy);
    let before = window.state().world().entity_count();
    start(&mut window);
    assert_eq!(window.state().party().games().len(), 3);

    for (view, key, mine, other) in [
        (FIRST, Key::ArrowUp, "Player 1", "Player 2"),
        (SECOND, Key::ArrowDown, "Player 2", "Player 1"),
    ] {
        let old = places(&window, mine)[0];
        let others = places(&window, other)[0];
        click_at(&mut window, view);
        window.key_down(key);
        run_until(&mut window, "the object moves in every game", |window| {
            let mut places = places(window, mine).into_iter();
            places.all(|place| (place.z - old.z).abs() > 0.5)
        });
        window.key_up(key);
        run_until(&mut window, "every game agrees", |window| {
            let places = places(window, mine);
            places.iter().all(|it| it.distance(places[0]) < 0.01)
        });
        assert_eq!(places(&window, other)[0], others);
    }

    click(&mut window, "Arrêter");
    assert!(window.state().party().games().is_empty());
    assert_eq!(window.state().world().entity_count(), before);
    let player = find(window.state().world(), "Player 1");
    let place = window.state().world().get::<Transform>(player).unwrap();
    assert_eq!(place.translation, Vec3::new(-1.5, 0.0, 0.0));
    no_message(&window);
}

/// The first field "Délai" is the one of the first player. This player keeps its number,
/// even if the other one joined before. A delay can also change while the games run.
#[test]
fn a_player_can_have_a_bad_network() {
    let copy = Copy::new();
    let mut window = open_network(&copy);
    let groups = window.get_all_by_role_and_label(Role::Button, "Défauts simulés");
    let place = groups.map(|it| it.rect().center()).next().unwrap();
    click_at(&mut window, place);
    let field = |window: &Window| {
        let mut fields = window.get_all_by_role_and_label(Role::SpinButton, "Délai");
        fields.next().expect("it can be changed").rect().center()
    };
    let place = field(&window);
    double_click_at(&mut window, place);
    press(&mut window, Modifiers::COMMAND, Key::A);
    type_text(&mut window, "800");
    press(&mut window, Modifiers::NONE, Key::Enter);
    start(&mut window);
    run_until(&mut window, "the delay is seen", |window| {
        ping(window, 1) > Duration::from_millis(1500) && !ping(window, 2).is_zero()
    });
    for number in [1, 2] {
        let world = window.state().party().games()[number].world;
        let player = world.resource::<NetworkStatus>().unwrap().player;
        assert_eq!(player, Some(number as u32));
    }
    assert!(ping(&window, 2) < Duration::from_millis(800));
    let place = field(&window);
    double_click_at(&mut window, place);
    press(&mut window, Modifiers::COMMAND, Key::A);
    type_text(&mut window, "0");
    press(&mut window, Modifiers::NONE, Key::Enter);
    run_until(&mut window, "the delay is gone", |window| {
        ping(window, 1) < Duration::from_millis(800)
    });
}

#[test]
fn an_ai_tries_the_scene_with_a_bad_network() {
    let copy = Copy::new();
    let window = open_network(&copy);
    let mut session = Session::of(copy, window);
    let mut run = |action: &str, settings: Value| {
        let actions = json!([{ "action": action, "settings": settings }]);
        let done = session.get(
            "run_actions",
            json!({ "label": "Essai", "actions": actions }),
        );
        let answer = done
            .split_once('{')
            .map(|(_, answer)| format!("{{{answer}"));
        answer.map(|answer| serde_json::from_str::<Value>(&answer).unwrap())
    };
    let link = json!({
        "player": 2, "network": "Wi-Fi", "defects": [{ "id": "delay", "amount": 300 }],
    });
    run("network.set_link", link);
    run("network.start_games", json!({ "players": 3 }));
    let mut read = || run("network.read_games", json!({})).unwrap();
    let start = Instant::now();
    let games = loop {
        let read = read();
        let is_late = read["games"][2]["peers"][0]["ping_ms"].as_u64() > Some(500);
        if is_late && read["games"][3]["state"] == "Connected" {
            break read;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "{read}");
    };
    assert_eq!(
        games["links"][1],
        json!({ "delay": 300.0, "jitter": 15.0, "loss": 1.0 })
    );
    assert_eq!(games["links"][0], json!({}));
    assert_eq!(games["games"].as_array().unwrap().len(), 4);
    run("network.control_games", json!({ "order": "Pause" }));
    assert_eq!(read_state(&session), GameState::Paused);

    for (action, settings) in [
        ("network.set_link", json!({ "player": 5 })),
        ("network.set_link", json!({ "network": "Moon" })),
        (
            "network.set_link",
            json!({ "defects": [{ "id": "delay", "amount": -1 }] }),
        ),
        (
            "network.set_link",
            json!({ "defects": [{ "id": "moon", "amount": 1 }] }),
        ),
        ("network.read_messages", json!({ "game": 9 })),
    ] {
        let actions = json!([{ "action": action, "settings": settings }]);
        session.refused("run_actions", json!({ "label": "Non", "actions": actions }));
    }
    let actions = json!([
        { "action": "network.read_messages", "settings": { "count": 3 } },
        { "action": "network.control_games" },
    ]);
    session.get("run_actions", json!({ "label": "Fin", "actions": actions }));
    assert_eq!(read_state(&session), GameState::Stopped);
}

/// What the games that run next to the scene do.
///
/// # Arguments
///
/// * `session` - The AI, with the window.
fn read_state(session: &Session) -> GameState {
    session.window.state().party().state()
}

/// The button of the scene is not there: it would show a game that this workspace does
/// not have. A game sends at every other frame.
///
/// The game of the scene takes the place of the others.
#[test]
fn games_can_be_paused_and_seen_one_frame_at_a_time() {
    let copy = Copy::new();
    let mut window = open_network(&copy);
    assert!(!is_shown(&window, "Lancer"));
    start(&mut window);
    click(&mut window, "Pause");
    assert_eq!(window.state().party().state(), GameState::Paused);
    let sent = |window: &Window| -> u64 {
        let party = window.state().party();
        let world = party.games()[1].world;
        let status = world.resource::<NetworkStatus>();
        let status = status.expect("the game is connected");
        status.peers.values().map(|peer| peer.sent.packets).sum()
    };
    let before = sent(&window);
    window.run_steps(5);
    assert_eq!(sent(&window), before);
    click(&mut window, "Image suivante");
    click(&mut window, "Image suivante");
    let after = sent(&window);
    assert!(
        after == before + 1 || after == before + 2,
        "{before} {after}"
    );
    click(&mut window, "Reprendre");
    assert_eq!(window.state().party().state(), GameState::Running);
    open_workspace(&mut window, "Scène");
    click(&mut window, "Lancer");
    assert!(window.state().party().games().is_empty());
}

/// The rest of the script stays as it was written.
///
/// A name changes wherever it is used.
#[test]
fn blocks_change_the_script_and_can_be_undone() {
    let copy = Copy::new();
    let mut window = open_network(&copy);
    let original = script(&copy, SCRIPT);

    let must_arrive = "doit arriver";
    let boxes = window.get_all_by_role_and_label(Role::CheckBox, must_arrive);
    let place = boxes.map(|it| it.rect().center()).next().unwrap();
    click_at(&mut window, place);
    let changed = script(&copy, SCRIPT);
    assert!(changed.contains("reliable = true"), "{changed}");
    assert!(changed.starts_with("-- Each player moves an object"));
    assert!(changed.ends_with(original.split_once("local speed").unwrap().1));
    undo(&mut window);
    assert_eq!(script(&copy, SCRIPT), original);

    let names = window.get_all_by_role_and_label(Role::TextInput, "Nom du message");
    let place = names.map(|it| it.rect().center()).next().unwrap();
    click_at(&mut window, place);
    press(&mut window, Modifiers::COMMAND, Key::A);
    type_text(&mut window, "walk");
    press(&mut window, Modifiers::NONE, Key::Enter);
    let changed = script(&copy, SCRIPT);
    for part in ["message(\"walk\"", "send(\"walk\"", "on_receive(\"walk\""] {
        assert!(changed.contains(part), "{part} is not in {changed}");
    }
    undo(&mut window);
    assert_eq!(script(&copy, SCRIPT), original);
    no_message(&window);
}

/// A new block goes after those of the same kind, or where it is dropped: here between the
/// first two blocks, found from the words of the second one. A block that is dropped on the
/// list of blocks to add is removed from the script, and can then be added again.
#[test]
fn blocks_are_added_moved_and_removed_with_the_mouse() {
    let copy = Copy::new();
    let mut window = open_network(&copy);
    let original = script(&copy, SCRIPT);

    click(&mut window, "message");
    let changed = script(&copy, SCRIPT);
    let place = changed.find("message(\"message_1\"");
    assert!(place > changed.find("message(\"place\""), "{changed}");
    assert!(place < changed.find("local speed"), "{changed}");
    undo(&mut window);

    let words = window.get_by_label("les jeux se parlent en").rect();
    let from = window
        .get_by_role_and_label(Role::Button, "message")
        .rect()
        .center();
    let to = pos2(words.left(), words.bottom() + 12.0);
    drag(&mut window, from, to);
    let changed = script(&copy, SCRIPT);
    let place = changed.find("message(\"message_1\"");
    assert!(place > changed.find("transport"), "{changed}");
    assert!(place < changed.find("rate(30)"), "{changed}");
    undo(&mut window);

    drag(&mut window, words.left_center(), from);
    assert!(!script(&copy, SCRIPT).contains("transport"));
    click(&mut window, "transport");
    assert!(script(&copy, SCRIPT).contains("transport(\""));
    undo(&mut window);
    undo(&mut window);
    assert_eq!(script(&copy, SCRIPT), original);
    no_message(&window);
}

/// The middle of the first control with this label.
///
/// # Arguments
///
/// * `window` - The window.
/// * `role` - The kind of control.
/// * `label` - What it says.
fn place_of(window: &Window, role: Role, label: &str) -> Pos2 {
    let mut found = window.get_all_by_role_and_label(role, label);
    let first = found.next().expect("it is shown");
    first.rect().center()
}

/// Both changes are undone at once.
#[test]
fn a_value_that_is_being_written_is_kept_when_the_user_clicks_elsewhere() {
    let copy = Copy::new();
    let mut window = open_network(&copy);
    let path = copy.0.path().join(SCRIPT);
    let text = "rate(30)\nmessage(\"a\", { fields = {} })\n";
    std::fs::write(&path, text).unwrap();
    window.run_steps(3);
    let rate = place_of(&window, Role::TextInput, "rate");
    let check = place_of(&window, Role::CheckBox, "doit arriver");
    click_at(&mut window, rate);
    press(&mut window, Modifiers::COMMAND, Key::A);
    type_text(&mut window, "12");
    click_at(&mut window, check);
    let changed = script(&copy, SCRIPT);
    assert!(changed.contains("rate(12)"), "{changed}");
    assert!(changed.contains("reliable = true"), "{changed}");
    undo(&mut window);
    assert_eq!(script(&copy, SCRIPT), text);
}

#[test]
fn a_value_goes_exactly_where_it_is_dropped() {
    let copy = Copy::new();
    let mut window = open_network(&copy);
    let path = copy.0.path().join(SCRIPT);
    let text = "on_join(function(player)\n    log(first * 2)\nend)\n";
    std::fs::write(&path, text).unwrap();
    window.run_steps(3);
    let fields = window.get_all_by_role(Role::TextInput);
    let mut fields = fields.filter(|it| it.value().as_deref() == Some("first"));
    let to = fields.next().expect("it is shown").rect().center();
    drop(fields);
    let from = window.get_by_label("player").rect().center();
    drag(&mut window, from, to);
    assert!(script(&copy, SCRIPT).contains("log(player * 2)"));
    no_message(&window);
}

/// The workspace on another script.
///
/// # Arguments
///
/// * `copy` - The copy of the project.
/// * `text` - The script.
fn open_script(copy: &Copy, text: &str) -> Window {
    let mut window = open_network(copy);
    std::fs::write(copy.0.path().join(SCRIPT), text).unwrap();
    window.run_steps(3);
    window
}

/// The middle of the field that has a text.
///
/// # Arguments
///
/// * `window` - The window.
/// * `text` - What is in the field.
fn field_with(window: &Window, text: &str) -> Pos2 {
    let mut fields = window.get_all_by_role(Role::TextInput);
    let found = fields.find(|it| it.value().as_deref() == Some(text));
    found.expect("it is shown").rect().center()
}

/// Replaces the text of a field, without leaving it.
///
/// # Arguments
///
/// * `window` - The window.
/// * `old` - What is in the field.
/// * `new` - What to write.
fn write_over(window: &mut Window, old: &str, new: &str) {
    let place = field_with(window, old);
    click_at(window, place);
    press(window, Modifiers::COMMAND, Key::A);
    type_text(window, new);
}

/// Opens the menu that replaces the last value of the script.
///
/// # Arguments
///
/// * `window` - The window.
fn open_last_values(window: &mut Window) {
    let menus = window.get_all_by_role_and_label(Role::Button, "Autre valeur");
    let place = menus.last().expect("there is a value").rect().center();
    click_at(window, place);
}

#[test]
fn an_option_of_a_field_is_never_infinite() {
    let copy = Copy::new();
    let field = "{ \"x\", \"fixed\", min = -5 }";
    let text = format!("message(\"a\", {{ fields = {{ {field} }} }})\n");
    let mut window = open_script(&copy, &text);
    for number in ["1/0", "-1/0", "inf"] {
        write_number(&mut window, "min", number);
        assert_eq!(script(&copy, SCRIPT), text, "{number}");
    }
}

/// The text of an option in the script.
///
/// # Arguments
///
/// * `copy` - The copy of the project.
/// * `name` - The name of the option.
fn option_in(copy: &Copy, name: &str) -> String {
    let text = script(copy, SCRIPT);
    let start = format!("{name} = ");
    let (_, value) = text.split_once(&start).expect("the option is written");
    let end = value.find([' ', ',']).expect("the field ends");
    value[..end].to_owned()
}

#[test]
fn a_number_of_bits_is_always_one_that_games_accept() {
    for (kind, least) in [("fixed", "1"), ("rotation", "2")] {
        let copy = Copy::new();
        let field = format!("{{ \"x\", \"{kind}\" }}");
        let text = format!("message(\"a\", {{ fields = {{ {field} }} }})\n");
        let mut window = open_script(&copy, &text);
        window.set_size(vec2(2400.0, 900.0));
        window.run_steps(3);
        let mut drag_by = |distance: f32| {
            let from = place_of(&window, Role::SpinButton, "bits");
            drag(&mut window, from, from + vec2(distance, 0.0));
            option_in(&copy, "bits")
        };
        let bits = drag_by(33.0);
        assert!(bits.parse::<u32>().is_ok(), "{bits}");
        assert_eq!(drag_by(-600.0), least);
        assert_eq!(drag_by(600.0), "32");
        write_number(&mut window, "bits", "12.4");
        assert_eq!(option_in(&copy, "bits"), "12");
    }
}

/// The selected block is the second one, and the first is copied or removed.
#[test]
fn the_menu_of_a_block_does_not_select_another_one() {
    let lines = |numbers: &[u32]| {
        let lines = numbers.iter().map(|it| format!("    log({it})\n"));
        format!(
            "on_join(function(player)\n{}end)\n",
            lines.collect::<String>()
        )
    };
    for (entry, expected) in [
        ("Supprimer", &[2, 3, 4, 0][..]),
        ("Dupliquer", &[1, 1, 2, 3, 4, 0]),
    ] {
        let copy = Copy::new();
        let mut window = open_script(&copy, &lines(&[1, 2, 3, 4]));
        window.set_size(vec2(1440.0, 1800.0));
        window.run_steps(3);
        let words = window.get_all_by_label("dans le journal");
        let places: Vec<_> = words.map(|it| it.rect().center()).collect();
        click_at(&mut window, places[1]);
        for pressed in [true, false] {
            window.event(Event::PointerButton {
                pos: places[0],
                button: PointerButton::Secondary,
                pressed,
                modifiers: Modifiers::NONE,
            });
        }
        window.run_steps(3);
        click(&mut window, entry);
        click(&mut window, "écrire … dans le journal");
        assert_eq!(script(&copy, SCRIPT), lines(expected), "{entry}");
    }
}

/// A variable can be used after it, in the same body.
#[test]
fn a_value_can_be_a_variable_of_its_event() {
    let copy = Copy::new();
    let start = "on_join(function(player)\n    local here = player\n";
    let inside = "    if here then\n        local deep = 1\n    end\n";
    let text = format!("{start}{inside}    log(player)\nend)\n");
    let mut window = open_script(&copy, &text);
    open_last_values(&mut window);
    assert!(is_shown(&window, "here"));
    assert!(!is_shown(&window, "deep"));
    click(&mut window, "here");
    assert!(script(&copy, SCRIPT).contains("log(here)"));

    let place = place_of(&window, Role::Button, "Autre valeur");
    click_at(&mut window, place);
    assert!(is_shown(&window, "Un nombre"));
    assert!(!is_shown(&window, "here"));
}

#[test]
fn a_message_gives_its_values_whatever_its_quotes() {
    for name in ["\"move\"", "'move'"] {
        let copy = Copy::new();
        let message = "message(\"move\", { fields = { { \"x\", \"i8\" } } })";
        let event = format!("on_receive({name}, function(values)\n    log(0)\nend)");
        let mut window = open_script(&copy, &format!("{message}\n{event}\n"));
        open_last_values(&mut window);
        assert!(is_shown(&window, "values.x"), "{name}");
    }
}

/// Checks that the second of two messages keeps its name.
///
/// # Arguments
///
/// * `name` - What the user writes instead.
#[track_caller]
fn refuses_name(name: &str) {
    let messages = "message(\"a\", { fields = {} })\nmessage(\"b\", { fields = {} })\n";
    let uses = "on_join(function(player)\n    send(\"a\", {})\n    send(\"b\", {})\nend)\n";
    let text = format!("{messages}{uses}");
    let copy = Copy::new();
    let mut window = open_script(&copy, &text);
    write_over(&mut window, "b", name);
    press(&mut window, Modifiers::NONE, Key::Enter);
    assert_eq!(script(&copy, SCRIPT), text, "{name}");
}

#[test]
fn a_message_never_takes_the_name_of_another_one() {
    refuses_name("a");
}

/// Declares a message that blocks show as code, since a comment is inside.
///
/// # Arguments
///
/// * `name` - The name of the message.
fn message_as_code(name: &str) -> String {
    format!("message(\"{name}\", {{ fields = {{\n    {{ \"x\", \"f32\" }}, -- position\n}} }})\n")
}

#[test]
fn a_message_never_takes_the_name_of_one_that_is_shown_as_code() {
    let copy = Copy::new();
    let message = "message(\"a\", { fields = {} })\n";
    let event = "on_join(function(player)\n    send(\"a\", {})\n    send(\"b\", {})\nend)\n";
    let text = format!("{message}{}{event}", message_as_code("b"));
    let mut window = open_script(&copy, &text);
    write_over(&mut window, "a", "b");
    press(&mut window, Modifiers::NONE, Key::Enter);
    assert_eq!(script(&copy, SCRIPT), text);
}

#[test]
fn a_new_message_never_has_the_name_of_one_that_is_shown_as_code() {
    let copy = Copy::new();
    let mut window = open_script(&copy, &message_as_code("message_1"));
    click(&mut window, "message");
    let changed = script(&copy, SCRIPT);
    assert!(changed.contains("message(\"message_2\""), "{changed}");
}

/// Blocks would show the message as code.
#[test]
fn a_message_has_no_quote_or_backslash_in_its_name() {
    refuses_name("say \"hi\"");
    refuses_name("b\\c");
}

/// Nobody can tell which of them the rest of the script is about.
#[test]
fn a_message_declared_twice_changes_its_name_alone() {
    let copy = Copy::new();
    let message = "message(\"a\", { fields = {} })\n";
    let event = "on_join(function(player)\n    send(\"a\", {})\nend)\n";
    let mut window = open_script(&copy, &format!("{message}{message}{event}"));
    write_over(&mut window, "a", "b");
    press(&mut window, Modifiers::NONE, Key::Enter);
    let changed = script(&copy, SCRIPT);
    assert!(changed.contains("message(\"b\""), "{changed}");
    assert!(changed.ends_with(&format!("{message}{event}")), "{changed}");
}

#[test]
fn a_message_also_declared_in_code_changes_its_name_alone() {
    let copy = Copy::new();
    let message = "message(\"a\", { fields = {} })\n";
    let event = "on_join(function(player)\n    send(\"a\", {})\nend)\n";
    let rest = format!("{}{event}", message_as_code("a"));
    let mut window = open_script(&copy, &format!("{message}{rest}"));
    write_over(&mut window, "a", "b");
    press(&mut window, Modifiers::NONE, Key::Enter);
    let changed = script(&copy, SCRIPT);
    assert!(changed.contains("message(\"b\""), "{changed}");
    assert!(changed.ends_with(&rest), "{changed}");
}

#[test]
fn a_value_that_is_being_written_never_goes_in_a_script_that_changed_meanwhile() {
    let copy = Copy::new();
    let event = |lines: &str| format!("on_join(function(player)\n{lines}end)\n");
    let mut window = open_script(&copy, &event("    log(1)\n    log(2)\n"));
    write_over(&mut window, "1", "9");
    let changed = event("    log(7)\n    log(1)\n    log(2)\n");
    std::fs::write(copy.0.path().join(SCRIPT), &changed).unwrap();
    window.run_steps(3);
    click_at(&mut window, FIRST);
    assert_eq!(script(&copy, SCRIPT), changed);
    no_message(&window);
}

#[test]
fn a_value_can_be_written_right_after_another_one() {
    let copy = Copy::new();
    let event = |lines: &str| format!("on_join(function(player)\n{lines}end)\n");
    let mut window = open_script(&copy, &event("    log(1)\n    log(2)\n"));
    write_over(&mut window, "1", "8");
    write_over(&mut window, "2", "9");
    press(&mut window, Modifiers::NONE, Key::Enter);
    let expected = event("    log(8)\n    log(9)\n");
    assert_eq!(script(&copy, SCRIPT), expected);
}

/// An action has to be in an event. The window is high enough to show every block.
#[test]
fn an_action_goes_in_the_event_that_was_just_added() {
    let copy = Copy::new();
    let mut window = open_network(&copy);
    let path = copy.0.path().join(SCRIPT);
    std::fs::write(&path, "rate(30)\n").unwrap();
    window.set_size(vec2(1440.0, 1800.0));
    window.run_steps(3);
    let action = "écrire … dans le journal";
    click(&mut window, action);
    assert_eq!(script(&copy, SCRIPT), "rate(30)\n");
    assert!(window.query_by_label_contains("un événement").is_some());
    click(&mut window, "quand un joueur arrive");
    click(&mut window, action);
    let expected = "rate(30)\non_join(function(player)\n    log(0)\nend)\n";
    assert_eq!(script(&copy, SCRIPT), expected);
    no_message(&window);
}

#[test]
fn what_is_written_in_lua_does_not_erase_the_work_of_another_program() {
    let copy = Copy::new();
    let mut window = open_network(&copy);
    let path = copy.0.path().join(SCRIPT);
    std::fs::write(&path, "rate(1)").unwrap();
    window.run_steps(3);
    choose_in(&mut window, "Montrer en", "Lua");
    let write_mine = |window: &mut Window| {
        let code = window.get_by_role(Role::MultilineTextInput);
        let place = code.rect().center_top() + vec2(0.0, 30.0);
        click_at(window, place);
        press(window, Modifiers::COMMAND, Key::A);
        type_text(window, "rate(2)");
        std::fs::write(&path, "rate(3)").unwrap();
        window.run_steps(2);
        click_at(window, FIRST);
        window.run_steps(2);
        assert_eq!(script(&copy, SCRIPT), "rate(3)");
        let code = window.get_by_role(Role::MultilineTextInput);
        assert_eq!(code.value().as_deref(), Some("rate(2)"));
    };
    write_mine(&mut window);
    click(&mut window, "Reprendre le fichier");
    let code = window.get_by_role(Role::MultilineTextInput);
    assert_eq!(code.value().as_deref(), Some("rate(3)"));
    std::fs::write(copy.0.path().join(SCRIPT), "rate(1)  ").unwrap();
    window.run_steps(3);
    write_mine(&mut window);
    click(&mut window, "L’écrire");
    window.run_steps(2);
    assert_eq!(script(&copy, SCRIPT), "rate(2)");
    assert!(!is_shown(&window, "L’écrire"));
}

/// The game of the scene has its own undo, which goes away with it. What was being written when
/// an AI started it waits until it stops, and can then be undone.
#[test]
fn the_protocol_waits_for_the_end_of_the_game_of_the_scene() {
    let copy = Copy::new();
    let mut window = open_network(&copy);
    let path = copy.0.path().join(SCRIPT);
    let read = || std::fs::read_to_string(&path).unwrap();
    let original = read();
    choose_in(&mut window, "Montrer en", "Lua");
    let code = window.get_by_role(Role::MultilineTextInput);
    let place = code.rect().center_top() + vec2(0.0, 30.0);
    click_at(&mut window, place);
    press(&mut window, Modifiers::COMMAND, Key::A);
    type_text(&mut window, "rate(2)");

    let mut session = Session::of(copy, window);
    session.get("control_game", json!({ "action": "start" }));
    session.window.run_steps(3);
    let notice = "Arrêtez le jeu pour le modifier.";
    assert!(session.window.query_by_label(notice).is_some());
    let code = session.window.get_by_role(Role::MultilineTextInput);
    assert_eq!(code.value().as_deref(), Some("rate(2)"));
    assert_eq!(read(), original);

    session.get("control_game", json!({ "action": "stop" }));
    session.window.run_steps(3);
    assert_eq!(read(), "rate(2)");
    undo(&mut session.window);
    assert_eq!(read(), original);
}

/// What was not written still waits for its own file.
#[test]
fn a_text_that_was_refused_never_goes_in_the_file_of_another_scene() {
    let copy = Copy::new();
    let mut window = open_network(&copy);
    let path = |name: &str| copy.0.path().join(name);
    let scene = script(&copy, "scenes/network.scene");
    let other = scene.replace(SCRIPT, "network/other.lua");
    std::fs::write(path("scenes/other.scene"), other).unwrap();
    std::fs::write(path("network/other.lua"), "rate(7)").unwrap();
    choose_in(&mut window, "Montrer en", "Lua");
    let text = |window: &Window| window.get_by_role(Role::MultilineTextInput).value();
    let code = window.get_by_role(Role::MultilineTextInput);
    let place = code.rect().center_top() + vec2(0.0, 30.0);
    click_at(&mut window, place);
    press(&mut window, Modifiers::COMMAND, Key::A);
    type_text(&mut window, "rate(2)");
    std::fs::write(path(SCRIPT), "rate(3)").unwrap();
    click_at(&mut window, FIRST);
    window.run_steps(2);
    assert!(is_shown(&window, "L’écrire"));

    let open = |window: &mut Window, scene: &str| {
        window.state_mut().open_scene(Path::new(scene)).unwrap();
        window.run_steps(3);
    };
    open(&mut window, "scenes/other.scene");
    assert_eq!(text(&window).as_deref(), Some("rate(7)"));
    assert!(!is_shown(&window, "L’écrire"));
    click_at(&mut window, place);
    press(&mut window, Modifiers::COMMAND, Key::Z);
    click_at(&mut window, FIRST);
    window.run_steps(2);
    assert_eq!(script(&copy, "network/other.lua"), "rate(7)");

    open(&mut window, "scenes/network.scene");
    assert_eq!(text(&window).as_deref(), Some("rate(2)"));
    assert_eq!(script(&copy, SCRIPT), "rate(3)");
    click(&mut window, "L’écrire");
    window.run_steps(2);
    assert_eq!(script(&copy, SCRIPT), "rate(2)");
    assert_eq!(script(&copy, "network/other.lua"), "rate(7)");
}

#[test]
fn another_scene_stops_the_games() {
    let copy = Copy::new();
    let mut window = open_network(&copy);
    start(&mut window);
    let scene = Path::new("scenes/start.scene");
    window.state_mut().open_scene(scene).unwrap();
    assert!(window.state().party().games().is_empty());
}

/// The text is written in the file once the user leaves it. The test clicks near the top of
/// the text, since its end is out of the window.
///
/// Another program then breaks the file, and repairs it.
#[test]
fn the_same_script_can_be_written_in_lua() {
    let copy = Copy::new();
    let mut window = open_network(&copy);
    choose_in(&mut window, "Montrer en", "Lua");
    let code = window.get_by_role(Role::MultilineTextInput);
    assert_eq!(code.value(), Some(script(&copy, SCRIPT)));
    let place = code.rect().center_top() + vec2(0.0, 30.0);
    click_at(&mut window, place);
    press(&mut window, Modifiers::COMMAND, Key::A);
    type_text(&mut window, "transport \"tcp\" -- slow but sure\nrate(12)");
    assert!(script(&copy, SCRIPT).contains("udp"));
    click_at(&mut window, FIRST);
    let written = "transport \"tcp\" -- slow but sure\nrate(12)";
    assert_eq!(script(&copy, SCRIPT), written);

    choose_in(&mut window, "Montrer en", "Blocs");
    let transport = window.get_by_role_and_label(Role::ComboBox, "Transport");
    assert_eq!(transport.value().as_deref(), Some("TCP"));

    let path = copy.0.path().join(SCRIPT);
    std::fs::write(&path, "rate(12)\nrate(").unwrap();
    window.run_steps(3);
    assert!(window.query_by_label_contains("Ligne 2").is_some());
    std::fs::write(&path, "rate(20)").unwrap();
    window.run_steps(3);
    assert!(window.query_by_label("fois par seconde").is_some());
}

#[test]
fn a_scene_gets_a_protocol() {
    let copy = Copy::new();
    let mut window = copy.open();
    open_workspace(&mut window, "Réseau");
    click(&mut window, "Créer un protocole");
    let text = script(&copy, "network/game.lua");
    assert!(text.contains("transport"));
    start(&mut window);
    click(&mut window, "Arrêter");
    undo(&mut window);
    assert!(!copy.0.path().join("network/game.lua").exists());
    assert!(is_shown(&window, "Créer un protocole"));
    no_message(&window);
}

/// Clicks on a field that opens a list, then on a line of the list.
///
/// # Arguments
///
/// * `window` - The window.
/// * `menu` - What the field is called.
/// * `item` - What the line says.
fn choose_in(window: &mut Window, menu: &str, item: &str) {
    let menu = window.get_by_role_and_label(Role::ComboBox, menu);
    menu.click();
    window.run_steps(3);
    click(window, item);
}

/// Drags the mouse.
///
/// # Arguments
///
/// * `window` - The window.
/// * `from` - Where it is pressed.
/// * `to` - Where it is released.
fn drag(window: &mut Window, from: Pos2, to: Pos2) {
    window.hover_at(from);
    window.drag_at(from);
    window.run_steps(1);
    for step in 1..=4 {
        window.hover_at(from.lerp(to, step as f32 / 4.0));
        window.run_steps(1);
    }
    window.drop_at(to);
    window.run_steps(3);
}

/// The files that these games would read do not have it.
#[test]
fn games_have_what_is_not_saved_yet() {
    const MESH: &str = "meshes/New.mesh";
    const MATERIAL: &str = "materials/New.material";
    let copy = Copy::new();
    let mut window = open_network(&copy);
    let world = window.state_mut().world_mut();
    let material = Material {
        roughness: 0.125,
        ..Material::default()
    };
    let material = PutMaterial {
        path: MATERIAL.to_owned(),
        material: Some(material),
    };
    Box::new(material).apply(world).unwrap();
    let mesh = ReplaceMesh::new(MESH, mesh_testing::cube());
    Box::new(mesh).apply(world).unwrap();
    let path = MESH.to_owned();
    world.spawn(EditableMesh { path }).unwrap();
    start(&mut window);

    for game in window.state().party().games() {
        let assets = game.world.resource::<Assets>().unwrap();
        let mesh = assets.get::<StoredMesh>(MESH).expect("the mesh is there");
        assert_eq!(mesh.0.count(Domain::Face), 6);
        let material = assets.get::<Material>(MATERIAL);
        assert_eq!(material.expect("the material is there").roughness, 0.125);
    }
}

/// The editor shows a clip that the games do not play. It still shows it once they run.
#[test]
fn the_games_start_without_what_the_editor_previews() {
    let copy = Copy::new();
    let mut window = open_network(&copy);
    let player = find(window.state().world(), "Player 1");
    let height = |window: &Window| {
        let place = window.state().world().get::<Transform>(player);
        place.expect("it has a place").translation.y
    };
    assert_eq!(height(&window), 0.0);
    let up = Moves::Linear(vec![Vec3::Y * 4.0; 2]);
    let track = Track {
        bone: "player".to_owned(),
        translation: Values::new(vec![0.0, 1.0], up),
        ..Track::default()
    };
    let clip = Clip {
        seconds: 1.0,
        tracks: vec![track],
    };
    let world = window.state_mut().world_mut();
    world
        .resource_mut::<Assets>()
        .unwrap()
        .insert("up#animation/Up", clip);
    let bone = Bone {
        name: "player".to_owned(),
    };
    world.insert(player, bone).unwrap();
    let still = ClipPlayer {
        clip: "up#animation/Up".to_owned(),
        is_playing: false,
        ..ClipPlayer::default()
    };
    world.insert(player, still).unwrap();
    open_workspace(&mut window, "Animation");
    window.run_steps(2);
    open_workspace(&mut window, "Réseau");
    assert_eq!(height(&window), 4.0, "the clip is not shown");
    click(&mut window, "Lancer les jeux");
    let games = places(&window, "Player 1");
    assert!(!games.is_empty());
    assert!(games.iter().all(|place| place.y == 0.0), "{games:?}");
    assert_eq!(height(&window), 4.0, "the clip is not shown anymore");
}
