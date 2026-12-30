use crate::settings::{Held, SculptSettings};
use editor_api::egui::{ScrollArea, Ui, vec2};
use editor_api::ui_kit::{Icon, ToolLine, caption, search, section, tr};
use editor_api::{Panel, PanelContext};
use sculpt_editor_types::{SculptBrushKind, sculpt_brushes};

/// Every brush, by family.
#[derive(Default)]
pub struct BrushesPanel {
    /// What the user looks for.
    wanted: String,
}

impl Panel for BrushesPanel {
    fn title(&self) -> &str {
        "Brushes"
    }

    fn icon(&self) -> Icon {
        Icon::Brush
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let mut all = sculpt_brushes(ctx.extensions);
        let settings = ctx.session.get_or_default::<SculptSettings>();
        let is_held = settings.held == Held::Brush;
        let current = settings.kind(ctx.extensions).filter(|_| is_held);
        let current = current.map(|kind| kind.id);
        search(ui, tr("Search for a brush"), &mut self.wanted);
        ui.add_space(4.0);
        let wanted = self.wanted.trim().to_lowercase();
        all.retain(|kind| tr(kind.label).to_lowercase().contains(&wanted));
        if all.is_empty() {
            return caption(ui, tr("There is no such brush."));
        }
        let area = ScrollArea::vertical().auto_shrink(false);
        area.show(ui, |ui| {
            for family in all.chunk_by(|a, b| a.family.id == b.family.id) {
                let look = family[0].family;
                let id = ui.scope_id().with(look.id);
                let content = |ui: &mut Ui| lines(ui, family, current);
                let chosen = section(ui, id, tr(look.label), 0.0, content).flatten();
                if let Some(chosen) = chosen {
                    settings.brush = chosen.to_owned();
                    settings.held = Held::Brush;
                }
            }
        });
    }
}

/// Shows the brushes of a family, side by side if there is room. Returns the one that the user clicks.
///
/// # Arguments
///
/// * `ui` - The panel.
/// * `brushes` - The brushes.
/// * `current` - Id of the one that the user holds.
fn lines(ui: &mut Ui, brushes: &[SculptBrushKind], current: Option<&str>) -> Option<&'static str> {
    /// The width that a name needs.
    const NARROWEST: f32 = 108.0;
    ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
    let room = ui.available_width();
    let columns = ((room / NARROWEST) as usize).clamp(1, 3);
    let gap = ui.spacing().item_spacing.x;
    let width = (room - gap * (columns - 1) as f32) / columns as f32;
    let mut chosen = None;
    for brushes in brushes.chunks(columns) {
        ui.horizontal(|ui| {
            for kind in brushes {
                let is_held = current == Some(kind.id);
                let line = ToolLine::new(kind.icon, tr(kind.label))
                    .on(is_held)
                    .show(ui, width);
                if line.on_hover_text(tr(kind.help)).clicked() {
                    chosen = Some(kind.id);
                }
            }
        });
    }
    chosen
}
