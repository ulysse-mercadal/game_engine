use super::WORKSPACE;
use super::hand::{Hand, Painting};
use super::settings::WeightSettings;
use super::target::Target;
use editor_api::egui::{Key, Modifiers, Ui};
use editor_api::ui_kit::{Icon, Theme, tr};
use engine_api::ResourceMap;
use paint_editor_types::BRUSH_KEYS;
use rig_types::PaintedWeights;
use scene_editor_types::{ToolContext, ToolKey, ToolView, ViewTool, view_hint};

/// Paints how much a bone pulls the selected mesh.
pub struct WeightTool;

impl ViewTool for WeightTool {
    fn id(&self) -> &'static str {
        "rig.weight_tool"
    }

    fn label(&self) -> &'static str {
        "Paint weights"
    }

    fn icon(&self) -> Icon {
        Icon::Brush
    }

    fn key(&self) -> Option<Key> {
        None
    }

    fn order(&self) -> i32 {
        100
    }

    fn workspace(&self) -> Option<&str> {
        Some(WORKSPACE)
    }

    fn keys(&self, _: &ToolView) -> Vec<ToolKey> {
        let pick = ToolKey::new(Modifiers::SHIFT, Key::X, "Take the weight under the mouse");
        BRUSH_KEYS.into_iter().chain([pick]).collect()
    }

    fn is_busy(&self, session: &ResourceMap) -> bool {
        session.get::<Painting>().is_some_and(Painting::has_stroke)
    }

    fn view_settings(&self, ctx: &ToolView, settings: &mut ResourceMap) {
        let chosen = ctx.session.get::<WeightSettings>().cloned();
        let mut chosen = chosen.unwrap_or_default();
        if let Ok(target) = Target::find(ctx.world, ctx.selection.main(), &mut chosen) {
            settings.insert(PaintedWeights {
                object: target.object,
                bone: target.bone,
            });
        }
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut ToolContext) -> bool {
        let mut settings = ctx.session.remove::<WeightSettings>().unwrap_or_default();
        let mut painting = ctx.session.remove::<Painting>().unwrap_or_default();
        let target = Target::find(ctx.world, ctx.selection.main(), &mut settings);
        let is_taken = match target {
            Ok(target) => {
                let muted = Theme::of(ui).muted;
                let help = tr("Ctrl + click on a bone paints this one instead");
                view_hint(ui, ctx.view.rect, &target.bone, help, muted);
                let mut hand = Hand {
                    world: ctx.world,
                    commands: ctx.commands,
                    extensions: ctx.extensions,
                    selection: ctx.selection,
                    settings: &mut settings,
                    painting: &mut painting,
                    target: &target,
                    projection: ctx.projection,
                    view: ctx.view,
                };
                hand.work(ui)
            }
            Err(missing) => {
                painting.give_up(ctx.world, ctx.commands);
                let muted = Theme::of(ui).muted;
                view_hint(ui, ctx.view.rect, tr("Weights"), missing.help(), muted);
                false
            }
        };
        ctx.session.insert(settings);
        ctx.session.insert(painting);
        is_taken
    }
}
