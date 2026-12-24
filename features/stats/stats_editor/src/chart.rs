use editor_api::egui::{Align2, Color32, FontId, Rect, Sense, Shape, Ui, pos2, vec2};
use editor_api::ui_kit::{Theme, line_text, tr};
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

/// The time that the processor and the graphics card took for the last frames.
#[derive(Default)]
pub struct Chart {
    frames: VecDeque<Frame>,
}

struct Frame {
    /// When it was drawn, in seconds.
    date: f64,
    /// What it cost, in milliseconds.
    cost: f32,
    /// Of the graphics card, if it is known. It is for a slightly older frame.
    gpu: Option<f32>,
}

impl Chart {
    /// `now` is in seconds.
    pub fn add(&mut self, now: f64, cost: Duration, gpu: Option<Duration>) {
        let milliseconds = |time: Duration| time.as_secs_f32() * 1000.0;
        self.frames.push_back(Frame {
            date: now,
            cost: milliseconds(cost),
            gpu: gpu.map(milliseconds),
        });
        // One more, for the line to reach the edge.
        while self.frames.get(1).is_some_and(|it| now - it.date > LENGTH) {
            self.frames.pop_front();
        }
    }

    /// Of the last frames, in milliseconds. `None` if none of them has it.
    fn average(&self, of: impl Fn(&Frame) -> Option<f32>) -> Option<f32> {
        let last = self.frames.back()?;
        let recent = self.frames.iter().rev();
        let recent = recent.take_while(|it| last.date - it.date <= AVERAGE);
        let times = recent.filter_map(of);
        let (count, total) = times.fold((0, 0.0), |(count, total), time| (count + 1, total + time));
        (count > 0).then(|| total / count as f32)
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
        let line = |of: fn(&Frame) -> Option<f32>, color| {
            let points = self.frames.iter();
            let points = points.filter_map(|frame| Some(pos2(x(frame.date), y(of(frame)?))));
            painter.line(points.collect(), (1.5, color));
        };
        line(Frame::gpu, theme.green_text);
        line(Frame::cpu, theme.warning);
    }

    fn legend(&self, ui: &mut Ui) {
        let theme = Theme::of(ui);
        let space = vec2(ui.available_width(), 22.0);
        let (area, _) = ui.allocate_exact_size(space, Sense::hover());
        let mut rest = area;
        for (name, color, time) in [
            ("CPU", theme.warning, self.average(Frame::cpu)),
            (tr("GPU passes"), theme.green_text, self.average(Frame::gpu)),
        ] {
            if let Some(time) = time {
                rest = legend_entry(ui, rest, name, color, time);
            }
        }
        let help = tr("Dashes: 16.7 ms (60 fps)");
        let font = FontId::proportional(11.0);
        line_text(ui, rest, help, font, theme.muted, Align2::LEFT_CENTER);
    }
}

/// A line of the chart, on the left of `area`. Returns what is left of it.
fn legend_entry(ui: &Ui, area: Rect, name: &str, color: Color32, time: f32) -> Rect {
    let theme = Theme::of(ui);
    let mark = Rect::from_center_size(area.left_center() + vec2(5.0, 0.0), vec2(10.0, 2.0));
    ui.painter().rect_filled(mark, 1.0, color);
    let left = Align2::LEFT_CENTER;
    let place = area.with_min_x(area.left() + 16.0);
    let font = FontId::proportional(12.0);
    let shown = line_text(ui, place, name, font, theme.secondary, left);
    let place = area.with_min_x(shown.area.right() + 6.0);
    let time = format!("{time:.1} ms");
    let shown = line_text(ui, place, &time, FontId::monospace(11.0), theme.text, left);
    area.with_min_x(shown.area.right() + 14.0)
}

impl Frame {
    fn cpu(&self) -> Option<f32> {
        Some(self.cost)
    }

    fn gpu(&self) -> Option<f32> {
        self.gpu
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_last_seconds_are_kept() {
        let mut chart = Chart::default();
        for frame in 0..100 {
            chart.add(f64::from(frame) * 0.1, Duration::from_millis(4), None);
        }
        let first = chart.frames.front().unwrap();
        assert!((4.8..=4.9).contains(&first.date), "{}", first.date);
    }

    #[test]
    fn the_number_is_an_average_of_what_just_happened() {
        let mut chart = Chart::default();
        assert_eq!(chart.average(Frame::cpu), None);
        chart.add(0.0, Duration::from_millis(100), None);
        chart.add(1.0, Duration::from_millis(2), None);
        chart.add(1.2, Duration::from_millis(4), None);
        assert_eq!(chart.average(Frame::cpu), Some(3.0));
        assert_eq!(chart.average(Frame::gpu), None);
    }
}
