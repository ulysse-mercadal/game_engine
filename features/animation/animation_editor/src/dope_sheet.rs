//! Every key on a timeline, with a line for each curve.

use crate::canvas::{self, Canvas, Dot, Grip, KeyRef};
use crate::session::Session;
use crate::shown::{Channel, RowKind, Shown};
use crate::{keyboard, list, ruler, shown, timeline, transport};
use editor_api::egui::scroll_area::ScrollSource;
use editor_api::egui::{
    Color32, Context, KeyboardShortcut, Painter, Pos2, Rect, ScrollArea, Sense, Shape, Ui, pos2,
    vec2,
};
use editor_api::ui_kit::{Icon, Theme, empty_state, size, tr};
use editor_api::{Panel, PanelContext};
use std::collections::BTreeMap;

/// Half of a key.
const KEY: f32 = 5.0;
/// Of the list of curves.
const LIST: f32 = 240.0;

pub struct DopeSheet {
    canvas: Canvas,
    /// The frames were chosen once.
    is_ready: bool,
}

impl Default for DopeSheet {
    fn default() -> Self {
        Self {
            canvas: Canvas::new(false),
            is_ready: false,
        }
    }
}

impl Panel for DopeSheet {
    fn title(&self) -> &str {
        "Timeline"
    }

    fn icon(&self) -> Icon {
        Icon::Animation
    }

    fn shortcuts(&self) -> Vec<KeyboardShortcut> {
        keyboard::shortcuts()
    }

    fn is_busy(&self) -> bool {
        self.canvas.is_moving()
    }

    fn follow(&mut self, window: &Context, ctx: &mut PanelContext) {
        timeline::stop_unseen(window, ctx);
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        shown::show(ui, ctx, |ui, ctx, session, shown| {
            self.draw(ui, ctx, session, shown);
        });
    }
}

/// The areas of a panel with a list on its left.
pub struct Areas {
    pub list: Rect,
    pub ruler: Rect,
    pub keys: Rect,
}

impl Areas {
    /// Shares a panel between the list, the ruler and the keys.
    ///
    /// # Arguments
    ///
    /// * `area` - Where the panel is, below its buttons.
    pub fn of(area: Rect) -> Self {
        let left = area.left() + LIST.min(area.width() * 0.4).round();
        let top = area.top() + ruler::HEIGHT;
        let below = area.with_min_y(top.min(area.bottom()));
        Self {
            list: below.with_max_x(left),
            ruler: area.with_min_x(left).with_max_y(below.top()),
            keys: below.with_min_x(left),
        }
    }
}

impl DopeSheet {
    /// Draws the panel, and does what the user asks for.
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
        let (_, timeline) = timeline::of(ctx.world);
        let areas = Areas::of(ui.available_rect_before_wrap());
        let theme = Theme::of(ui);
        self.canvas.area = areas.keys;
        if !std::mem::replace(&mut self.is_ready, true) {
            self.canvas.show_length(&timeline);
        }
        ruler::ruler(ui, areas.ruler, &self.canvas.time, &timeline, session);
        let painter = ui.painter().with_clip_rect(areas.keys);
        ruler::columns(&painter, areas.keys, &self.canvas.time, &timeline, theme);
        let pressed = match session.is_moving() {
            true => None,
            false => keyboard_of(ui, panel, areas.list, ctx, session),
        };
        self.rows(ui, &areas, ctx, session, shown);
        ruler::playhead(&painter, areas.keys, &self.canvas.time, session, theme);
        if shown.channels.is_empty() {
            let mut inside = ui.new_child(editor_api::egui::UiBuilder::new().max_rect(areas.keys));
            nothing(&mut inside, ctx);
        }
        for action in clicked.into_iter().chain(pressed) {
            self.canvas.act(ui, ctx, session, shown, action);
        }
    }

    /// The lines of the list, with their keys, in a list that scrolls.
    ///
    /// Over the keys, the wheel gets closer to them instead of scrolling.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    /// * `areas` - Where the parts of the panel are.
    /// * `ctx` - What the panel can read and change.
    /// * `session` - What the panels remember.
    /// * `shown` - What the panel lists.
    fn rows(
        &mut self,
        ui: &mut Ui,
        areas: &Areas,
        ctx: &mut PanelContext,
        session: &mut Session,
        shown: &Shown,
    ) {
        let all = areas.list.union(areas.keys);
        let mut inside = ui.new_child(editor_api::egui::UiBuilder::new().max_rect(all));
        inside.set_clip_rect(all.intersect(ui.clip_rect()));
        let is_over_keys = ui.rect_contains_pointer(areas.keys);
        let source = ScrollSource {
            mouse_wheel: !is_over_keys,
            ..ScrollSource::default()
        };
        let area = ScrollArea::vertical()
            .auto_shrink(false)
            .scroll_source(source);
        area.show_viewport(&mut inside, |ui, seen| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let top = ui.max_rect().top();
            ui.set_height(shown.rows.len() as f32 * size::ROW);
            let mut dots = Vec::new();
            let first = (seen.top() / size::ROW) as usize;
            let last = (seen.bottom() / size::ROW).ceil() as usize;
            let last = last.min(shown.rows.len());
            for (index, row) in shown.rows.iter().enumerate().take(last).skip(first) {
                let line = Rect::from_min_size(
                    pos2(all.left(), top + index as f32 * size::ROW),
                    vec2(all.width(), size::ROW),
                );
                let place = line.with_max_x(areas.list.right());
                list::row(ui, place, ctx, session, shown, row, false);
                let place = line.with_min_x(areas.keys.left());
                let channels = &shown.channels[row.channels.clone()];
                self.line(ui, place, row.kind, channels, session, &mut dots);
            }
            let id = canvas::id(ui);
            let response = ui.interact(areas.keys, id, Sense::click_and_drag());
            let canvas = &mut self.canvas;
            canvas.respond(ui, ctx, session, shown, &response, &dots);
        });
    }

    /// Bars that link two keys with the same value that follow each other, since nothing moves
    /// between them.
    ///
    /// # Arguments
    ///
    /// * `painter` - What draws them.
    /// * `place` - Where the line of the curve is.
    /// * `channel` - The curve.
    /// * `theme` - The colors of the editor.
    fn bars(&self, painter: &Painter, place: Rect, channel: &Channel, theme: &Theme) {
        let x = |frame: f32| self.canvas.area.left() + self.canvas.time.place(frame);
        let height = place.center().y - 2.0..=place.center().y + 2.0;
        for keys in channel.curve.keys.windows(2) {
            if keys[0].value == keys[1].value {
                let width = x(keys[0].frame)..=x(keys[1].frame);
                let bar = Rect::from_x_y_ranges(width, height.clone());
                painter.rect_filled(bar, 2.0, theme.line);
            }
        }
    }

    /// The keys of some curves, on the same line. Only the line of a single curve has bars, see
    /// [`Self::bars`].
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    /// * `place` - Where the line is.
    /// * `kind` - What the line is for.
    /// * `channels` - The curves.
    /// * `session` - What the panels remember.
    /// * `dots` - What the mouse can take, which gets the keys.
    fn line<'a>(
        &self,
        ui: &Ui,
        place: Rect,
        kind: RowKind,
        channels: &[Channel<'a>],
        session: &Session,
        dots: &mut Vec<Dot<'a>>,
    ) {
        let theme = Theme::of(ui);
        let painter = ui.painter().with_clip_rect(place.intersect(ui.clip_rect()));
        if kind == RowKind::Summary {
            painter.rect_filled(place, 0.0, theme.header.gamma_multiply(0.7));
        }
        painter.hline(place.x_range(), place.bottom(), (1.0, theme.thin_line));
        let x = |frame: f32| self.canvas.area.left() + self.canvas.time.place(frame);
        if let [channel] = channels {
            self.bars(&painter, place, channel, theme);
        }
        for (_, (frame, keys)) in self.columns(channels, place) {
            let center = pos2(x(frame), place.center().y);
            let is_dimmed = channels
                .iter()
                .all(|it| it.curve.is_muted || it.curve.is_locked);
            let chosen = keys.iter().filter(|key| key.is_selected(session)).count();
            let fill = match (chosen == keys.len(), is_dimmed) {
                (true, _) => theme.green,
                (false, true) => theme.disabled,
                (false, false) => theme.secondary,
            };
            let outline = if chosen > 0 {
                theme.green
            } else {
                theme.background
            };
            diamond(&painter, center, fill, outline);
            let grip = Grip::Keys(keys);
            dots.push(Dot {
                place: center,
                grip,
            });
        }
    }

    /// The visible keys, those of the same frame together.
    ///
    /// # Arguments
    ///
    /// * `channels` - The curves.
    /// * `place` - Where the line is.
    fn columns<'a>(
        &self,
        channels: &[Channel<'a>],
        place: Rect,
    ) -> BTreeMap<i64, (f32, Vec<KeyRef<'a>>)> {
        /// Parts of a frame that are told apart.
        const PARTS: f32 = 100.0;
        let time = &self.canvas.time;
        let first = time.number(-KEY);
        let last = time.number(place.width() + KEY);
        let mut columns: BTreeMap<i64, (f32, Vec<KeyRef<'a>>)> = BTreeMap::new();
        for channel in channels {
            let curve = channel.curve;
            let start = curve.keys.partition_point(|key| key.frame < first);
            let keys = curve.keys.iter().enumerate().skip(start);
            for (index, key) in keys.take_while(|(_, key)| key.frame <= last) {
                let column = columns.entry((key.frame * PARTS).round() as i64);
                let (_, keys) = column.or_insert((key.frame, Vec::new()));
                keys.push(KeyRef {
                    entity: channel.entity,
                    target: &curve.target,
                    index,
                });
            }
        }
        columns
    }
}

/// What the keyboard asks for, when the mouse is over the panel. Over the list, the
/// keys that delete are for the curves.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `panel` - Where the panel is.
/// * `list` - Where its list is.
/// * `ctx` - What the panel can read and change.
/// * `session` - What the panels remember.
pub fn keyboard_of(
    ui: &Ui,
    panel: Rect,
    list: Rect,
    ctx: &mut PanelContext,
    session: &mut Session,
) -> Option<keyboard::Do> {
    let is_here = ui.rect_contains_pointer(panel) && !ui.ctx().text_edit_focused();
    if !is_here || list::delete_key(ui, list, ctx, session) {
        return None;
    }
    keyboard::pressed(ui)
}

/// Tells how to start, when nothing is animated.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `ctx` - What the panel can read and change.
pub fn nothing(ui: &mut Ui, ctx: &PanelContext) {
    let (title, help) = match ctx.selection.entities().is_empty() {
        true => (
            tr("No object is selected"),
            tr("Select an object of the scene to animate it."),
        ),
        false => (
            tr("This object is not animated"),
            tr("Press I to add keys for its position, its rotation and its scale."),
        ),
    };
    empty_state(ui, Icon::Animation, title, help);
}

/// Draws a key.
///
/// # Arguments
///
/// * `painter` - What draws it.
/// * `center` - Its middle.
/// * `fill` - Its color.
/// * `outline` - The color around it.
pub fn diamond(painter: &Painter, center: Pos2, fill: Color32, outline: Color32) {
    let corners = [
        vec2(0.0, -KEY),
        vec2(KEY, 0.0),
        vec2(0.0, KEY),
        vec2(-KEY, 0.0),
    ];
    let corners = corners.map(|corner| center + corner).to_vec();
    painter.add(Shape::convex_polygon(corners, fill, (1.0, outline)));
}
