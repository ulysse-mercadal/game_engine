//! The messages that go through, with their bytes.

use editor_api::egui::{Grid, RichText, ScrollArea, Ui, Vec2};
use editor_api::ui_kit::{Icon, Theme, caption, empty_state, search, small_choice, tr, tr_with};
use editor_api::{Panel, PanelContext};
use engine_api::ecs::Value;
use network_types::{Direction, LoggedMessage, NetworkStatus};

/// More bytes than that are not shown.
const MOST_BYTES: usize = 32;

#[derive(Default)]
pub struct TrafficPanel {
    game: usize,
    wanted: String,
}

impl Panel for TrafficPanel {
    fn title(&self) -> &str {
        "Messages exchanged"
    }

    fn icon(&self) -> Icon {
        Icon::Stats
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let games = ctx.party.games();
        if games.is_empty() {
            let help = tr("Start the games to see what they send.");
            return empty_state(ui, Icon::Stats, tr("Nothing goes through"), help);
        }
        let names: Vec<_> = games.iter().map(|game| game.name).collect();
        let game = self.game.min(games.len() - 1);
        ui.horizontal(|ui| {
            let chosen = small_choice(ui, tr("Game to listen to"), names[game], &names);
            self.game = chosen.unwrap_or(self.game);
            search(ui, tr("Name of a message"), &mut self.wanted);
        });
        let Some(status) = games[game].world.resource::<NetworkStatus>() else {
            return;
        };
        let wanted = self.wanted.trim().to_lowercase();
        let messages = status.messages.iter();
        let messages = messages.filter(|it| it.name.to_lowercase().contains(&wanted));
        let messages: Vec<_> = messages.collect();
        if status.forgotten > 0 {
            let count = [("count", &status.forgotten as _)];
            caption(ui, &tr_with("{count} older messages are not kept", &count));
        }
        let height = ui.text_style_height(&editor_api::egui::TextStyle::Monospace);
        ui.spacing_mut().interact_size.y = height;
        let space = Vec2::new(14.0, ui.spacing().item_spacing.y);
        let area = ScrollArea::both().stick_to_bottom(true).auto_shrink(false);
        area.show_rows(ui, height, messages.len(), |ui, rows| {
            let grid = Grid::new("messages").num_columns(6);
            let grid = grid.spacing(space).start_row(rows.start);
            grid.show(ui, |ui| {
                for message in &messages[rows] {
                    show_message(ui, message);
                }
            });
        });
    }
}

/// The line of a message.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `message` - The message.
fn show_message(ui: &mut Ui, message: &LoggedMessage) {
    let theme = Theme::of(ui);
    let text = |text: String, color| RichText::new(text).monospace().color(color);
    let seconds = message.time.as_secs_f64();
    ui.label(text(format!("{seconds:.2} s"), theme.muted));
    let player = message.player.map_or(tr("Server").to_owned(), |player| {
        tr_with("Player {number}", &[("number", &player)])
    });
    let (arrow, color) = match message.direction {
        Direction::Sent => ("→", theme.axes[2]),
        Direction::Received => ("←", theme.green_text),
    };
    ui.label(text(format!("{arrow} {player}"), color));
    ui.label(text(message.name.clone(), theme.text));
    ui.label(text(short(&message.values), theme.secondary));
    let size = message.bytes.len();
    ui.label(text(
        tr_with("{size} bytes", &[("size", &size)]),
        theme.muted,
    ));
    let bytes = message.bytes.iter().take(MOST_BYTES);
    let mut bytes: String = bytes.map(|byte| format!("{byte:02x} ")).collect();
    if size > MOST_BYTES {
        bytes.push('…');
    }
    ui.label(text(bytes, theme.muted));
    ui.end_row();
}

/// Values in one line, with short numbers.
///
/// # Arguments
///
/// * `value` - The values.
fn short(value: &Value) -> String {
    let join = |parts: Vec<String>| parts.join(" ");
    match value {
        Value::Object(fields) => {
            let fields = fields.iter();
            join(
                fields
                    .map(|(name, value)| format!("{name}={}", short(value)))
                    .collect(),
            )
        }
        Value::Array(items) => {
            let items: Vec<_> = items.iter().map(short).collect();
            format!("({})", items.join(", "))
        }
        Value::Number(number) => match number.as_f64() {
            Some(number) if number.fract() != 0.0 => format!("{number:.2}"),
            _ => number.to_string(),
        },
        other => other.to_string(),
    }
}
