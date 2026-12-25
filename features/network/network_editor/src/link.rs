//! Starts the games, and simulates the network between them.

use crate::trial::{
    ControlGames, Defect, Effect, MOST_PLAYERS, Order, SetLink, StartGames, Trial, effects,
    player_name, presets, problem, widest_gap,
};
use editor_api::egui::{Color32, Id, Rect, ScrollArea, Sense, Ui};
use editor_api::ui_kit::{
    Block, Button, ButtonKind, Fold, Icon, Number, Property, Reading, SEPARATOR, Theme, caption,
    choice, icon_button, number, readings, size, tr,
};
use editor_api::{GameState, Panel, PanelContext, PartyGame, WorldView};
use network_types::{LinkConditions, LinkState, NetworkStatus, PeerStatus};

pub struct LinkPanel;

impl Panel for LinkPanel {
    fn title(&self) -> &str {
        "Connection"
    }

    fn icon(&self) -> Icon {
        Icon::Link
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        buttons(ui, ctx);
        ScrollArea::vertical().show(ui, |ui| {
            if ctx.party.state() == GameState::Stopped {
                players(ui, ctx);
            }
            let effects = effects(ctx.world, ctx.extensions);
            let running = ctx.party.games().len();
            if let Some(server) = ctx.party.games().first() {
                let id = Id::unique("network.server");
                Block::new(id, Icon::World, server.name).show(ui, |ui| show_server(ui, server));
                ui.add_space(6.0);
            }
            let count = match running {
                0 => ctx.session.get_or_default::<Trial>().players,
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
                    ui.push_id(player, |ui| conditions(ui, player, &effects, ctx));
                });
                ui.add_space(6.0);
            }
        });
    }
}

/// Starts and stops the games.
///
/// # Arguments
///
/// * `ui` - Where the panel is drawn.
/// * `ctx` - What the editor gives to the panel.
fn buttons(ui: &mut Ui, ctx: &mut PanelContext) {
    let state = ctx.party.state();
    let problem = problem(ctx.world, ctx.game);
    ui.horizontal(|ui| {
        if state == GameState::Stopped {
            let start = Button::new(tr("Start the games")).icon(Icon::Play);
            let start = start.kind(ButtonKind::Main);
            let start = ui.add_enabled_ui(problem.is_none(), |ui| start.show(ui));
            let start = start.inner;
            if start.clicked() {
                ctx.commands.act(&StartGames::default());
            }
            if let Some(problem) = problem {
                start.on_disabled_hover_text(problem);
            }
            return;
        }
        let mut order = None;
        let stop = Button::new(tr("Stop")).icon(Icon::Stop);
        if stop.kind(ButtonKind::Main).show(ui).clicked() {
            order = Some(Order::Stop);
        }
        if icon_button(ui, Icon::Restart, tr("Start again")).clicked() {
            ctx.commands.act(&StartGames::default());
        }
        let (icon, name, next) = match state == GameState::Paused {
            true => (Icon::Play, tr("Resume"), Order::Resume),
            false => (Icon::Pause, tr("Pause"), Order::Pause),
        };
        if icon_button(ui, icon, name).clicked() {
            order = Some(next);
        }
        if icon_button(ui, Icon::NextFrame, tr("Next frame")).clicked() {
            order = Some(Order::NextFrame);
        }
        if let Some(order) = order {
            ctx.commands.act(&ControlGames { order });
        }
    });
    if let Some(problem) = problem.filter(|_| state == GameState::Stopped) {
        caption(ui, problem);
    }
}

/// How many will play.
///
/// # Arguments
///
/// * `ui` - Where the panel is drawn.
/// * `ctx` - What the editor gives to the panel.
fn players(ui: &mut Ui, ctx: &mut PanelContext) {
    let options = Number {
        decimals: 0,
        speed: 0.05,
        step: Some(1.0),
        range: 1.0..=MOST_PLAYERS as f64,
        ..Number::default()
    };
    let trial = ctx.session.get_or_default::<Trial>();
    let label = tr("Players");
    let (edited, _) =
        Property::new(label).show(ui, |ui| number(ui, label, trial.players as f64, &options));
    if let Some(edited) = edited {
        trial.players = edited.value as usize;
    }
}

/// The defects of the link of a player.
///
/// # Arguments
///
/// * `ui` - Where the panel is drawn.
/// * `player` - The number of the player, from 0.
/// * `effects` - Every defect, in order.
/// * `ctx` - What the editor gives to the panel.
fn conditions(ui: &mut Ui, player: usize, effects: &[Effect], ctx: &mut PanelContext) {
    let trial = ctx.session.get_or_default::<Trial>();
    let before = trial.conditions[player].clone();
    let presets = presets(ctx.extensions);
    let labels: Vec<_> = presets.iter().map(|(label, _)| tr(label)).collect();
    let current = presets.iter().position(|(_, it)| *it == before.amounts);
    let current = current.map_or(tr("Custom"), |it| labels[it]);
    let label = tr("Network");
    let (chosen, _) = Property::new(label).show(ui, |ui| choice(ui, label, Some(current), &labels));
    let mut wanted = SetLink {
        player: Some(player as u32 + 1),
        network: chosen.map(|chosen| presets[chosen].0.clone()),
        defects: Vec::new(),
    };
    let summary = defects_summary(effects, &before);
    let group = Fold::new(ui.scope_id().with("defects"), tr("Simulated defects"));
    group.closed(&summary).show(ui, |ui| {
        let changed = effects
            .iter()
            .filter_map(|effect| defect(ui, effect, &before));
        wanted.defects.extend(changed);
    });
    if wanted.network.is_some() || !wanted.defects.is_empty() {
        ctx.commands.act(&wanted);
    }
}

/// The line of a defect. Returns what the user made of it.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `effect` - The defect.
/// * `conditions` - How strong each one is.
fn defect(ui: &mut Ui, effect: &Effect, conditions: &LinkConditions) -> Option<Defect> {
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
    let edited = edited.map(|edited| edited.value as f32);
    let amount = if is_reset { Some(0.0) } else { edited };
    amount.map(|amount| Defect {
        id: effect.id.to_owned(),
        amount,
    })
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

/// Explains a defect of the link when the mouse is over its label.
///
/// # Arguments
///
/// * `ui` - Any part of the panel.
/// * `line` - Where the line of the defect is.
/// * `effect` - The defect.
fn show_help(ui: &Ui, line: Rect, effect: &Effect) {
    if !effect.help.is_empty() {
        let label = line.with_max_x(line.left() + size::LABEL);
        let id = Id::unique("network.help").with((effect.id, line.top() as i32));
        ui.interact(label, id, Sense::hover())
            .on_hover_text(tr(effect.help));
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

/// How far the objects of a game are from where the server says.
///
/// # Arguments
///
/// * `game` - The game of a player.
/// * `server` - The one that it should look like.
fn gap(game: WorldView, server: WorldView) -> Reading<'static> {
    match widest_gap(game, server) {
        Some((gap, name)) if gap > 0.0005 => {
            Reading::new(tr("Gap"), format!("{gap:.3} m")).help(name)
        }
        _ => Reading::new(tr("Gap"), tr("None")),
    }
}
