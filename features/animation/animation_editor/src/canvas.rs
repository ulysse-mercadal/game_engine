//! The area where keys are: what the mouse and the keyboard do there, for every panel that
//! shows some.

mod chosen;
mod mouse;
mod moves;
mod orders;

pub use chosen::placement;

use crate::axis::Axis;
use crate::keyboard::{Do, KeyMenu};
use crate::menus;
use crate::session::{KeySet, Session};
use crate::shown::{Channel, Shown};
use crate::transform::Transform;
use animation_types::{Target, Timeline};
use editor_api::egui::{CursorIcon, Id, PointerButton, Pos2, Rect, Response, Ui, pos2};
use editor_api::{GameState, PanelContext, Scroll};
use engine_api::ecs::Entity;
use glam::{Vec2, vec2};

pub struct Canvas {
    pub time: Axis,
    pub value: Axis,
    /// Keys are as high as their value. Otherwise each curve has a line.
    pub has_values: bool,
    pub area: Rect,
    transform: Option<Transform>,
    /// Where the user started to drag a box around keys.
    corner: Option<Pos2>,
    menu: Option<(KeyMenu, Pos2)>,
    /// The selected keys when the user started to move them.
    before: KeySet,
    /// The button that ended a move is still held: it is not a click.
    is_released: bool,
    scroll: Scroll,
}

/// Something that the mouse can take.
pub struct Dot<'a> {
    pub place: Pos2,
    pub grip: Grip<'a>,
}

pub enum Grip<'a> {
    /// Several keys can be at the same place.
    Keys(Vec<KeyRef<'a>>),
    /// The one on the right, or on the left.
    Handle(KeyRef<'a>, bool),
}

#[derive(Clone, Copy, Debug)]
pub struct KeyRef<'a> {
    pub entity: Entity,
    pub target: &'a Target,
    pub index: usize,
}

impl KeyRef<'_> {
    /// Whether the key is selected.
    ///
    /// # Arguments
    ///
    /// * `session` - What the panels remember.
    pub fn is_selected(&self, session: &Session) -> bool {
        session.keys.contains(self.entity, self.target, self.index)
    }
}

impl Canvas {
    /// An area without any key, that starts at the frame 0.
    ///
    /// # Arguments
    ///
    /// * `has_values` - Whether keys are as high as their value, as in the graph. Otherwise
    ///   each curve has a line, and only the time of the keys changes.
    pub fn new(has_values: bool) -> Self {
        Self {
            time: Axis {
                start: 0.0,
                scale: 4.0,
            },
            value: Axis {
                start: 0.0,
                scale: 40.0,
            },
            has_values,
            area: Rect::ZERO,
            transform: None,
            corner: None,
            menu: None,
            before: KeySet::default(),
            is_released: true,
            scroll: Scroll::default(),
        }
    }

    /// Keys are being moved, and the keyboard is only for that.
    pub fn is_moving(&self) -> bool {
        self.transform.is_some()
    }

    /// Where a frame and a value are on the screen.
    ///
    /// # Arguments
    ///
    /// * `point` - The frame and the value.
    pub fn place(&self, point: Vec2) -> Pos2 {
        let x = self.area.left() + self.time.place(point.x);
        pos2(x, self.area.bottom() - self.value.place(point.y))
    }

    /// The frame and the value at a place of the screen.
    ///
    /// # Arguments
    ///
    /// * `place` - The place on the screen.
    pub fn point(&self, place: Pos2) -> Vec2 {
        vec2(
            self.time.number(place.x - self.area.left()),
            self.value.number(self.area.bottom() - place.y),
        )
    }

    /// The channels whose keys are there: in the graph, the user can hide some.
    ///
    /// # Arguments
    ///
    /// * `shown` - What the panel lists.
    /// * `session` - What the panels remember.
    pub fn visible<'b, 'a>(&self, shown: &'b Shown<'a>, session: &Session) -> Vec<&'b Channel<'a>> {
        let channels = shown.channels.iter();
        let is_hidden = |it: &Channel| session.hidden.contains(it.entity, &it.curve.target);
        channels
            .filter(|it| !self.has_values || !is_hidden(it))
            .collect()
    }

    /// Shows every frame of the animation.
    ///
    /// # Arguments
    ///
    /// * `timeline` - The length of the animation.
    pub fn show_length(&mut self, timeline: &Timeline) {
        let [start, end] = [timeline.start, timeline.end].map(|frame| frame as f32);
        self.time = Axis::fit(start..=end, 10.0, self.area.width());
    }

    /// Shows every key, or the selected ones.
    ///
    /// # Arguments
    ///
    /// * `shown` - What the panel lists.
    /// * `session` - What the panels remember.
    /// * `only_selected` - Whether to only show the selected ones.
    pub fn fit(&mut self, shown: &Shown, session: &Session, only_selected: bool) {
        let mut points: Vec<Vec2> = Vec::new();
        for channel in self.visible(shown, session) {
            for (index, key) in channel.curve.keys.iter().enumerate() {
                let target = &channel.curve.target;
                if only_selected && !session.keys.contains(channel.entity, target, index) {
                    continue;
                }
                let factor = vec2(1.0, channel.factor);
                points.push(key.point() * factor);
                if self.has_values {
                    points.push((key.point() + key.left.offset) * factor);
                    points.push((key.point() + key.right.offset) * factor);
                }
            }
        }
        let Some(first) = points.first().copied() else {
            return;
        };
        let [low, high] = points.iter().fold([first; 2], |[low, high], point| {
            [low.min(*point), high.max(*point)]
        });
        self.time = Axis::fit(low.x..=high.x, 10.0, self.area.width());
        if self.has_values {
            self.value = Axis::fit(low.y..=high.y, 1.0, self.area.height());
        }
    }

    /// Everything that the user does over the area.
    ///
    /// When the game starts, what was being done is lost, along with its scene.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the area is drawn.
    /// * `ctx` - What the panel can read and change.
    /// * `session` - What the panels remember.
    /// * `shown` - What the panel lists.
    /// * `response` - The area, with what the mouse does in it.
    /// * `dots` - What is drawn there, the last one on top.
    pub fn respond(
        &mut self,
        ui: &mut Ui,
        ctx: &mut PanelContext,
        session: &mut Session,
        shown: &Shown,
        response: &Response,
        dots: &[Dot],
    ) {
        if ctx.game != GameState::Stopped {
            self.transform = None;
        }
        self.navigate(ui, response);
        if self.is_moving() {
            self.go_on(ui, ctx, session);
            return;
        }
        if !self.is_released {
            self.is_released = ui.input(|input| !input.pointer.any_down());
            return;
        }
        if let Some(action) = self.show_menu(ui, ctx) {
            self.act(ui, ctx, session, shown, action);
        }
        if !session.is_moving() {
            self.point_at(ui, ctx, session, shown, response, dots);
        }
    }

    /// Moves the view with two fingers, or with the button in the middle of the mouse. The
    /// wheel, or this button with the command key, gets closer to the keys or farther.
    ///
    /// Without values, the lines are in a list that scrolls, and moving up and down is for
    /// it.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the area is drawn.
    /// * `response` - The area, with what the mouse does in it.
    fn navigate(&mut self, ui: &Ui, response: &Response) {
        let mouse = ui.ctx().pointer_latest_pos().unwrap_or_default();
        let local = mouse - self.area.left_bottom();
        if response.contains_pointer() {
            let scrolled = ui.input(|input| self.scroll.read(input));
            let factor = scrolled.closer.exp();
            self.time.pan(scrolled.fingers.x);
            self.time.zoom(local.x, factor);
            if self.has_values {
                self.value.pan(-scrolled.fingers.y);
                self.value.zoom(-local.y, factor);
            } else {
                ui.scroll_with_delta(editor_api::egui::vec2(0.0, scrolled.fingers.y));
            }
        }
        if response.dragged_by(PointerButton::Middle) {
            let moved = response.drag_delta();
            if ui.input(|input| input.modifiers.command) {
                /// How much closer for each point.
                const SPEED: f32 = 0.01;
                let center = self.area.size() / 2.0;
                self.time.zoom(center.x, (moved.x * SPEED).exp());
                self.value.zoom(center.y, (-moved.y * SPEED).exp());
            } else {
                self.time.pan(moved.x);
                match self.has_values {
                    true => self.value.pan(-moved.y),
                    false => ui.scroll_with_delta(editor_api::egui::vec2(0.0, moved.y)),
                }
            }
            ui.set_cursor_icon(CursorIcon::Grabbing);
        }
    }

    /// The menu that the user opened. Returns what they click in it.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the area is drawn.
    /// * `ctx` - What the panel can read and change.
    fn show_menu(&mut self, ui: &Ui, ctx: &PanelContext) -> Option<Do> {
        let (menu, place) = self.menu?;
        let mut chosen = None;
        let id = ui.scope_id().with("keys");
        let is_open = menus::show(ui, id, place, menu, ctx.world, &mut chosen);
        if !is_open || chosen.is_some() {
            self.menu = None;
        }
        chosen
    }
}

/// Where the area remembers what the mouse does.
///
/// # Arguments
///
/// * `ui` - Where the area is drawn.
pub fn id(ui: &Ui) -> Id {
    ui.scope_id().with("canvas")
}
