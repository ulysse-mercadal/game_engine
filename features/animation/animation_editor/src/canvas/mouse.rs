//! What the mouse does to the keys: it selects them, takes them, or adds one.

use super::{Canvas, Dot, Grip, KeyRef};
use crate::key_actions::{NewKey, NewKeys, SetKeys};
use crate::keyboard::KeyMenu;
use crate::session::{CurveSet, KeySet, Session};
use crate::shown::{Channel, Shown};
use crate::transform::Kind;
use editor_api::PanelContext;
use editor_api::egui::{
    CursorIcon, Key, Modifiers, PointerButton, Pos2, Rect, Response, StrokeKind, Ui,
};
use editor_api::ui_kit::Theme;
use glam::vec2;

/// How close to a key the mouse takes it, in points.
const REACH: f32 = 9.0;

impl Canvas {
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
    pub(super) fn point_at(
        &mut self,
        ui: &mut Ui,
        ctx: &mut PanelContext,
        session: &mut Session,
        shown: &Shown,
        response: &Response,
        dots: &[Dot],
    ) {
        let modifiers = ui.input(|input| input.modifiers);
        if let Some(mouse) = response.hover_pos()
            && closest(dots, mouse).is_some()
        {
            ui.set_cursor_icon(CursorIcon::PointingHand);
        }
        if response.drag_started_by(PointerButton::Primary) {
            let origin = ui.input(|input| input.pointer.press_origin());
            let origin = origin.unwrap_or(self.area.center());
            match closest(dots, origin) {
                Some(grip) => self.pull(ctx, session, shown, grip, origin),
                None => self.corner = Some(origin),
            }
        } else if response.clicked()
            && let Some(mouse) = response.interact_pointer_pos()
        {
            let grip = closest(dots, mouse);
            self.click(ctx, session, shown, grip, mouse, modifiers);
        } else if response.secondary_clicked()
            && let Some(mouse) = response.interact_pointer_pos()
        {
            let grip = closest(dots, mouse);
            if let Some(Grip::Keys(keys)) = grip
                && !keys.iter().all(|key| key.is_selected(session))
            {
                select(session, grip, false);
            }
            self.menu = Some((KeyMenu::Everything, mouse));
        }
        self.select_box(ui, session, dots, modifiers.shift);
    }

    /// Selects what the user clicks, or nothing. In the graph, a click with the command key adds a
    /// keyframe there instead. With the alt key, a click on a keyframe selects all those of the
    /// same frame.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the panel can read and change.
    /// * `session` - What the panels remember.
    /// * `shown` - What the panel lists.
    /// * `grip` - What is under the mouse.
    /// * `mouse` - Where the mouse is.
    /// * `modifiers` - The keys of the keyboard that are held.
    fn click(
        &mut self,
        ctx: &mut PanelContext,
        session: &mut Session,
        shown: &Shown,
        grip: Option<&Grip>,
        mouse: Pos2,
        modifiers: Modifiers,
    ) {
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

/// What the mouse takes at a place: the closest thing, or the one on top if several are as
/// close. `None` if nothing is close enough.
///
/// # Arguments
///
/// * `dots` - What is drawn there, the last one on top.
/// * `place` - The place on the screen.
fn closest<'a, 'b>(dots: &'a [Dot<'b>], place: Pos2) -> Option<&'a Grip<'b>> {
    let near = dots.iter().rev();
    let near = near.map(|dot| (dot, dot.place.distance(place)));
    let near = near.filter(|(_, distance)| *distance <= REACH);
    near.min_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(dot, _)| &dot.grip)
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
