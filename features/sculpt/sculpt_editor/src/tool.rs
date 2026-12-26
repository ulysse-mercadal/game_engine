use crate::WORKSPACE;
use crate::actions::Known;
use crate::hand::{Hand, Sculpting};
use crate::sculptor::Sculptor;
use crate::settings::SculptSettings;
use crate::target::Target;
use crate::texture::BrushImages;
use edit_mesh_types::Domain;
use editor_api::egui::{Key, KeyboardShortcut, Ui};
use editor_api::ui_kit::{Icon, Theme, tr, tr_with};
use engine_api::ResourceMap;
use paint_editor_types::BRUSH_KEYS;
use scene_editor_types::{ToolContext, ToolKey, ToolView, ViewTool, view_hint};
use sculpt_editor_types::mask_changes;

/// Sculpts the selected mesh.
pub struct SculptTool;

impl ViewTool for SculptTool {
    fn id(&self) -> &'static str {
        "sculpt.tool"
    }

    fn label(&self) -> &'static str {
        "Sculpt"
    }

    fn icon(&self) -> Icon {
        Icon::Bump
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

    fn keys(&self, view: &ToolView) -> Vec<ToolKey> {
        let mut keys = BRUSH_KEYS.to_vec();
        let changes = mask_changes(view.extensions).into_iter();
        keys.extend(changes.filter_map(|it| Some(tool_key(it.shortcut?, it.label))));
        keys
    }

    fn view_settings(&self, ctx: &ToolView, settings: &mut ResourceMap) {
        let sculptor = ctx.session.get::<Sculptor>();
        if let Some(shown) = sculptor.and_then(|it| it.shown_mask(ctx.world)) {
            settings.insert(shown);
        }
    }

    fn is_busy(&self, session: &ResourceMap) -> bool {
        let sculpting = session.get::<Sculpting>();
        sculpting.is_some_and(Sculpting::has_stroke)
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut ToolContext) -> bool {
        let mut settings = ctx.session.remove::<SculptSettings>().unwrap_or_default();
        let mut sculpting = ctx.session.remove::<Sculpting>().unwrap_or_default();
        let mut sculptor = ctx.session.remove::<Sculptor>().unwrap_or_default();
        let mut images = ctx.session.remove::<BrushImages>().unwrap_or_default();
        ctx.session.remove::<Known>();
        let muted = Theme::of(ui).muted;
        let is_taken = match Target::find(ctx.world, ctx.selection.main()) {
            Ok(target) => {
                let mut hand = Hand {
                    ctx,
                    settings: &mut settings,
                    sculpting: &mut sculpting,
                    sculptor: &mut sculptor,
                    images: &mut images,
                    target: &target,
                };
                let is_taken = hand.work(ui);
                let faces = target.mesh.count(Domain::Face);
                let faces = tr_with("{count} faces", &[("count", &faces)]);
                let help = match sculptor.is_waiting() {
                    true => tr("The mesh is being prepared."),
                    false => {
                        tr("Shift smooths, Ctrl does the opposite, F size, Shift + F strength")
                    }
                };
                view_hint(ui, ctx.view.rect, &faces, help, muted);
                is_taken
            }
            Err(missing) => {
                let unknown = sculptor.start_again();
                if sculpting.give_up() {
                    ctx.commands.preview(unknown);
                }
                view_hint(ui, ctx.view.rect, tr("Sculpture"), missing.help(), muted);
                false
            }
        };
        ctx.session.insert(settings);
        ctx.session.insert(sculpting);
        ctx.session.insert(sculptor);
        ctx.session.insert(images);
        is_taken
    }
}

/// The key that a shortcut of a plugin takes in the view.
///
/// # Arguments
///
/// * `shortcut` - The shortcut.
/// * `label` - What it does, in English.
fn tool_key(shortcut: KeyboardShortcut, label: &'static str) -> ToolKey {
    ToolKey { shortcut, label }
}
