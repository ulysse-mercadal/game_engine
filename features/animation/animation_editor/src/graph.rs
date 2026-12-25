//! The curves themselves, with their handles.

use crate::canvas::{self, Canvas, Dot, Grip, KeyRef};
use crate::dope_sheet::{Areas, keyboard_of, nothing};
use crate::session::Session;
use crate::shown::{Channel, Shown};
use crate::{keyboard, list, ruler, shown, timeline, transport};
use animation_types::Evaluator;
use editor_api::egui::{
    Align2, Color32, FontId, KeyboardShortcut, Painter, Pos2, Rect, ScrollArea, Sense, Shape, Ui,
    UiBuilder, pos2, vec2,
};
use editor_api::ui_kit::{Icon, Theme, line_text, size};
use editor_api::{Panel, PanelContext};
use engine_api::Extensions;
use engine_api::ecs::Entity;
use glam::Vec2;

/// Between two points of a curve, on the screen.
const STEP: f32 = 2.0;
/// Between the lines for the values.
const GAP: f32 = 32.0;
/// Radius of a key.
const KEY: f32 = 4.0;
const HANDLE: f32 = 3.0;

pub struct Graph {
    canvas: Canvas,
    /// Whose curves were shown whole.
    fitted: Option<Vec<Entity>>,
}

impl Default for Graph {
    fn default() -> Self {
        Self {
            canvas: Canvas::new(true),
            fitted: None,
        }
    }
}

impl Panel for Graph {
    fn title(&self) -> &str {
        "Curves"
    }

    fn icon(&self) -> Icon {
        Icon::Curve
    }

    fn shortcuts(&self) -> Vec<KeyboardShortcut> {
        keyboard::shortcuts()
    }

    fn is_busy(&self) -> bool {
        self.canvas.is_moving()
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        shown::show(ui, ctx, |ui, ctx, session, shown| {
            self.draw(ui, ctx, session, shown);
        });
    }
}

impl Graph {
    /// Draws the panel, and does what the user asks for. When other objects are shown,
    /// the view goes to all their keys.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    /// * `ctx` - What the panel can read and change.
    /// * `session` - What the panels remember.
    /// * `shown` - What the panel lists.
    fn draw(&mut self, ui: &mut Ui, ctx: &mut PanelContext, session: &mut Session, shown: &Shown) {
        let panel = ui.max_rect();
        let clicked = transport::transport(ui, ctx, session);
        let areas = Areas::of(ui.available_rect_before_wrap());
        self.canvas.area = areas.keys;
        let mut entities: Vec<_> = shown.channels.iter().map(|it| it.entity).collect();
        entities.dedup();
        let (_, timeline) = timeline::of(ctx.world);
        if self.fitted.as_ref() != Some(&entities) {
            self.canvas.show_length(&timeline);
            self.canvas.fit(shown, session, false);
            self.fitted = Some(entities);
        }
        ruler::ruler(ui, areas.ruler, &self.canvas.time, &timeline, session);
        let pressed = match session.is_moving() {
            true => None,
            false => keyboard_of(ui, panel, areas.list, ctx, session),
        };
        rows(ui, areas.list, ctx, session, shown);

        let theme = Theme::of(ui);
        let mut inside = ui.new_child(UiBuilder::new().max_rect(areas.keys));
        inside.set_clip_rect(areas.keys.intersect(ui.clip_rect()));
        let painter = inside.painter().clone();
        ruler::columns(&painter, areas.keys, &self.canvas.time, &timeline, theme);
        self.values(&inside, theme);
        let dots = self.curves(&painter, theme, ctx, session, shown);
        ruler::playhead(&painter, areas.keys, &self.canvas.time, session, theme);
        if shown.channels.is_empty() {
            nothing(&mut inside, ctx);
        }
        let id = canvas::id(&inside);
        let response = inside.interact(areas.keys, id, Sense::click_and_drag());
        let canvas = &mut self.canvas;
        canvas.respond(&mut inside, ctx, session, shown, &response, &dots);
        for action in clicked.into_iter().chain(pressed) {
            self.canvas.act(&inside, ctx, session, shown, action);
        }
    }

    /// The numbers on the left, and their lines.
    ///
    /// The zero is written without a sign, which rounding could give it.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    /// * `theme` - The colors of the editor.
    fn values(&self, ui: &Ui, theme: &Theme) {
        let area = self.canvas.area;
        let (marks, step) = self.canvas.value.marks(area.height(), GAP, 0.0);
        let decimals = (-step.log10().floor()).max(0.0) as usize;
        for value in marks {
            let y = area.bottom() - self.canvas.value.place(value);
            let is_zero = value.abs() < step / 2.0;
            let color = if is_zero { theme.line } else { theme.thin_line };
            ui.painter().hline(area.x_range(), y, (1.0, color));
            let place = Rect::from_min_size(pos2(area.left() + 6.0, y - 14.0), vec2(80.0, 14.0));
            let value = if is_zero { 0.0 } else { value };
            let text = format!("{value:.decimals$}");
            let font = FontId::monospace(10.0);
            line_text(ui, place, &text, font, theme.muted, Align2::LEFT_CENTER);
        }
    }

    /// Draws the curves, and returns what the mouse can take.
    ///
    /// # Arguments
    ///
    /// * `painter` - What draws over the area of the curves.
    /// * `theme` - The colors of the editor.
    /// * `ctx` - What the panel can read and change.
    /// * `session` - What the panels remember.
    /// * `shown` - What the panel lists.
    fn curves<'a>(
        &self,
        painter: &Painter,
        theme: &Theme,
        ctx: &PanelContext,
        session: &Session,
        shown: &Shown<'a>,
    ) -> Vec<Dot<'a>> {
        let extensions = ctx.world.resource::<Extensions>();
        let Some(evaluator) = extensions.as_deref().map(Evaluator::new) else {
            return Vec::new();
        };
        let mut dots = Vec::new();
        for channel in self.canvas.visible(shown, session) {
            let mut color = list::color(theme, channel);
            let is_chosen = session
                .curves
                .contains(channel.entity, &channel.curve.target);
            let is_faded = !session.curves.is_empty() && !is_chosen;
            if channel.curve.is_muted || is_faded {
                color = color.gamma_multiply(0.3);
            }
            let width = if is_chosen { 2.0 } else { 1.3 };
            let points = self.points(&evaluator, channel);
            if channel.curve.is_muted {
                painter.extend(Shape::dashed_line(&points, (width, color), 4.0, 4.0));
            } else {
                painter.line(points, (width, color));
            }
            self.keys(
                painter, theme, &evaluator, session, channel, color, &mut dots,
            );
        }
        dots
    }

    /// The curve on the screen, going through every key.
    ///
    /// What is far outside is brought closer: the precision would not be enough to draw
    /// it.
    ///
    /// # Arguments
    ///
    /// * `evaluator` - What computes the curves.
    /// * `channel` - The curve.
    fn points(&self, evaluator: &Evaluator, channel: &Channel) -> Vec<Pos2> {
        let (area, time) = (self.canvas.area, &self.canvas.time);
        /// Before a key where the value jumps.
        const JUST_BEFORE: f32 = 1e-3;
        let steps = (area.width() / STEP).ceil() as usize;
        let mut frames: Vec<_> = (0..=steps)
            .map(|step| time.number(step as f32 * STEP))
            .collect();
        let [first, last] = [time.number(0.0), time.number(area.width())];
        let keys = channel.curve.keys.iter().map(|key| key.frame);
        let keys = keys.filter(|frame| (first..=last).contains(frame));
        frames.extend(keys.flat_map(|frame| [frame - JUST_BEFORE, frame]));
        frames.sort_by(f32::total_cmp);
        let points = frames.into_iter().filter_map(|frame| {
            let value = evaluator.value(channel.curve, frame)? * channel.factor;
            let place = self.canvas.place(Vec2::new(frame, value));
            let y = place.y.clamp(area.top() - 1e4, area.bottom() + 1e4);
            Some(pos2(place.x, y))
        });
        points.collect()
    }

    /// Draws the keys of a curve, with the handles of those that are selected.
    ///
    /// It also draws the first key on each side of the view, whose handle may be in it.
    ///
    /// A handle is only there if the segment on its side uses it.
    ///
    /// # Arguments
    ///
    /// * `painter` - What draws over the area of the curves.
    /// * `theme` - The colors of the editor.
    /// * `evaluator` - What computes the curves.
    /// * `session` - What the panels remember.
    /// * `channel` - The curve.
    /// * `color` - The color of the curve.
    /// * `dots` - What the mouse can take, which gets the keys and the handles.
    #[allow(clippy::too_many_arguments)]
    fn keys<'a>(
        &self,
        painter: &Painter,
        theme: &Theme,
        evaluator: &Evaluator,
        session: &Session,
        channel: &Channel<'a>,
        color: Color32,
        dots: &mut Vec<Dot<'a>>,
    ) {
        let keys = &channel.curve.keys;
        let time = &self.canvas.time;
        let last = time.number(self.canvas.area.width());
        let first = keys.partition_point(|key| key.frame < time.number(0.0));
        let last = keys.partition_point(|key| key.frame <= last) + 1;
        let seen = keys.iter().enumerate().take(last);
        for (index, key) in seen.skip(first.saturating_sub(1)) {
            let factor = Vec2::new(1.0, channel.factor);
            let place = self.canvas.place(key.point() * factor);
            let key_ref = KeyRef {
                entity: channel.entity,
                target: &channel.curve.target,
                index,
            };
            let is_selected = key_ref.is_selected(session);
            let owner = index.checked_sub(1).map_or(key, |before| &keys[before]);
            let has_left = evaluator.has_handles(owner);
            let has_right = evaluator.has_handles(key);
            for (is_right, is_used, handle) in
                [(false, has_left, key.left), (true, has_right, key.right)]
            {
                if !is_selected || !is_used || channel.curve.is_locked {
                    continue;
                }
                let end = self.canvas.place((key.point() + handle.offset) * factor);
                painter.line_segment([place, end], (1.0, theme.green_text));
                painter.circle(end, HANDLE, theme.panel, (1.0, theme.green_text));
                dots.push(Dot {
                    place: end,
                    grip: Grip::Handle(key_ref, is_right),
                });
            }
            let fill = if is_selected { theme.green } else { color };
            painter.circle(place, KEY, fill, (1.0, theme.background));
            dots.push(Dot {
                place,
                grip: Grip::Keys(vec![key_ref]),
            });
        }
    }
}

/// The list of the curves, where the user can hide some.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `area` - Where the list is.
/// * `ctx` - What the panel can read and change.
/// * `session` - What the panels remember.
/// * `shown` - What the panel lists.
fn rows(ui: &mut Ui, area: Rect, ctx: &mut PanelContext, session: &mut Session, shown: &Shown) {
    let mut inside = ui.new_child(UiBuilder::new().max_rect(area));
    inside.set_clip_rect(area.intersect(ui.clip_rect()));
    inside.spacing_mut().item_spacing.y = 0.0;
    let list = ScrollArea::vertical().auto_shrink(false);
    list.show_rows(&mut inside, size::ROW, shown.rows.len(), |ui, visible| {
        for row in &shown.rows[visible] {
            let space = vec2(ui.available_width(), size::ROW);
            let (_, line) = ui.allocate_space(space);
            list::row(ui, line, ctx, session, shown, row, true);
        }
    });
}
