//! The area where keys are: what the mouse and the keyboard do there, for every panel that
//! shows some.

use crate::actions::InsertKeys;
use crate::axis::Axis;
use crate::curve_actions::{ChangeCurves, CurveOf};
use crate::edit::{Edit, copy, paste};
use crate::key_actions::{ChangeKeys, CurveKeys, DeleteKeys, NewKey, NewKeys, SetKeys};
use crate::keyboard::{Do, KeyMenu};
use crate::keying::Wanted;
use crate::menus;
use crate::session::{CurveSet, KeySet, Session};
use crate::shown::{Channel, Shown};
use crate::timeline;
use crate::transform::{Direction, Kind, Pull, Transform};
use animation_types::{Target, Timeline};
use editor_api::egui::{
    Align2, CursorIcon, Event, FontId, Id, Key, PointerButton, Pos2, Rect, Response, StrokeKind,
    Ui, pos2,
};
use editor_api::ui_kit::{Theme, line_text};
use editor_api::{GameState, PanelContext, Scroll};
use engine_api::ecs::Entity;
use glam::{Vec2, vec2};
use scene_types::Transform as Place;

/// How close to a key the mouse takes it, in points.
const REACH: f32 = 9.0;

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

    /// The selected keys that are there: those of a hidden curve do not change.
    ///
    /// # Arguments
    ///
    /// * `session` - What the panels remember.
    fn chosen_keys(&self, session: &Session) -> KeySet {
        let mut chosen = session.keys.clone();
        if self.has_values {
            chosen.retain(|entity, target| !session.hidden.contains(entity, target));
        }
        chosen
    }

    /// The same without those of locked curves, for a change.
    ///
    /// # Arguments
    ///
    /// * `shown` - The curves of the list.
    /// * `session` - What is selected.
    fn free_keys(&self, shown: &Shown, session: &Session) -> KeySet {
        let mut keys = self.chosen_keys(session);
        keys.retain(|entity, target| {
            let mut channels = shown.channels.iter();
            channels
                .any(|it| it.entity == entity && it.curve.target == *target && !it.curve.is_locked)
        });
        keys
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

    /// What the mouse does to the keys and the handles: it selects them, starts to move
    /// them, draws a box around them, adds a key, or opens the menu.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the area is drawn.
    /// * `ctx` - What the panel can read and change.
    /// * `session` - What the panels remember.
    /// * `shown` - What the panel lists.
    /// * `response` - The area, with what the mouse does in it.
    /// * `dots` - What is drawn there, the last one on top.
    fn point_at(
        &mut self,
        ui: &mut Ui,
        ctx: &mut PanelContext,
        session: &mut Session,
        shown: &Shown,
        response: &Response,
        dots: &[Dot],
    ) {
        let modifiers = ui.input(|input| input.modifiers);
        let closest = |place: Pos2| {
            let near = dots.iter().rev();
            let near = near.map(|dot| (dot, dot.place.distance(place)));
            let near = near.filter(|(_, distance)| *distance <= REACH);
            near.min_by(|(_, a), (_, b)| a.total_cmp(b))
                .map(|(dot, _)| &dot.grip)
        };
        if let Some(mouse) = response.hover_pos()
            && closest(mouse).is_some()
        {
            ui.set_cursor_icon(CursorIcon::PointingHand);
        }
        if response.drag_started_by(PointerButton::Primary) {
            let origin = ui.input(|input| input.pointer.press_origin());
            let origin = origin.unwrap_or(self.area.center());
            match closest(origin) {
                Some(grip) => self.pull(ctx, session, shown, grip, origin),
                None => self.corner = Some(origin),
            }
        } else if response.clicked()
            && let Some(mouse) = response.interact_pointer_pos()
        {
            let grip = closest(mouse);
            if modifiers.command && self.has_values {
                self.add_key(ctx, session, shown, mouse);
            } else if modifiers.alt
                && let Some(Grip::Keys(keys)) = grip
            {
                select_column(session, shown, keys);
            } else {
                select(session, grip, modifiers.shift);
                self.choose_curves(session, grip, modifiers.shift);
            }
        } else if response.secondary_clicked()
            && let Some(mouse) = response.interact_pointer_pos()
        {
            if let Some(Grip::Keys(keys)) = closest(mouse)
                && !keys.iter().all(|key| key.is_selected(session))
            {
                select(session, closest(mouse), false);
            }
            self.menu = Some((KeyMenu::Everything, mouse));
        }
        self.select_box(ui, session, dots, modifiers.shift);
    }

    /// Selects what is in the box that the user drags.
    ///
    /// In the graph, the curves of these keys become the selected ones too, so that new
    /// keys go to them. A box without any key leaves the selected curves as they are.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the area is drawn.
    /// * `session` - What the panels remember.
    /// * `dots` - What is drawn there, the last one on top.
    /// * `is_added` - Whether what was selected stays so.
    fn select_box(&mut self, ui: &Ui, session: &mut Session, dots: &[Dot], is_added: bool) {
        let (Some(corner), Some(mouse)) = (self.corner, ui.ctx().pointer_latest_pos()) else {
            return;
        };
        let place = Rect::from_two_pos(corner, mouse);
        let theme = Theme::of(ui);
        let painter = ui.painter().with_clip_rect(self.area);
        painter.rect_filled(place, 2.0, theme.green.gamma_multiply(0.12));
        painter.rect_stroke(place, 2.0, (1.0, theme.green_text), StrokeKind::Inside);
        if ui.input(|input| input.key_pressed(Key::Escape)) {
            self.corner = None;
        } else if ui.input(|input| !input.pointer.primary_down()) {
            self.corner = None;
            if !is_added {
                session.keys.clear();
            }
            let mut is_added = is_added;
            for dot in dots.iter().filter(|dot| place.contains(dot.place)) {
                if let Grip::Keys(keys) = &dot.grip {
                    add_all(&mut session.keys, keys);
                    self.choose_curves(session, Some(&dot.grip), is_added);
                    is_added = true;
                }
            }
        }
    }

    /// In the graph, the curves of the clicked keys become the selected ones. Elsewhere no curve
    /// is, so that new keys go to all of them.
    ///
    /// # Arguments
    ///
    /// * `session` - What the panels remember.
    /// * `grip` - What was clicked. Nothing changes if it is not a key.
    /// * `is_added` - Whether the other curves stay selected.
    fn choose_curves(&self, session: &mut Session, grip: Option<&Grip>, is_added: bool) {
        let keys = match grip {
            Some(Grip::Keys(keys)) => keys.as_slice(),
            Some(Grip::Handle(..)) | None => return,
        };
        if !is_added {
            session.curves = CurveSet::default();
        }
        for key in keys.iter().filter(|_| self.has_values) {
            session.curves.set(key.entity, key.target, true);
        }
    }

    /// The user drags a key, or a handle. A key that is not selected becomes the only
    /// one that is.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the panel can read and change.
    /// * `session` - What the panels remember.
    /// * `shown` - What the panel lists.
    /// * `grip` - What they drag.
    /// * `origin` - Where the mouse started, on the screen.
    fn pull(
        &mut self,
        ctx: &PanelContext,
        session: &mut Session,
        shown: &Shown,
        grip: &Grip,
        origin: Pos2,
    ) {
        let kind = match grip {
            Grip::Keys(keys) => {
                if !keys.iter().all(|key| key.is_selected(session)) {
                    select(session, Some(grip), false);
                    self.choose_curves(session, Some(grip), false);
                }
                Kind::Move
            }
            Grip::Handle(key, is_right) => {
                Kind::Handle(key.entity, key.target.clone(), key.index, *is_right)
            }
        };
        self.start(ctx, session, shown, kind, origin);
        if let Some(transform) = &mut self.transform {
            transform.is_held = true;
        }
    }

    /// Starts to change the selected keys, until the user accepts it or not. Nothing
    /// starts during the game, or without keys that can change.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the panel can read and change.
    /// * `session` - What the panels remember.
    /// * `shown` - What the panel lists.
    /// * `kind` - What the mouse does to them.
    /// * `origin` - Where the mouse starts, on the screen.
    fn start(
        &mut self,
        ctx: &PanelContext,
        session: &mut Session,
        shown: &Shown,
        kind: Kind,
        origin: Pos2,
    ) {
        if ctx.game != GameState::Stopped {
            return;
        }
        let original = Edit::of_keys(ctx.world, &self.free_keys(shown, session));
        let factors = shown.channels.iter();
        let factors = factors.map(|it| ((it.entity, it.curve.target.clone()), it.factor));
        let mut transform = Transform::new(kind, original, factors.collect(), self.point(origin));
        if !self.has_values {
            transform.only = Some(Direction::Time);
        }
        if transform.is_possible(ctx.world) {
            self.before.clone_from(&session.keys);
            session.moves(true);
            self.transform = Some(transform);
        }
    }

    /// Shows what is being moved, until the user accepts it or not.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the area is drawn.
    /// * `ctx` - What the panel can read and change.
    /// * `session` - What the panels remember.
    fn go_on(&mut self, ui: &mut Ui, ctx: &mut PanelContext, session: &mut Session) {
        let taken = self.transform.take();
        let Some(mut transform) = taken.filter(|it| it.is_possible(ctx.world)) else {
            return;
        };
        listen(ui, &mut transform, self.has_values);
        let is_pressed = |key| ui.input(|input| input.key_pressed(key));
        let clicked = |button| ui.input(|input| input.pointer.button_pressed(button));
        let is_released = ui.input(|input| !input.pointer.primary_down());
        let is_cancelled = is_pressed(Key::Escape) || clicked(PointerButton::Secondary);
        let is_accepted = match transform.is_held {
            true => is_released,
            false => clicked(PointerButton::Primary) || is_pressed(Key::Enter),
        };
        let mouse = ui.ctx().pointer_latest_pos().unwrap_or_default();
        let pull = Pull {
            mouse: self.point(mouse),
            units: vec2(1.0 / self.time.scale, 1.0 / self.value.scale),
            snaps: !ui.input(|input| input.modifiers.command),
        };
        self.describe(ui, &transform, pull);
        match is_cancelled {
            true => session.select(self.before.clone()),
            false => transform.act(pull, ctx, is_accepted),
        }
        session.moves(!is_cancelled && !is_accepted);
        match is_cancelled || is_accepted {
            true => self.is_released = false,
            false => self.transform = Some(transform),
        }
        ui.request_repaint();
    }

    /// Writes how far keys are moved, in a corner.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the area is drawn.
    /// * `transform` - What is being done.
    /// * `pull` - What the mouse and the keyboard say.
    fn describe(&self, ui: &Ui, transform: &Transform, pull: Pull) {
        let text = transform.describe(pull);
        let theme = Theme::of(ui);
        let place = self.area.shrink(8.0);
        let place = place.with_max_y(place.top() + 18.0);
        let font = FontId::monospace(11.0);
        line_text(ui, place, &text, font, theme.text, Align2::LEFT_CENTER);
    }

    /// Does what the user asks for. Nothing is done while keys are moved.
    ///
    /// Copied keys also give a text to the clipboard: without one, the system does not
    /// tell when the user pastes.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the area is drawn.
    /// * `ctx` - What the panel can read and change.
    /// * `session` - What the panels remember.
    /// * `shown` - What the panel lists.
    /// * `action` - What to do.
    pub fn act(
        &mut self,
        ui: &Ui,
        ctx: &mut PanelContext,
        session: &mut Session,
        shown: &Shown,
        action: Do,
    ) {
        if session.is_moving() {
            return;
        }
        let mouse = ui.ctx().pointer_latest_pos();
        let mouse = mouse.unwrap_or(self.area.center());
        let timeline = timeline::of(ctx.world).1;
        match action {
            Do::SelectAll => self.select_each(session, shown, |_| true),
            Do::SelectNone => self.select_each(session, shown, |_| false),
            Do::Invert => self.select_each(session, shown, |was_in| !was_in),
            Do::Move => self.start(ctx, session, shown, Kind::Move, mouse),
            Do::Duplicate => self.start(ctx, session, shown, Kind::Duplicate, mouse),
            Do::Scale => {
                let pivot = self.pivot(shown, session);
                self.start(ctx, session, shown, Kind::Scale(pivot), mouse);
            }
            Do::Delete | Do::Change(_) => {
                let keys = CurveKeys::list(&self.free_keys(shown, session));
                if keys.is_empty() {
                    return;
                }
                match action {
                    Do::Change(change) => {
                        let new = ChangeKeys::default().with(change);
                        ctx.commands.act(&ChangeKeys { keys, ..new });
                    }
                    _ => ctx.commands.act(&DeleteKeys { keys }),
                }
            }
            Do::Copy => {
                session.copied = copy(ctx.world, &self.chosen_keys(session));
                if !session.copied.is_empty() {
                    let keys = session.copied.iter();
                    let lines = keys.map(|it| format!("{}\t{}", it.key.frame, it.key.value));
                    ui.copy_text(lines.collect::<Vec<_>>().join("\n"));
                }
            }
            Do::Paste => {
                let goals = ctx.selection.entities();
                let curves = paste(ctx.world, &session.copied, goals, session.frame);
                if !curves.is_empty() {
                    ctx.commands.act(&SetKeys { curves });
                }
            }
            Do::Insert => {
                let properties = self.wanted(ctx, session, shown);
                if !properties.is_empty() {
                    ctx.commands.act(&InsertKeys {
                        properties,
                        frame: Some(session.frame),
                        ..InsertKeys::default()
                    });
                }
            }
            Do::Extrapolate(extrapolation) => {
                let curves = CurveOf::list(&self.chosen_curves(shown, session));
                if !curves.is_empty() {
                    ctx.commands.act(&ChangeCurves {
                        curves,
                        extrapolation: Some(extrapolation),
                        ..ChangeCurves::default()
                    });
                }
            }
            Do::ViewAll => self.fit(shown, session, false),
            Do::ViewSelected => self.fit(shown, session, true),
            Do::Play => session.toggle_play(),
            Do::First => session.go_to(timeline.start as f32),
            Do::Last => session.go_to(timeline.end as f32),
            Do::PreviousFrame => session.go_to((session.frame - 1.0).ceil()),
            Do::NextFrame => session.go_to((session.frame + 1.0).floor()),
            Do::PreviousKey | Do::NextKey => {
                let is_next = action == Do::NextKey;
                if let Some(frame) = self.neighbor(shown, session, is_next) {
                    session.go_to(frame);
                }
            }
            Do::Open(menu) => self.menu = Some((menu, mouse)),
        }
    }

    /// Selects some of the keys that are there, and no curve.
    ///
    /// # Arguments
    ///
    /// * `session` - What the panels remember.
    /// * `shown` - What the panel lists.
    /// * `is_chosen` - Whether to select a key, from whether it was selected.
    fn select_each(&self, session: &mut Session, shown: &Shown, is_chosen: fn(bool) -> bool) {
        let old = std::mem::take(&mut session.keys);
        session.curves = CurveSet::default();
        for channel in self.visible(shown, session) {
            let target = &channel.curve.target;
            for index in 0..channel.curve.keys.len() {
                if is_chosen(old.contains(channel.entity, target, index)) {
                    session.keys.add(channel.entity, target, index);
                }
            }
        }
    }

    /// The point that does not move while keys are scaled: the current frame, or the
    /// middle of the selected keys in the graph.
    ///
    /// # Arguments
    ///
    /// * `shown` - What the panel lists.
    /// * `session` - What the panels remember.
    fn pivot(&self, shown: &Shown, session: &Session) -> Vec2 {
        if !self.has_values {
            return vec2(session.frame, 0.0);
        }
        let mut points = Vec::new();
        for channel in self.visible(shown, session) {
            let chosen = session.keys.of(channel.entity, &channel.curve.target);
            let chosen = chosen.into_iter().flatten();
            let chosen = chosen.filter_map(|index| channel.curve.keys.get(*index));
            points.extend(chosen.map(|key| key.point() * vec2(1.0, channel.factor)));
        }
        let low = points.iter().copied().reduce(Vec2::min);
        let high = points.iter().copied().reduce(Vec2::max);
        (low.unwrap_or_default() + high.unwrap_or_default()) / 2.0
    }

    /// The selected curves, or those of the selected keys.
    ///
    /// # Arguments
    ///
    /// * `shown` - What the panel lists.
    /// * `session` - What the panels remember.
    fn chosen_curves(&self, shown: &Shown, session: &Session) -> CurveSet {
        if !session.curves.is_empty() {
            return session.curves.clone();
        }
        let mut curves = CurveSet::default();
        for channel in self.visible(shown, session) {
            let target = &channel.curve.target;
            if session.keys.of(channel.entity, target).is_some() {
                curves.set(channel.entity, target, true);
            }
        }
        curves
    }

    /// What gets a key: the selected curves, or all of them, or else where objects are.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the panel can read and change.
    /// * `session` - What the panels remember.
    /// * `shown` - What the panel lists.
    fn wanted(&self, ctx: &PanelContext, session: &Session, shown: &Shown) -> Vec<Wanted> {
        if !session.curves.is_empty() {
            let curves = session.curves.iter();
            return curves
                .map(|(it, target)| Wanted::curve(it, target))
                .collect();
        }
        if shown.channels.is_empty() {
            return placement(ctx.selection.entities());
        }
        let channels = self.visible(shown, session).into_iter();
        channels
            .map(|it| Wanted::curve(it.entity, &it.curve.target))
            .collect()
    }

    /// The closest frame that has a key, on a side of the current one.
    ///
    /// # Arguments
    ///
    /// * `shown` - What the panel lists.
    /// * `session` - What the panels remember.
    /// * `is_next` - Whether to look after the current frame, and not before.
    fn neighbor(&self, shown: &Shown, session: &Session, is_next: bool) -> Option<f32> {
        /// Keys closer than that are on the current frame.
        const SAME: f32 = 0.01;
        let now = session.frame;
        let channels = self.visible(shown, session).into_iter();
        let frames = channels.flat_map(|it| it.curve.keys.iter().map(|key| key.frame));
        match is_next {
            true => frames.filter(|it| *it > now + SAME).min_by(f32::total_cmp),
            false => frames.filter(|it| *it < now - SAME).max_by(f32::total_cmp),
        }
    }

    /// Adds a key where the mouse is, on the only selected or visible curve.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the panel can read and change.
    /// * `session` - What the panels remember.
    /// * `shown` - What the panel lists.
    /// * `mouse` - Where the mouse is.
    fn add_key(
        &mut self,
        ctx: &mut PanelContext,
        session: &mut Session,
        shown: &Shown,
        mouse: Pos2,
    ) {
        let visible = self.visible(shown, session);
        let single = session.curves.single();
        let channel = visible.iter().find(|it| match single {
            Some((entity, target)) => it.entity == entity && it.curve.target == *target,
            None => visible.len() == 1,
        });
        let Some(channel) = channel.filter(|channel| !channel.curve.is_locked) else {
            return;
        };
        let point = self.point(mouse) / vec2(1.0, channel.factor);
        let key = NewKey {
            frame: point.x.round(),
            value: point.y,
            ..NewKey::default()
        };
        ctx.commands.act(&SetKeys {
            curves: vec![NewKeys {
                object: channel.entity,
                curve: channel.curve.target.clone(),
                keys: vec![key],
            }],
        });
    }
}

/// The place, the rotation and the scale of objects, to add keys for them.
///
/// # Arguments
///
/// * `entities` - The objects.
pub fn placement(entities: &[Entity]) -> Vec<Wanted> {
    use engine_api::ecs::Component;
    let properties = ["translation", "rotation", "scale"];
    let entities = entities.iter();
    entities
        .flat_map(|entity| properties.map(|it| Wanted::whole(*entity, Place::ID, it)))
        .collect()
}

/// Selects keys, and leaves the others as they are.
///
/// # Arguments
///
/// * `selected` - The keys that are selected.
/// * `keys` - Those to add.
fn add_all(selected: &mut KeySet, keys: &[KeyRef]) {
    for key in keys {
        selected.add(key.entity, key.target, key.index);
    }
}

/// Selects what was clicked, or nothing. If the others stay and all of it was selected,
/// it is not anymore.
///
/// # Arguments
///
/// * `session` - What the panels remember.
/// * `grip` - What was clicked.
/// * `is_added` - Whether the others stay selected.
fn select(session: &mut Session, grip: Option<&Grip>, is_added: bool) {
    let single;
    let keys = match grip {
        Some(Grip::Keys(keys)) => keys.as_slice(),
        Some(Grip::Handle(key, _)) => {
            single = [*key];
            &single
        }
        None => &[],
    };
    if !is_added {
        session.keys.clear();
    } else if !keys.is_empty() && keys.iter().all(|key| key.is_selected(session)) {
        for key in keys {
            session.keys.remove(key.entity, key.target, key.index);
        }
        return;
    }
    add_all(&mut session.keys, keys);
}

/// Selects every key at the frame of those.
///
/// # Arguments
///
/// * `session` - What the panels remember.
/// * `shown` - What the panel lists.
/// * `keys` - The keys. Only the first one counts, since they have the same frame.
fn select_column(session: &mut Session, shown: &Shown, keys: &[KeyRef]) {
    let same = |key: &KeyRef, channel: &Channel| {
        channel.entity == key.entity && channel.curve.target == *key.target
    };
    let frame = keys.first().and_then(|key| {
        let channel = shown.channels.iter().find(|it| same(key, it))?;
        Some(channel.curve.keys.get(key.index)?.frame)
    });
    let Some(frame) = frame else { return };
    session.keys.clear();
    for channel in &shown.channels {
        if let Some(index) = channel.curve.key_at(frame) {
            let target = &channel.curve.target;
            session.keys.add(channel.entity, target, index);
        }
    }
}

/// Follows the keyboard while keys are moved: X and Y keep a single direction, and
/// digits write a number.
///
/// # Arguments
///
/// * `ui` - Where the area is drawn.
/// * `transform` - What is being done.
/// * `has_values` - Whether values can change too.
fn listen(ui: &Ui, transform: &mut Transform, has_values: bool) {
    let is_pressed = |key| ui.input(|input| input.key_pressed(key));
    if has_values && !matches!(transform.kind, Kind::Handle(..)) {
        for (key, direction) in [(Key::X, Direction::Time), (Key::Y, Direction::Value)] {
            if is_pressed(key) {
                let other = Some(direction).filter(|it| transform.only != Some(*it));
                transform.only = other;
            }
        }
    }
    if is_pressed(Key::Backspace) {
        transform.typed.pop();
    }
    ui.input(|input| {
        for event in &input.events {
            if let Event::Text(text) = event {
                let text = text.replace(',', ".");
                let is_number = |letter: char| letter.is_ascii_digit() || "-.".contains(letter);
                transform
                    .typed
                    .extend(text.chars().filter(|it| is_number(*it)));
            }
        }
    });
}

/// Where the area remembers what the mouse does.
///
/// # Arguments
///
/// * `ui` - Where the area is drawn.
pub fn id(ui: &Ui) -> Id {
    ui.scope_id().with("canvas")
}
