//! Starts the games, and simulates the network between them.

use crate::file::SceneScript;
use editor_api::egui::{Color32, Id, Rect, ScrollArea, Sense, Ui};
use editor_api::ui_kit::{
    Block, Button, ButtonKind, Fold, Icon, Number, Property, Reading, SEPARATOR, Theme, caption,
    choice, icon_button, number, readings, size, tr, tr_with,
};
use editor_api::{GameState, Panel, PanelContext, PartyGame, PartyMember, WorldView};
use engine_api::ecs::{Resource, SceneNumber, World};
use engine_api::{Command, CommandError, Extensions, Launch};
use network_editor_types::{EffectLooks, LinkPresets};
use network_types::{
    LinkConditions, LinkEffects, LinkState, NetworkStatus, PeerStatus, WantedPlayer,
};
use scene_types::{Name, Transform};
use std::collections::HashMap;
use std::net::{Ipv4Addr, TcpListener, UdpSocket};

const MOST_PLAYERS: usize = 4;
/// Another program can take a port between two looks.
const PORT_TRIES: usize = 20;

pub struct LinkPanel {
    script: SceneScript,
    players: usize,
    /// Of the link of each player.
    conditions: Vec<LinkConditions>,
    /// Why the games did not start.
    problem: Option<String>,
}

impl Default for LinkPanel {
    fn default() -> Self {
        Self {
            script: SceneScript::default(),
            players: 2,
            conditions: vec![LinkConditions::default(); MOST_PLAYERS],
            problem: None,
        }
    }
}

/// A defect of the link that the user can set.
struct Effect {
    id: &'static str,
    order: i32,
    largest: f32,
    label: String,
    help: &'static str,
    unit: &'static str,
}

impl Panel for LinkPanel {
    fn title(&self) -> &str {
        "Connection"
    }

    fn icon(&self) -> Icon {
        Icon::Link
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let has_script = self.script.refresh(ctx.world);
        self.buttons(ui, has_script, ctx);
        ScrollArea::vertical().show(ui, |ui| {
            if ctx.party.state() == GameState::Stopped {
                self.players(ui);
            }
            if let Some(problem) = &self.problem {
                ui.colored_label(Theme::of(ui).error, problem);
            }
            let effects = effects(ctx);
            let running = ctx.party.games().len();
            if let Some(server) = ctx.party.games().first() {
                let id = Id::unique("network.server");
                Block::new(id, Icon::World, server.name).show(ui, |ui| show_server(ui, server));
                ui.add_space(6.0);
            }
            let count = match running {
                0 => self.players,
                games => games - 1,
            };
            for player in 0..count {
                let id = Id::unique("network.player").with(player);
                let name = player_name(player);
                let mut block = Block::new(id, Icon::StartPoint, &name);
                let game = ctx.party.games().get(player + 1);
                let status = game.and_then(|game| game.world.resource::<NetworkStatus>());
                if let Some((text, color)) = status.map(|status| state_of(ui, &status)) {
                    block = block.status(text, color);
                }
                block.show(ui, |ui| {
                    if let Some(game) = ctx.party.games().get(player + 1) {
                        show_player(ui, game, ctx.party.games().first());
                    }
                    ui.push_id(player, |ui| self.conditions(ui, player, &effects, ctx));
                });
                ui.add_space(6.0);
            }
        });
    }
}

fn player_name(player: usize) -> String {
    tr_with("Player {number}", &[("number", &(player + 1))])
}

impl LinkPanel {
    /// Starts and stops the games.
    fn buttons(&mut self, ui: &mut Ui, has_script: bool, ctx: &mut PanelContext) {
        let state = ctx.party.state();
        let problem = if !has_script {
            Some(tr("The scene has no protocol yet"))
        } else if ctx.game != GameState::Stopped {
            Some(tr("Stop the game of the scene first"))
        } else {
            None
        };
        ui.horizontal(|ui| {
            if state == GameState::Stopped {
                let start = Button::new(tr("Start the games")).icon(Icon::Play);
                let start = start.kind(ButtonKind::Main);
                let start = ui.add_enabled_ui(problem.is_none(), |ui| start.show(ui));
                let start = start.inner;
                if start.clicked() {
                    self.start(ctx);
                }
                if let Some(problem) = problem {
                    start.on_disabled_hover_text(problem);
                }
                return;
            }
            let stop = Button::new(tr("Stop")).icon(Icon::Stop);
            if stop.kind(ButtonKind::Main).show(ui).clicked() {
                ctx.party.stop();
            }
            if icon_button(ui, Icon::Restart, tr("Start again")).clicked() {
                self.start(ctx);
            }
            let is_paused = state == GameState::Paused;
            let (icon, name) = match is_paused {
                true => (Icon::Play, tr("Resume")),
                false => (Icon::Pause, tr("Pause")),
            };
            if icon_button(ui, icon, name).clicked() {
                ctx.party.pause(!is_paused);
            }
            if icon_button(ui, Icon::NextFrame, tr("Next frame")).clicked() {
                ctx.party.step();
            }
        });
        if let Some(problem) = problem.filter(|_| state == GameState::Stopped) {
            caption(ui, problem);
        }
    }

    fn players(&mut self, ui: &mut Ui) {
        let options = Number {
            decimals: 0,
            speed: 0.05,
            step: Some(1.0),
            range: 1.0..=MOST_PLAYERS as f64,
            ..Number::default()
        };
        let label = tr("Players");
        let (edited, _) =
            Property::new(label).show(ui, |ui| number(ui, label, self.players as f64, &options));
        if let Some(edited) = edited {
            self.players = edited.value as usize;
        }
    }

    fn start(&mut self, ctx: &mut PanelContext) {
        self.problem = None;
        let Some(port) = free_port() else {
            self.problem = Some(tr("No port of this computer is free").to_owned());
            return;
        };
        let address = format!("{}:{port}", Ipv4Addr::LOCALHOST);
        let server = PartyMember {
            name: tr("Server").to_owned(),
            launch: Launch::Host(address.clone()),
        };
        let players = (0..self.players).map(|player| PartyMember {
            name: player_name(player),
            launch: Launch::Join(address.clone()),
        });
        ctx.party
            .start(std::iter::once(server).chain(players).collect());
        for player in 0..self.players {
            self.apply(player, ctx);
            // The first one to join is not always the first one of the list.
            let wanted = WantedPlayer(player as u32 + 1);
            ctx.party.change(player + 1, SetResource(wanted));
        }
    }

    /// Gives its link to the game of a player.
    fn apply(&self, player: usize, ctx: &mut PanelContext) {
        let conditions = self.conditions[player].clone();
        ctx.party.change(player + 1, SetResource(conditions));
    }

    fn conditions(
        &mut self,
        ui: &mut Ui,
        player: usize,
        effects: &[Effect],
        ctx: &mut PanelContext,
    ) {
        let conditions = &mut self.conditions[player];
        let before = conditions.clone();
        let presets = ctx.extensions.get::<LinkPresets>();
        let presets = presets.filter_map(|it| {
            it.call(|it| {
                let amounts = it.amounts.iter().map(|(id, it)| ((*id).to_owned(), *it));
                (tr(it.label), amounts.collect())
            })
        });
        let presets: Vec<(&str, _)> = presets.collect();
        let labels: Vec<_> = presets.iter().map(|(label, _)| *label).collect();
        let current = presets.iter().position(|(_, it)| *it == conditions.amounts);
        let current = current.map_or(tr("Custom"), |it| labels[it]);
        let label = tr("Network");
        let (chosen, _) =
            Property::new(label).show(ui, |ui| choice(ui, label, Some(current), &labels));
        if let Some(chosen) = chosen {
            conditions.amounts.clone_from(&presets[chosen].1);
        }
        let summary = defects_summary(effects, conditions);
        let group = Fold::new(ui.scope_id().with("defects"), tr("Simulated defects"));
        group.closed(&summary).show(ui, |ui| {
            effects
                .iter()
                .for_each(|effect| defect(ui, effect, conditions));
        });
        if *conditions != before && !ctx.party.games().is_empty() {
            self.apply(player, ctx);
        }
    }
}

/// The line of a defect.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `effect` - The defect.
/// * `conditions` - How strong each one is. The user can change it.
fn defect(ui: &mut Ui, effect: &Effect, conditions: &mut LinkConditions) {
    let amount = conditions.amounts.get(effect.id).copied().unwrap_or(0.0);
    let options = Number {
        unit: effect.unit,
        decimals: 0,
        speed: f64::from(effect.largest) / 400.0,
        step: None,
        range: 0.0..=f64::from(effect.largest),
        has_gauge: true,
    };
    let property = Property::new(&effect.label)
        .changed(amount > 0.0)
        .indent(size::INDENT);
    let line = ui.scope(|ui| {
        let amount = f64::from(amount);
        property.show(ui, |ui| number(ui, &effect.label, amount, &options))
    });
    show_help(ui, line.response.rect, effect);
    let (edited, is_reset) = line.inner;
    if is_reset {
        conditions.amounts.remove(effect.id);
    } else if let Some(edited) = edited {
        let amount = edited.value as f32;
        conditions.amounts.insert(effect.id.to_owned(), amount);
        conditions.amounts.retain(|_, amount| *amount > 0.0);
    }
}

/// The defects that a link has, for when they are not shown.
///
/// # Arguments
///
/// * `effects` - Every defect, in order.
/// * `conditions` - How strong each one is.
fn defects_summary(effects: &[Effect], conditions: &LinkConditions) -> String {
    let texts = effects.iter().filter_map(|effect| {
        let amount = conditions.amounts.get(effect.id)?;
        (*amount > 0.0).then(|| format!("{amount:.0} {}", effect.unit))
    });
    let texts: Vec<_> = texts.collect();
    match texts.is_empty() {
        true => tr("None").to_owned(),
        false => texts.join(SEPARATOR),
    }
}

/// Over the label of a defect.
fn show_help(ui: &Ui, line: Rect, effect: &Effect) {
    if !effect.help.is_empty() {
        let label = line.with_max_x(line.left() + size::LABEL);
        let id = Id::unique("network.help").with((effect.id, line.top() as i32));
        ui.interact(label, id, Sense::hover())
            .on_hover_text(tr(effect.help));
    }
}

fn effects(ctx: &PanelContext) -> Vec<Effect> {
    let Some(engine) = ctx.world.resource::<Extensions>() else {
        return Vec::new();
    };
    let effects = engine.get::<LinkEffects>().filter_map(|effect| {
        let (id, order, largest) = effect.call(|it| (it.id(), it.order(), it.largest()))?;
        let mut looks = ctx.extensions.get::<EffectLooks>();
        let look = looks.find_map(|it| it.call(|it| (it.id == id).then(|| it.clone())).flatten());
        Some(Effect {
            id,
            order,
            largest,
            label: look.as_ref().map_or(id, |it| tr(it.label)).to_owned(),
            help: look.as_ref().map_or("", |it| it.help),
            unit: look.as_ref().map_or("", |it| it.unit),
        })
    });
    let mut effects: Vec<_> = effects.collect();
    effects.sort_by_key(|effect| (effect.order, effect.id));
    effects
}

/// A port that no program uses, whatever the transport.
fn free_port() -> Option<u16> {
    let try_one = || {
        let first = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
        let port = first.local_addr().ok()?.port();
        UdpSocket::bind((Ipv4Addr::LOCALHOST, port)).ok()?;
        Some(port)
    };
    (0..PORT_TRIES).find_map(|_| try_one())
}

struct SetResource<R>(R);

impl<R: Resource + Default> Command for SetResource<R> {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let before = world.insert_resource(self.0);
        Ok(Box::new(Self(before.unwrap_or_default())))
    }
}

/// How the link of a game is doing, in a few words, and the color that goes with it.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `status` - What the game says about its link.
fn state_of(ui: &Ui, status: &NetworkStatus) -> (&'static str, Color32) {
    let theme = Theme::of(ui);
    match &status.state {
        LinkState::Off => (tr("Starting…"), theme.muted),
        LinkState::Connecting => (tr("Connecting…"), theme.warning),
        LinkState::Connected => (tr("Connected"), theme.green_text),
        LinkState::Listening => (tr("Waits and answers"), theme.green_text),
        LinkState::Failed(_) => (tr("Failed"), theme.error),
    }
}

/// What went wrong, below the readings of a game.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `status` - What the game says about its link.
fn show_problems(ui: &mut Ui, status: &NetworkStatus) {
    let theme = Theme::of(ui);
    if let LinkState::Failed(reason) = &status.state {
        ui.colored_label(theme.error, &**reason);
    }
    for problem in status.problems.iter().rev().take(4) {
        let color = if problem.is_error {
            theme.error
        } else {
            theme.secondary
        };
        ui.colored_label(color, &problem.text);
    }
}

/// How the game that the others join is doing.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `game` - The game.
fn show_server(ui: &mut Ui, game: &PartyGame) {
    let Some(status) = game.world.resource::<NetworkStatus>() else {
        return;
    };
    let all = [
        Reading::new(tr("Address"), &*status.address),
        Reading::new(tr("Players"), status.peers.len().to_string()),
        Reading::new(tr("State"), state_of(ui, &status).0),
    ];
    readings(ui, &all);
    show_problems(ui, &status);
}

/// How the game of a player is doing.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `game` - The game.
/// * `server` - The one that it should look like.
fn show_player(ui: &mut Ui, game: &PartyGame, server: Option<&PartyGame>) {
    let Some(status) = game.world.resource::<NetworkStatus>() else {
        return;
    };
    let mut all = Vec::new();
    if let Some(peer) = status.peers.values().next() {
        all.extend(link_readings(peer));
    }
    if let Some(server) = server
        && status.state == LinkState::Connected
    {
        all.push(gap(game.world, server.world));
    }
    if !all.is_empty() {
        readings(ui, &all);
    }
    show_problems(ui, &status);
}

/// How good a link is, and how much goes through it.
///
/// # Arguments
///
/// * `peer` - What the game knows about the other end.
fn link_readings(peer: &PeerStatus) -> [Reading<'static>; 3] {
    let ping = peer.ping.map_or("—".to_owned(), |ping| {
        format!("{:.0} ms", ping.as_secs_f64() * 1000.0)
    });
    let loss = peer.loss;
    let loss = loss.map_or("—".to_owned(), |loss| format!("{:.0} %", loss * 100.0));
    let rates = [peer.sent.rate, peer.received.rate].map(|rate| format!("{:.1}", rate / 1024.0));
    [
        Reading::new(tr("Ping"), ping),
        Reading::new(tr("Lost"), loss),
        Reading::new(tr("Traffic, KB/s"), format!("↑{} ↓{}", rates[0], rates[1])),
    ]
}

/// How far an object is from where the server says, for the farthest one.
///
/// # Arguments
///
/// * `game` - The game of a player.
/// * `server` - The one that it should look like.
fn gap(game: WorldView, server: WorldView) -> Reading<'static> {
    let objects = server.query::<(&SceneNumber, &Transform)>();
    let there: HashMap<_, _> = objects
        .iter()
        .map(|(number, transform)| (number.0, transform.translation))
        .collect();
    let objects = game.query::<(&SceneNumber, &Transform, &Name)>();
    let objects = objects.iter();
    let gaps = objects.filter_map(|(number, transform, name)| {
        let gap = there.get(&number.0)?.distance(transform.translation);
        Some((gap, name.0.clone()))
    });
    let widest = gaps.max_by(|a, b| a.0.total_cmp(&b.0));
    match widest {
        Some((gap, name)) if gap > 0.0005 => {
            Reading::new(tr("Gap"), format!("{gap:.3} m")).help(name)
        }
        _ => Reading::new(tr("Gap"), tr("None")),
    }
}
