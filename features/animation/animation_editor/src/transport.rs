//! The bar at the top of the panels: to play, and to choose the frames.

use crate::actions::InsertKeys;
use crate::curve_actions::SetLength;
use crate::keyboard::{Do, shortcut_text};
use crate::keying::Wanted;
use crate::session::Session;
use crate::shown::property_label;
use crate::timeline;
use animation_types::{Target, Timeline, properties};
use editor_api::egui::{Align, FontId, Id, Layout, Rect, ScrollArea, Sense, Ui, vec2};
use editor_api::ui_kit::{
    Button, Edited, Entry, Icon, Number, Theme, caption, icon_button, line_text, menu, number,
    size, tool_toggle, tr,
};
use editor_api::{GameState, PanelContext};

/// Of the list of properties, in points.
const LIST_HEIGHT: f32 = 420.0;

/// The buttons and the numbers above the keys. Returns what was clicked.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `ctx` - What the panel can read and change.
/// * `session` - What the panels remember.
pub fn transport(ui: &mut Ui, ctx: &mut PanelContext, session: &mut Session) -> Option<Do> {
    let mut action = None;
    ui.horizontal_wrapped(|ui| {
        ui.set_min_height(size::LARGE_BUTTON);
        ui.add_space(4.0);
        ui.add_enabled_ui(ctx.game == GameState::Stopped, |ui| {
            action = buttons(ui, session);
        });
        ui.add_space(8.0);
        numbers(ui, ctx, session);
        ui.add_space(8.0);
        let label = tr("All animated objects");
        let all = tool_toggle(ui, Icon::World, label, session.shows_all);
        if all.on_hover_text(label).clicked() {
            session.shows_all = !session.shows_all;
        }
        let label = tr("Record what changes as keys");
        let record = tool_toggle(ui, Icon::Record, label, session.records);
        if record.on_hover_text(label).clicked() {
            session.records = !session.records;
        }
        let button = Button::new(tr("Animate a property")).icon(Icon::Add);
        make_room(ui, button.width(ui));
        ui.add_enabled_ui(!ctx.selection.entities().is_empty(), |ui| {
            let button = button.show(ui);
            menu(&button, |ui| property_menu(ui, ctx, session));
        });
    });
    action
}

/// The buttons that go through the animation, with the one that adds keys. Returns what
/// was clicked.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `session` - What the panels remember.
fn buttons(ui: &mut Ui, session: &Session) -> Option<Do> {
    let play = match session.is_playing {
        true => (Icon::Pause, tr("Stop the animation")),
        false => (Icon::Play, tr("Play the animation")),
    };
    let mut action = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for (id, (icon, label)) in [
            (Do::First, (Icon::FirstFrame, tr("First frame"))),
            (Do::PreviousKey, (Icon::PreviousKey, tr("Previous key"))),
            (Do::Play, play),
            (Do::NextKey, (Icon::NextKey, tr("Next key"))),
            (Do::Last, (Icon::LastFrame, tr("Last frame"))),
            (Do::Insert, (Icon::Keyframe, tr("Insert keys"))),
        ] {
            let button = icon_button(ui, icon, label);
            if button.on_hover_text(shortcut_text(ui, &id)).clicked() {
                action = Some(id);
            }
        }
    });
    action
}

/// The current frame, and the length and the speed of the animation.
///
/// The start and the end are always whole, even if the user types decimals.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `ctx` - What the panel can read and change.
/// * `session` - What the panels remember.
fn numbers(ui: &mut Ui, ctx: &mut PanelContext, session: &mut Session) {
    let frames = Number {
        decimals: 0,
        speed: 0.2,
        step: Some(1.0),
        ..Number::default()
    };
    let frame = f64::from(session.frame.floor());
    if let Some(edited) = field(ui, tr("Frame"), frame, &frames) {
        session.go_to(edited.value as f32);
    }
    let (_, old) = timeline::of(ctx.world);
    let whole = |edited: Edited<f64>| edited.value.round() as i32;
    let rate = Number {
        range: 1.0..=1000.0,
        unit: "fps",
        ..frames.clone()
    };
    let mut change = |gesture, new: Timeline| {
        if new != old {
            set_length(ctx, gesture, new);
        }
    };
    if let Some(edited) = field(ui, tr("Start"), old.start.into(), &frames) {
        let start = whole(edited);
        let end = old.end.max(start);
        change(edited.gesture, Timeline { start, end, ..old });
    }
    if let Some(edited) = field(ui, tr("End"), old.end.into(), &frames) {
        let end = whole(edited);
        let start = old.start.min(end);
        change(edited.gesture, Timeline { start, end, ..old });
    }
    let current = old.frames_per_second.into();
    if let Some(edited) = field(ui, tr("Rate"), current, &rate) {
        let frames_per_second = edited.value as f32;
        let new = Timeline {
            frames_per_second,
            ..old
        };
        change(edited.gesture, new);
    }
}

/// Changes the length and the speed of the animation.
///
/// # Arguments
///
/// * `ctx` - What the panel can read and change.
/// * `gesture` - The drag that the change is a part of. `None` if it is not a drag.
/// * `new` - The new length and the new speed.
fn set_length(ctx: &mut PanelContext, gesture: Option<Id>, new: Timeline) {
    let length = SetLength {
        start: Some(new.start),
        end: Some(new.end),
        frames_per_second: Some(new.frames_per_second),
    };
    match gesture {
        Some(gesture) => ctx.commands.act_during(gesture, &length),
        None => ctx.commands.act(&length),
    }
}

/// Goes to the next line when there is not enough room left on this one.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `width` - The room that is needed.
fn make_room(ui: &mut Ui, width: f32) {
    if ui.available_size_before_wrap().x < width {
        ui.end_row();
    }
}

/// A number with its name before it. Returns the new one.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `label` - What the user reads.
/// * `value` - The number.
/// * `options` - How it changes.
fn field(ui: &mut Ui, label: &str, value: f64, options: &Number) -> Option<Edited<f64>> {
    /// Enough for five digits, beside the arrows.
    const WIDTH: f32 = 72.0;
    let theme = Theme::of(ui);
    let font = FontId::proportional(12.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), theme.secondary);
    let space = vec2(galley.size().x + 6.0 + WIDTH, size::FIELD);
    make_room(ui, space.x);
    let (area, _) = ui.allocate_exact_size(space, Sense::hover());
    let left = editor_api::egui::Align2::LEFT_CENTER;
    line_text(ui, area, label, font, theme.secondary, left);
    let place = Rect::from_min_max(area.right_top() - vec2(WIDTH, 0.0), area.max);
    let layout = Layout::left_to_right(Align::Center);
    let inside = editor_api::egui::UiBuilder::new()
        .max_rect(place)
        .layout(layout);
    number(&mut ui.new_child(inside), label, value, options)
}

/// Every property of the main selected object, to add the first key of its curves.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `ctx` - What the panel can read and change.
/// * `session` - What the panels remember.
fn property_menu(ui: &mut Ui, ctx: &mut PanelContext, session: &mut Session) {
    let Some(entity) = ctx.selection.main() else {
        return;
    };
    let mut wanted = None;
    ScrollArea::vertical()
        .max_height(LIST_HEIGHT)
        .show(ui, |ui| {
            for id in ctx.world.components_of(entity) {
                if ctx.looks.get(id).is_some_and(|look| look.is_hidden) {
                    continue;
                }
                let mut found = Vec::new();
                ctx.world.inspect(entity, id, |component| {
                    found = properties(component);
                });
                let Some(component) = ctx.world.component(id).filter(|_| !found.is_empty()) else {
                    continue;
                };
                caption(ui, ctx.looks.title(component));
                for (path, _) in found {
                    let target = Target {
                        component: id.to_owned(),
                        property: path.clone(),
                        channel: 0,
                    };
                    let curves = ctx.world.get::<animation_types::Curves>(entity);
                    let is_animated = curves.is_some_and(|it| it.get(&target).is_some());
                    let label = property_label(ctx.world, ctx.looks, id, &path);
                    let entry = Entry::new(&label).checked(is_animated).show(ui);
                    if entry.clicked() {
                        wanted = Some(Wanted::whole(entity, id, &path));
                    }
                }
            }
        });
    if let Some(wanted) = wanted {
        ctx.commands.act(&InsertKeys {
            properties: vec![wanted],
            frame: Some(session.key_frame()),
            ..InsertKeys::default()
        });
    }
}
