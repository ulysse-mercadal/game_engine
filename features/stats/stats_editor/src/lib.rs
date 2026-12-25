//! Shows what each frame costs.

mod chart;
mod tables;

use chart::Chart;
use editor_api::egui::{Layout, ScrollArea, Ui, UiBuilder, vec2};
use editor_api::ui_kit::{Icon, Language};
use editor_api::{
    CountLabels, EditorPlugin, EditorRegistrar, Panel, PanelContext, Place, export_editor_plugin,
};
use engine_api::Manifest;
use tables::tables;

#[derive(Default)]
struct StatsEditor;

export_editor_plugin!(StatsEditor);

impl EditorPlugin for StatsEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("stats_editor", env!("CARGO_PKG_VERSION"))
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        registrar.extension_point::<CountLabels>();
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
        "Statistics"
    }

    fn icon(&self) -> Icon {
        Icon::Stats
    }

    /// Asks to be drawn again at once: the window is only drawn when something happens,
    /// and the chart would stop.
    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let stats = ctx.stats;
        let now = ui.input(|input| input.time);
        let times = stats.views.iter().filter_map(|view| view.frame.time());
        let gpu = times.map(|time| time.last).reduce(|a, b| a + b);
        self.chart
            .add(now, stats.update + stats.panels + stats.render, gpu);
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
