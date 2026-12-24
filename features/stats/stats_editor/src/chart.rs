use editor_api::egui::{Align2, FontId, Rect, Sense, Shape, Ui, pos2, vec2};
use editor_api::ui_kit::{Theme, line_text};
use std::collections::VecDeque;
use std::time::Duration;

/// How many frames are shown.
const LENGTH: usize = 180;
/// Time of a frame at 60 images per second, in milliseconds.
const TARGET: f32 = 1000.0 / 60.0;
/// The top of the chart. A longer frame, such as the first ones, would crush the others.
const TOP: f32 = 20.0;

/// The time that the processor took for the last frames, in milliseconds.
#[derive(Default)]
pub struct Chart {
    times: VecDeque<f32>,
}

impl Chart {
    pub fn add(&mut self, time: Duration) {
        if self.times.len() == LENGTH {
            self.times.pop_front();
        }
        self.times.push_back(time.as_secs_f32() * 1000.0);
    }

    pub fn ui(&self, ui: &mut Ui, height: f32) {
        self.legend(ui);
        let theme = Theme::of(ui);
        let space = vec2(ui.available_width(), height.max(40.0));
        let (area, _) = ui.allocate_exact_size(space, Sense::hover());
        let painter = ui.painter().with_clip_rect(area);
        painter.rect_filled(area, 8.0, theme.field);
        let y = |time: f32| area.bottom() - time.min(TOP) / (TOP * 1.02) * area.height();
        let ends = [pos2(area.left(), y(TARGET)), pos2(area.right(), y(TARGET))];
        painter.extend(Shape::dashed_line(&ends, (1.0, theme.muted), 5.0, 4.0));
        let step = area.width() / (LENGTH - 1) as f32;
        let start = area.right() - step * self.times.len().saturating_sub(1) as f32;
        let points = self.times.iter().enumerate();
        let points = points.map(|(index, time)| pos2(start + step * index as f32, y(*time)));
        painter.line(points.collect(), (1.5, theme.warning));
    }

    fn legend(&self, ui: &mut Ui) {
        let theme = Theme::of(ui);
        let space = vec2(ui.available_width(), 22.0);
        let (area, _) = ui.allocate_exact_size(space, Sense::hover());
        let mark = area.left_center() + vec2(5.0, 0.0);
        let mark = Rect::from_center_size(mark, vec2(10.0, 2.0));
        ui.painter().rect_filled(mark, 1.0, theme.warning);
        let last = self.times.back().copied().unwrap_or_default();
        let mut left = area.left() + 16.0;
        let small = FontId::proportional(11.0);
        for (text, font, color, gap) in [
            (
                "CPU".to_owned(),
                FontId::proportional(12.0),
                theme.secondary,
                6.0,
            ),
            (
                format!("{last:.1} ms"),
                FontId::monospace(11.0),
                theme.text,
                14.0,
            ),
            (
                "Pointillé : 16.7 ms (60 i/s)".to_owned(),
                small,
                theme.muted,
                0.0,
            ),
        ] {
            let place = area.with_min_x(left);
            let shown = line_text(ui, place, &text, font, color, Align2::LEFT_CENTER);
            left = shown.area.right() + gap;
        }
    }
}
