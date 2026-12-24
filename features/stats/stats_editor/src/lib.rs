//! Shows what each frame costs.

mod chart;

use chart::Chart;
use editor_api::egui::{Align2, FontId, Id, Layout, Rect, ScrollArea, Sense, Ui, UiBuilder, vec2};
use editor_api::ui_kit::{Icon, Theme, caption, line_text, section, size};
use editor_api::{
    EditorPlugin, EditorRegistrar, Panel, PanelContext, Place, Stats, export_editor_plugin,
};
use engine_api::Manifest;
use std::time::Duration;

#[derive(Default)]
struct StatsEditor;

export_editor_plugin!(StatsEditor);

impl EditorPlugin for StatsEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("stats_editor", env!("CARGO_PKG_VERSION"))
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.panel("stats.frame", Place::Bottom, StatsPanel::default());
    }
}

#[derive(Default)]
struct StatsPanel {
    chart: Chart,
}

/// Below this width, the table goes under the chart.
const NARROW: f32 = 480.0;

impl Panel for StatsPanel {
    fn title(&self) -> &str {
        "Statistiques"
    }

    fn icon(&self) -> Icon {
        Icon::Stats
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let stats = ctx.stats;
        let now = ui.input(|input| input.time);
        self.chart
            .add(now, stats.update + stats.panels + stats.render);
        // The window is only drawn when something happens, and the chart would stop.
        ui.request_repaint();
        let area = ui.available_rect_before_wrap().shrink2(vec2(8.0, 0.0));
        if area.width() < NARROW {
            let mut inside = ui.new_child(UiBuilder::new().max_rect(area));
            ScrollArea::vertical()
                .auto_shrink(false)
                .show(&mut inside, |ui| {
                    self.chart.ui(ui, 96.0);
                    tables(ui, ctx);
                });
            return;
        }
        let middle = area.left() + (area.width() * 0.6).round();
        let left = area.with_max_x(middle);
        let mut left_ui = ui.new_child(UiBuilder::new().max_rect(left));
        self.chart.ui(&mut left_ui, left.height() - 34.0);
        let right = area.with_min_x(middle + 24.0);
        let layout = Layout::default();
        let mut right_ui = ui.new_child(UiBuilder::new().max_rect(right).layout(layout));
        ScrollArea::vertical()
            .auto_shrink(false)
            .show(&mut right_ui, |ui| tables(ui, ctx));
    }
}

fn tables(ui: &mut Ui, ctx: &PanelContext) {
    ui.spacing_mut().item_spacing.y = 0.0;
    let stats: &Stats = ctx.stats;
    let used = stats.components.iter().filter(|it| it.count > 0);
    let memory: usize = used.clone().map(|component| component.memory_bytes).sum();
    row(ui, "Systèmes", &milliseconds(stats.update));
    row(ui, "Panneaux", &milliseconds(stats.panels));
    row(ui, "Rendu, côté processeur", &milliseconds(stats.render));
    row(ui, "Objets", &ctx.world.entities().count().to_string());
    row(ui, "Mémoire des composants", &kibibytes(memory));
    ui.add_space(8.0);
    section(ui, Id::unique("stats systems"), "Systèmes", 0.0, |ui| {
        for system in &stats.systems {
            row(ui, &system.name, &milliseconds(system.average));
        }
        caption(ui, "Durées moyennes");
    });
    section(
        ui,
        Id::unique("stats components"),
        "Composants",
        0.0,
        |ui| {
            for component in used {
                let memory = kibibytes(component.memory_bytes);
                row(ui, component.id, &format!("{} · {memory}", component.count));
            }
        },
    );
}

fn row(ui: &mut Ui, name: &str, value: &str) {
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
    if shown.is_cut {
        response.on_hover_text(name);
    }
}

fn milliseconds(time: Duration) -> String {
    format!("{:.2} ms", time.as_secs_f64() * 1000.0)
}

fn kibibytes(bytes: usize) -> String {
    format!("{:.1} Kio", bytes as f64 / 1024.0)
}
