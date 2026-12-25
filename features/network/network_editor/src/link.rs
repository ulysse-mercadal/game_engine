//! Starts the games, and simulates the network between them.

use crate::file::SceneScript;
use editor_api::egui::{Id, Rect, RichText, ScrollArea, Sense, Ui};
use editor_api::ui_kit::{
    Button, ButtonKind, Icon, Number, Property, Theme, caption, choice, icon_button, number,
    section, size, tr, tr_with,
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
                section(ui, id, server.name, 0.0, |ui| show_status(ui, server, None));
            }
            let count = match running {
                0 => self.players,
                games => games - 1,
            };
            for player in 0..count {
                let id = Id::unique("network.player").with(player);
                section(ui, id, &player_name(player), 0.0, |ui| {
                    if let Some(game) = ctx.party.games().get(player + 1) {
                        show_status(ui, game, ctx.party.games().first());
                    }
                    ui.push_id(player, |ui| self.conditions(ui, player, &effects, ctx));
                });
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
        for effect in effects {
            let amount = conditions.amounts.get(effect.id).copied().unwrap_or(0.0);
            let options = Number {
                unit: effect.unit,
                decimals: 0,
                speed: f64::from(effect.largest) / 400.0,
                step: None,
                range: 0.0..=f64::from(effect.largest),
                has_gauge: true,
            };
            let property = Property::new(&effect.label).changed(amount > 0.0);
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
        if *conditions != before && !ctx.party.games().is_empty() {
            self.apply(player, ctx);
        }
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

/// How a game is doing. `server` is the one that it should look like.
fn show_status(ui: &mut Ui, game: &PartyGame, server: Option<&PartyGame>) {
    let theme = Theme::of(ui);
    let Some(status) = game.world.resource::<NetworkStatus>() else {
        return;
    };
    let (text, color) = match &status.state {
        LinkState::Off => (tr("Starting…"), theme.muted),
        LinkState::Connecting => (tr("Connecting…"), theme.warning),
        LinkState::Connected => (tr("Connected"), theme.green_text),
        LinkState::Listening => (tr("Waits for players and answers them"), theme.green_text),
        LinkState::Failed(reason) => (&**reason, theme.error),
    };
    line(ui, tr("State"), RichText::new(text).color(color));
    match server {
        Some(server) => {
            if let Some(peer) = status.peers.values().next() {
                show_link(ui, peer);
            }
            if status.state == LinkState::Connected {
                show_gap(ui, game.world, server.world);
            }
        }
        None => {
            line(ui, tr("Address"), RichText::new(&status.address));
            line(
                ui,
                tr("Players"),
                RichText::new(status.peers.len().to_string()),
            );
        }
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

fn line(ui: &mut Ui, label: &str, text: RichText) {
    Property::new(label).show(ui, |ui| {
        ui.centered_and_justified(|ui| ui.label(text));
    });
}

fn show_link(ui: &mut Ui, peer: &PeerStatus) {
    let ping = peer.ping.map_or("—".to_owned(), |ping| {
        format!("{:.0} ms", ping.as_secs_f64() * 1000.0)
    });
    line(ui, tr("Ping"), RichText::new(ping));
    if let Some(loss) = peer.loss {
        let loss = format!("{:.0} %", loss * 100.0);
        line(ui, tr("Lost"), RichText::new(loss));
    }
    let rates = [peer.sent.rate, peer.received.rate].map(|rate| format!("{:.1}", rate / 1024.0));
    let rates = format!("↑ {} ↓ {} {}", rates[0], rates[1], tr("KB/s"));
    line(ui, tr("Traffic"), RichText::new(rates));
}

/// Tells which object is the farthest from where the server says.
fn show_gap(ui: &mut Ui, game: WorldView, server: WorldView) {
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
    let text = match widest {
        Some((gap, name)) if gap > 0.0005 => format!("{gap:.3} m ({name})"),
        _ => tr("None").to_owned(),
    };
    line(ui, tr("Gap"), RichText::new(text));
}
