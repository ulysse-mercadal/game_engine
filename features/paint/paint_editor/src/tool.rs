use crate::WORKSPACE;
use crate::hand::{Hand, Painting, Place, Shown, to_vec};
use crate::settings::{PaintSettings, Source};
use crate::surface::{Scene, Surfaces, as_canvases};
use crate::target::{Missing, Target};
use editor_api::egui::{Align2, FontId, Key, Modifiers, Pos2, Ui, vec2};
use editor_api::ui_kit::{Icon, Theme, tr};
use engine_api::ecs::Entity;
use glam::Vec2;
use paint_editor_types::BRUSH_KEYS;
use paint_types::Canvas;
use scene_editor_types::{Projection, ToolContext, ToolKey, ToolView, ViewTool};

/// Paints on the selected object. A click on another object selects it.
pub struct PaintTool;

impl ViewTool for PaintTool {
    fn id(&self) -> &'static str {
        "paint.tool"
    }

    fn label(&self) -> &'static str {
        "Paint"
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
        let own = [
            ToolKey::new(Modifiers::NONE, Key::X, "Swap the two colors"),
            ToolKey::new(Modifiers::SHIFT, Key::X, "Take the color under the mouse"),
        ];
        BRUSH_KEYS.into_iter().chain(own).collect()
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut ToolContext) -> bool {
        let mut settings = ctx.session.remove::<PaintSettings>().unwrap_or_default();
        let mut painting = ctx.session.remove::<Painting>().unwrap_or_default();
        let target = Target::find(
            ctx.world,
            ctx.selection,
            ctx.session,
            &settings,
            ctx.extensions,
        );
        let is_taken = match target {
            Ok(target) if target.image.is_ok() => {
                let hovered = ctx.selection.hovered();
                let is_free = hovered.is_none_or(|entity| entity == target.object);
                let model = Model {
                    scene: Scene {
                        world: ctx.world,
                        extensions: ctx.extensions,
                    },
                    projection: ctx.projection,
                    target: &target,
                    pick: ctx.pick,
                };
                let mut hand = Hand {
                    place: Place::View,
                    world: ctx.world,
                    commands: ctx.commands,
                    extensions: ctx.extensions,
                    settings: &mut settings,
                    painting: &mut painting,
                    target: &target,
                    response: ctx.view,
                };
                hand.work(ui, &model, is_free)
            }
            Ok(target) => {
                let is_missing = target.image == Err(Missing::Image);
                if is_missing {
                    show_hint(ui, ctx, tr("Create a texture in the panel of the brush."));
                }
                false
            }
            Err(hint) => {
                show_hint(ui, ctx, hint);
                false
            }
        };
        ctx.session.insert(settings);
        ctx.session.insert(painting);
        is_taken
    }
}

/// Tells something at the bottom of the view.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `ctx` - What the view gives to the tool.
/// * `text` - In the language of the user.
fn show_hint(ui: &Ui, ctx: &ToolContext, text: &str) {
    let theme = Theme::of(ui);
    let painter = ui.painter_at(ctx.view.rect);
    let font = FontId::proportional(12.0);
    let galley = painter.layout_no_wrap(text.to_owned(), font, theme.text);
    let bottom = ctx.view.rect.center_bottom() - vec2(0.0, 28.0);
    let area = Align2::CENTER_CENTER.anchor_size(bottom, galley.size());
    let around = area.expand2(vec2(14.0, 7.0));
    painter.rect_filled(around, around.height() / 2.0, theme.header);
    painter.galley(area.min, galley, theme.text);
}

/// The object as the view shows it.
struct Model<'a> {
    scene: Scene<'a>,
    projection: &'a Projection,
    target: &'a Target,
    /// See [`ToolContext::pick`].
    pick: &'a dyn Fn(Pos2) -> Option<Entity>,
}

impl Shown for Model<'_> {
    fn canvases<'a>(
        &self,
        surfaces: &'a mut Surfaces,
        settings: &PaintSettings,
    ) -> Vec<&'a dyn Canvas> {
        as_canvases(surfaces.model(self.scene, self.projection, self.target, settings))
    }

    fn source_at(
        &self,
        surfaces: &mut Surfaces,
        settings: &PaintSettings,
        place: Vec2,
    ) -> Option<Source> {
        let models = surfaces.model(self.scene, self.projection, self.target, settings);
        let point = models.first()?.surface(place)?;
        let from_eye = self.projection.eye().to_eye().inverse();
        Some(Source::World(from_eye.transform_point3(point)))
    }

    fn place_of(&self, source: &Source) -> Option<Vec2> {
        match source {
            Source::World(point) => self.projection.point(*point).map(to_vec),
            Source::Image(_) => None,
        }
    }

    fn selects_at(&self, place: Pos2) -> bool {
        (self.pick)(place).is_some_and(|entity| entity != self.target.object)
    }
}
