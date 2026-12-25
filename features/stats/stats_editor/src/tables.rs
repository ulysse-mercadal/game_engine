use editor_api::egui::{Align2, FontId, Id, Rect, Response, Sense, Ui, vec2};
use editor_api::ui_kit::{Theme, caption, line_text, section, size, tr, tr_with};
use editor_api::{CountLabels, PanelContext, Stats, ViewStats};
use std::collections::BTreeMap;
use std::time::Duration;

/// What the last frame cost, in numbers.
///
/// # Arguments
///
/// * `ui` - Where to show it.
/// * `ctx` - What the panel can use.
pub fn tables(ui: &mut Ui, ctx: &PanelContext) {
    ui.spacing_mut().item_spacing.y = 0.0;
    let stats = ctx.stats;
    processor(ui, ctx);
    ui.add_space(8.0);
    let name = Id::unique("stats card");
    section(ui, name, tr("Graphics card"), 0.0, |ui| card(ui, ctx));
    for view in &stats.views {
        let name = Id::unique(("stats view", &view.title));
        let title = tr_with("View · {title}", &[("title", &tr(&view.title))]);
        section(ui, name, &title, 0.0, |ui| {
            counts(ui, ctx, view);
            passes(ui, view);
        });
    }
    section(ui, Id::unique("stats systems"), tr("Systems"), 0.0, |ui| {
        for system in &stats.systems {
            row(ui, &system.name, &milliseconds(system.average));
        }
        caption(ui, tr("Average times"));
    });
    let name = Id::unique("stats components");
    section(ui, name, tr("Components"), 0.0, |ui| components(ui, stats));
}

/// What the frame cost on the processor.
///
/// # Arguments
///
/// * `ui` - Where to show it.
/// * `ctx` - What the panel can use.
fn processor(ui: &mut Ui, ctx: &PanelContext) {
    let stats = ctx.stats;
    let components = stats.components.iter();
    let memory: usize = components.map(|component| component.memory_bytes).sum();
    row(ui, tr("Systems"), &milliseconds(stats.update));
    row(ui, tr("Panels"), &milliseconds(stats.panels));
    row(
        ui,
        tr("Rendering, on the processor"),
        &milliseconds(stats.render),
    );
    row(ui, tr("Objects"), &ctx.world.entities().count().to_string());
    row(ui, tr("Memory of the components"), &bytes(memory as u64));
}

/// What the frame cost on the graphics card. It adds up the views that are shown.
///
/// # Arguments
///
/// * `ui` - Where to show it.
/// * `ctx` - What the panel can use.
fn card(ui: &mut Ui, ctx: &PanelContext) {
    let views = &ctx.stats.views;
    let sum = |of: fn(&ViewStats) -> u64| views.iter().map(of).sum::<u64>();
    let times = views.iter().filter_map(|view| view.frame.time());
    let time = times.map(|time| time.average).reduce(|a, b| a + b);
    row(ui, tr("Time of the passes"), &measured(time));
    let calls = sum(|view| view.frame.calls());
    row(ui, tr("Draw calls"), &thousands(calls));
    let triangles = sum(|view| view.frame.triangles());
    row(ui, tr("Triangles"), &thousands(triangles));
    let memory = sum(|view| view.frame.memory);
    row(ui, tr("Memory of the rendered images"), &bytes(memory));
    let memory = ctx.stats.card_memory.map(bytes);
    let memory = memory.as_deref().unwrap_or(tr(UNKNOWN));
    row(ui, tr("Allocated graphics memory"), memory);
}

/// What the scene has in a view, with the names that the user knows.
///
/// # Arguments
///
/// * `ui` - Where to show it.
/// * `ctx` - What the panel can use.
/// * `view` - The view.
fn counts(ui: &mut Ui, ctx: &PanelContext, view: &ViewStats) {
    let labels = ctx.extensions.get::<CountLabels>();
    let labels = labels.filter_map(|label| label.call(|label| (label.count, label.label)));
    let labels: BTreeMap<_, _> = labels.collect();
    for (count, value) in &view.frame.scene {
        let label = labels.get(count).map_or(*count, |label| tr(label));
        row(ui, label, &thousands(*value));
    }
}

/// The time of each pass of a view. What is drawn over the scene has the name of its
/// pipeline in front, which is only shown in the details.
///
/// # Arguments
///
/// * `ui` - Where to show it.
/// * `view` - The view.
fn passes(ui: &mut Ui, view: &ViewStats) {
    for pass in &view.frame.passes {
        let name = pass.node.rsplit('/').next().unwrap_or(&pass.node);
        let time = measured(pass.time.map(|time| time.average));
        let details = tr_with(
            "{pass}\nDraw calls: {calls}\nTriangles: {triangles}",
            &[
                ("pass", &pass.node),
                ("calls", &thousands(pass.calls)),
                ("triangles", &thousands(pass.triangles)),
            ],
        );
        row(ui, name, &time).on_hover_text(details);
    }
    caption(ui, tr("Average times"));
}

/// How many components of each kind there are, and their memory.
///
/// # Arguments
///
/// * `ui` - Where to show it.
/// * `stats` - What was measured.
fn components(ui: &mut Ui, stats: &Stats) {
    for component in stats.components.iter().filter(|it| it.count > 0) {
        let memory = bytes(component.memory_bytes as u64);
        row(ui, component.id, &format!("{} · {memory}", component.count));
    }
}

/// What the card does not tell.
const UNKNOWN: &str = "not measured";

/// A time for the user, who is told when it is not known.
///
/// # Arguments
///
/// * `time` - The time.
fn measured(time: Option<Duration>) -> String {
    time.map_or_else(|| tr(UNKNOWN).to_owned(), milliseconds)
}

/// A number for the user, with spaces between the thousands.
///
/// # Arguments
///
/// * `value` - The number.
fn thousands(value: u64) -> String {
    let digits = value.to_string();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(' ');
        }
        text.push(digit);
    }
    text
}

/// Shows a value with its name. The whole name shows under the mouse if it was cut.
///
/// # Arguments
///
/// * `ui` - Where to show it.
/// * `name` - The name, on the left.
/// * `value` - The value, on the right.
fn row(ui: &mut Ui, name: &str, value: &str) -> Response {
    let theme = Theme::of(ui);
    let space = vec2(ui.available_width() - 8.0, size::ROW - 1.0);
    let (area, response) = ui.allocate_exact_size(space, Sense::hover());
    let font = FontId::monospace(11.0);
    let value = line_text(ui, area, value, font, theme.text, Align2::RIGHT_CENTER);
    let left = area.with_max_x(value.area.left() - 8.0);
    let font = FontId::proportional(12.0);
    let shown = line_text(ui, left, name, font, theme.secondary, Align2::LEFT_CENTER);
    let line = Rect::from_min_max(area.left_bottom(), area.right_bottom() + vec2(0.0, 1.0));
    ui.painter().rect_filled(line, 0.0, theme.line);
    match shown.is_cut {
        true => response.on_hover_text(name),
        false => response,
    }
}

/// A time for the user.
///
/// # Arguments
///
/// * `time` - The time.
fn milliseconds(time: Duration) -> String {
    format!("{:.2} ms", time.as_secs_f64() * 1000.0)
}

/// A size for the user.
///
/// # Arguments
///
/// * `bytes` - The size in bytes.
fn bytes(bytes: u64) -> String {
    let kibibytes = bytes as f64 / 1024.0;
    let (size, text) = match kibibytes < 1024.0 {
        true => (kibibytes, "{size} KiB"),
        false => (kibibytes / 1024.0, "{size} MiB"),
    };
    tr_with(text, &[("size", &format!("{size:.1}"))])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_numbers_are_easy_to_read() {
        let texts = [0, 999, 1000, 1_234_567].map(thousands);
        assert_eq!(texts, ["0", "999", "1 000", "1 234 567"]);
        assert_eq!([512, 3 << 20].map(bytes), ["0.5 KiB", "3.0 MiB"]);
    }
}
