//! The blocks that the user can take.

use super::canvas::moment_phrase;
use super::library::Library;
use super::value::plain_phrase;
use super::{Dragged, Item};
use editor_api::egui::{
    Align2, FontId, Id, Role, ScrollArea, Sense, StrokeKind, Ui, WidgetInfo, vec2,
};
use editor_api::ui_kit::{Category, Theme, line_text, section, size, tr};
use network_script_types::{BlockKind, Script, message_text, text_literal};
use network_types::{Message, Moment, ParameterKind, Sender, Side};

pub struct Chosen {
    pub dragged: Dragged,
    /// Whether it was dragged, or only clicked.
    pub is_dragged: bool,
    pub rank: Rank,
}

/// Where a block that is clicked goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rank {
    /// With what describes the protocol, before the events.
    Declaration,
    Event,
    /// In an event.
    Action,
}

struct Offer {
    item: Item,
    label: String,
    category: Category,
    rank: Rank,
}

/// Draws what can be added to a script, by group. Returns what the user clicks or
/// starts to drag.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `script` - The script.
/// * `library` - What blocks know about the project.
pub fn show(ui: &mut Ui, script: &Script, library: &Library) -> Option<Chosen> {
    let mut chosen = None;
    let area = ScrollArea::vertical().auto_shrink(false);
    area.show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        for (title, offers) in groups(script, library) {
            let id = Id::unique("network.palette").with(title);
            section(ui, id, tr(title), 0.0, |ui| {
                for offer in offers {
                    chosen = show_offer(ui, offer).or(chosen.take());
                }
            });
        }
    });
    chosen
}

/// Draws something that can be added. Returns it if the user clicks it or starts to
/// drag it.
///
/// Values are round, as in the script.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `offer` - What can be added.
fn show_offer(ui: &mut Ui, offer: Offer) -> Option<Chosen> {
    let theme = Theme::of(ui);
    let space = vec2(ui.available_width() - 6.0, size::FIELD);
    let (area, response) = ui.allocate_exact_size(space, Sense::click_and_drag());
    let is_value = matches!(offer.item, Item::Value(_));
    let info = || WidgetInfo::labeled(Role::Button, true, &offer.label);
    response.widget_info(info);
    let radius = if is_value { area.height() / 2.0 } else { 7.0 };
    ui.painter()
        .rect_filled(area, radius, theme.category(offer.category));
    if response.hovered() {
        let line = (1.0, theme.outline);
        let kind = StrokeKind::Inside;
        ui.painter().rect_stroke(area, radius, line, kind);
    }
    let inside = area.shrink2(vec2(10.0, 0.0));
    let font = FontId::proportional(12.0);
    line_text(
        ui,
        inside,
        &offer.label,
        font,
        theme.text,
        Align2::LEFT_CENTER,
    );
    let is_dragged = response.drag_started();
    let is_clicked = response.clicked() && !is_value;
    let help = match is_value {
        true => tr("Drag it to a value"),
        false => tr("Drag it to the script, or click to add it"),
    };
    response.on_hover_text(help);
    (is_dragged || is_clicked).then_some(Chosen {
        rank: offer.rank,
        dragged: Dragged {
            item: offer.item,
            label: offer.label,
            category: offer.category,
        },
        is_dragged,
    })
}

/// What can be added, with the names of the groups in English.
///
/// # Arguments
///
/// * `script` - The script.
/// * `library` - What blocks know about the project.
fn groups(script: &Script, library: &Library) -> Vec<(&'static str, Vec<Offer>)> {
    let functions = library.functions.iter().map(|function| {
        let text = library.new_call(function);
        let item = match function.gives_value {
            true => Item::Value(text),
            false => Item::New(text),
        };
        let offer = Offer {
            item,
            label: plain_phrase(function),
            category: function.category,
            rank: Rank::Action,
        };
        (function.gives_value, offer)
    });
    let (values, actions): (Vec<_>, Vec<_>) = functions.partition(|(gives_value, _)| *gives_value);
    let only = |offers: Vec<(bool, Offer)>| offers.into_iter().map(|(_, offer)| offer).collect();
    let events = Moment::ALL.into_iter();
    let events = events.filter_map(|it| event(it, library));
    vec![
        ("Protocol", declarations(script, library)),
        ("Events", events.collect()),
        ("Actions", only(actions)),
        ("Control", controls(library)),
        ("Values", only(values)),
    ]
}

/// What declares the protocol: a message, then the transport and the rate if the script has
/// none, since a protocol has a single one of each.
///
/// # Arguments
///
/// * `script` - The script.
/// * `library` - What blocks know about the project.
fn declarations(script: &Script, library: &Library) -> Vec<Offer> {
    let is_free = |name: &String| !script.declared_names().contains(name);
    let mut names = (1..).map(|number| format!("message_{number}"));
    let message = Message {
        name: names.find(is_free).unwrap_or_default(),
        sender: Sender::Client,
        is_reliable: false,
        is_ordered: true,
        fields: Vec::new(),
    };
    let declare = |label: &str, text: String| Offer {
        item: Item::New(text),
        label: label.to_owned(),
        category: Category::Cyan,
        rank: Rank::Declaration,
    };
    let transport = library.transports.first();
    let transport = transport.map_or(String::new(), |it| text_literal(&it.id));
    let mut offers = vec![declare(tr("message"), message_text(&message))];
    let has = |is_same: fn(&BlockKind) -> bool| {
        let mut blocks = script.body().blocks.iter();
        blocks.any(|block| is_same(&block.kind))
    };
    if !has(|kind| matches!(kind, BlockKind::Transport(_))) {
        offers.push(declare(tr("transport"), format!("transport({transport})")));
    }
    if !has(|kind| matches!(kind, BlockKind::Rate(_))) {
        offers.push(declare(tr("times per second"), "rate(30)".to_owned()));
    }
    offers
}

/// A new event. `None` if there is nothing to choose yet, such as a message.
///
/// # Arguments
///
/// * `moment` - What starts the event.
/// * `library` - What blocks know about the project.
fn event(moment: Moment, library: &Library) -> Option<Offer> {
    let choice = match moment.choice() {
        Some(ParameterKind::Side) => Some(Side::Client.name().to_owned()),
        Some(kind) => {
            let choices = library.choices(kind, &[]).unwrap_or_default();
            Some(choices.into_iter().next()?)
        }
        None => None,
    };
    let shown = match moment {
        Moment::Receive => tr("a message"),
        _ => tr("a game"),
    };
    let choice = choice.map_or(String::new(), |it| format!("{}, ", text_literal(&it)));
    let given = moment.gives().join(", ");
    let function = moment.function();
    let text = format!("{function}({choice}function({given})\nend)");
    Some(Offer {
        item: Item::New(text),
        label: moment_phrase(moment).replace("{choice}", shown),
        category: Category::Yellow,
        rank: Rank::Event,
    })
}

/// The blocks that plugins have ready, such as conditions.
///
/// # Arguments
///
/// * `library` - What blocks know about the project.
fn controls(library: &Library) -> Vec<Offer> {
    let offers = library.ready.iter().map(|block| Offer {
        item: Item::New(block.text.to_owned()),
        label: tr(block.label).to_owned(),
        category: block.category,
        rank: Rank::Action,
    });
    offers.collect()
}
