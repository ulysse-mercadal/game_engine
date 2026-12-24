use editor_api::egui::{Align2, FontId, Rect, Sense, Shape, Ui, pos2, vec2};
use editor_api::ui_kit::{Theme, line_text};
use std::collections::VecDeque;
use std::time::Duration;

/// How long a frame stays in the chart, in seconds.
const LENGTH: f64 = 5.0;
/// The number beside the chart is an average, or it would change too fast to be read.
const AVERAGE: f64 = 0.5;
/// Time of a frame at 60 images per second, in milliseconds.
const TARGET: f32 = 1000.0 / 60.0;
/// The top of the chart. A longer frame, such as the first ones, would crush the others.
const TOP: f32 = 20.0;

/// The time that the processor took for the last frames.
#[derive(Default)]
pub struct Chart {
    frames: VecDeque<Frame>,
}

struct Frame {
    /// When it was drawn, in seconds.
    date: f64,
    /// What it cost, in milliseconds.
    cost: f32,
}

impl Chart {
    /// `now` is in seconds.
    pub fn add(&mut self, now: f64, cost: Duration) {
        let cost = cost.as_secs_f32() * 1000.0;
        self.frames.push_back(Frame { date: now, cost });
        // One more, for the line to reach the edge.
        while self.frames.get(1).is_some_and(|it| now - it.date > LENGTH) {
            self.frames.pop_front();
        }
    }

    /// Of the last frames, in milliseconds.
    fn average(&self) -> f32 {
        let Some(last) = self.frames.back() else {
            return 0.0;
        };
        let recent = self.frames.iter().rev();
        let recent = recent.take_while(|it| last.date - it.date <= AVERAGE);
        let (count, total) = recent.fold((0, 0.0), |(count, total), frame| {
            (count + 1, total + frame.cost)
        });
        total / count as f32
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
        // Time goes at the same speed, however often the window is drawn.
        let now = self.frames.back().map_or(0.0, |frame| frame.date);
        let x = |date: f64| area.right() - ((now - date) / LENGTH) as f32 * area.width();
        let points = self.frames.iter();
        let points = points.map(|frame| pos2(x(frame.date), y(frame.cost)));
        painter.line(points.collect(), (1.5, theme.warning));
    }

    fn legend(&self, ui: &mut Ui) {
        let theme = Theme::of(ui);
        let space = vec2(ui.available_width(), 22.0);
        let (area, _) = ui.allocate_exact_size(space, Sense::hover());
        let mark = area.left_center() + vec2(5.0, 0.0);
        let mark = Rect::from_center_size(mark, vec2(10.0, 2.0));
        ui.painter().rect_filled(mark, 1.0, theme.warning);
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
                format!("{:.1} ms", self.average()),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_last_seconds_are_kept() {
        let mut chart = Chart::default();
        for frame in 0..100 {
            chart.add(f64::from(frame) * 0.1, Duration::from_millis(4));
        }
        let first = chart.frames.front().unwrap();
        assert!((4.8..=4.9).contains(&first.date), "{}", first.date);
    }

    #[test]
    fn the_number_is_an_average_of_what_just_happened() {
        let mut chart = Chart::default();
        assert_eq!(chart.average(), 0.0);
        chart.add(0.0, Duration::from_millis(100));
        chart.add(1.0, Duration::from_millis(2));
        chart.add(1.2, Duration::from_millis(4));
        assert_eq!(chart.average(), 3.0);
    }
}
