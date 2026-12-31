//! What the user and AIs can do to the textures of objects.

use crate::hand::{Painting, brush_of, new_stroke};
use crate::settings::{Held, PaintSettings};
use crate::surface::{Scene, as_canvases};
use crate::target::{Missing, Target};
use bevy_reflect::{Reflect, std_traits::ReflectDefault};
use editor_api::egui::{Rect, pos2, vec2};
use editor_api::ui_kit::{tr, tr_with};
use editor_api::{
    Action, ActionContext, ActionError, ActionLook, EditorRegistrar, FieldKind, FieldLook, Lens,
    Viewpoint, WorldView,
};
use engine_api::ecs::{Component, Entity};
use engine_api::{Assets, Extensions};
use glam::camera::rh::view::look_to_affine3;
use glam::{UVec2, Vec2, Vec3};
use material_editor_types::slots;
use material_types::ReplacePixels;
use paint_editor_types::{Reach, blend_modes, brushes, falloffs};
use paint_types::{Canvas, FlatCanvas};
use scene_editor_types::Projection;
use scene_types::Image;

/// Sides that a texture can have, in pixels.
const SIDES: [f64; 2] = [1.0, 8192.0];

/// The largest view of an [`Eye`], in pixels.
const LARGEST_VIEW: f64 = 8192.0;
/// How many pixels a stroke can go over, counted again for each mark of the brush. More would stop the
/// window for too long.
const MOST_WORK: f64 = 1e9;
/// How many marks a stroke can leave, however small they are.
const MOST_MARKS: f64 = 1e6;

/// Adds all of them.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    let size = FieldLook::new("size", "Size").limits(SIDES[0], SIDES[1]);
    registrar.action(ActionLook::<CreateTexture>::new("Create the texture").field(size));
    let eye = FieldLook::new("eye", "Eye").field(
        FieldLook::new("field_of_view", "Angle")
            .kind(FieldKind::Angle)
            .limits(1.0, 170.0),
    );
    let eye = eye.field(FieldLook::new("size", "Size").limits(1.0, LARGEST_VIEW));
    let level = |name, label| FieldLook::new(name, label).limits(0.0, 1.0);
    let paint = ActionLook::<PaintStroke>::new("Paint")
        .field(FieldLook::new("radius", "Radius").limits(0.1, 10000.0))
        .field(level("strength", "Strength"))
        .field(level("value", "Value"))
        .field(level("tolerance", "Tolerance"))
        .field(eye);
    registrar.action(paint);
}

/// Gives the object an empty image to paint on, in a material that can be changed. It looks the same
/// until something is painted. The answer is the path of the image.
#[derive(Component, Reflect, Clone, Debug)]
#[component(id = "paint.create_texture")]
pub struct CreateTexture {
    /// What to paint, or the last selected object.
    pub object: Option<Entity>,
    /// What the image varies, such as `material.color` or `material.roughness_metallic`, or the one
    /// that the user paints.
    pub slot: Option<String>,
    /// The number of pixels of its side.
    pub size: u32,
}

impl Default for CreateTexture {
    fn default() -> Self {
        Self {
            object: None,
            slot: None,
            size: 1024,
        }
    }
}

impl Action for CreateTexture {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        let settings = settings_of(ctx, self.slot.as_deref(), None)?;
        match target_of(ctx, self.object, &settings)?.image {
            Ok(_) => Err(ActionError::new(tr("There is a texture already"))),
            Err(Missing::Pixels) => Err(ActionError::new(tr("The texture is not read."))),
            Err(Missing::Image) => Ok(()),
        }
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        let settings = settings_of(ctx, self.slot.as_deref(), None)?;
        let target = target_of(ctx, self.object, &settings)?;
        let new = target.create_image(ctx.world, self.size);
        let too_large = || ActionError::new(tr("An image cannot have this size"));
        let (image, change) = new.ok_or_else(too_large)?;
        ctx.answer = image.into();
        ctx.commands.run(tr("Create the texture"), change);
        Ok(())
    }
}

/// Paints a line on the texture of an object with a brush. The points are pixels of the image, or
/// places of a view of the model if there is an `eye`. What is not given is what the user chose in the
/// panel of the brush.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "paint.stroke")]
pub struct PaintStroke {
    /// What to paint, or the last selected object. It needs a texture.
    pub object: Option<Entity>,
    /// Where the brush goes, in order: to the right, then to the bottom, from the top left. A brush
    /// that fills starts again from each one.
    pub points: Vec<Vec2>,
    /// Paints what is seen from there, instead of the image shown flat.
    pub eye: Option<Eye>,
    /// What to paint, such as `material.color` or `material.roughness_metallic`.
    pub slot: Option<String>,
    /// Which part of it, from 0: for `material.roughness_metallic`, the roughness then the metal.
    pub part: Option<usize>,
    /// The brush, such as `brushes.draw`.
    pub brush: Option<String>,
    /// Red, green and blue from 0 to 1, as on the screen.
    pub color: Option<Vec3>,
    /// What to paint where there is no color but a level, such as the roughness.
    pub value: Option<f32>,
    /// The one of the brush, in pixels of the image or of the view.
    pub radius: Option<f32>,
    /// How much the brush changes at its center.
    pub strength: Option<f32>,
    /// How the brush gets weaker from its center.
    pub falloff: Option<String>,
    /// How the new color goes with the one below.
    pub blend: Option<String>,
    /// For a brush that fills, how far from the color of the start it goes on.
    pub tolerance: Option<f32>,
    /// Paints the other side of the model along, on X, Y and Z. Only with an `eye`.
    pub symmetry: Option<[bool; 3]>,
    /// For a brush that copies: the place to copy at the first point.
    pub source: Option<Vec2>,
}

/// Where a model is seen from.
#[derive(Reflect, Clone, Copy, Debug, PartialEq)]
#[reflect(Default)]
pub struct Eye {
    /// Its place in the world.
    pub place: Vec3,
    /// What it looks at, at the middle of the view. Y is up.
    pub target: Vec3,
    /// From the top to the bottom, in radians.
    pub field_of_view: f32,
    /// The width and the height of the view, in pixels.
    pub size: Vec2,
}

impl Default for Eye {
    fn default() -> Self {
        Self {
            place: Vec3::new(0.0, 0.0, 5.0),
            target: Vec3::ZERO,
            field_of_view: 45_f32.to_radians(),
            size: Vec2::splat(1000.0),
        }
    }
}

impl Eye {
    /// Finds where the points of the world are for this eye. `None` if it looks nowhere.
    fn projection(&self) -> Option<Projection> {
        let ahead = (self.target - self.place).try_normalize()?;
        let up = match ahead.abs_diff_eq(Vec3::Y * ahead.y.signum(), 1e-3) {
            true => Vec3::Z,
            false => Vec3::Y,
        };
        let to_eye = look_to_affine3(self.place, ahead, up);
        let eye = Viewpoint {
            place: to_eye.inverse().into(),
            lens: Lens::Perspective {
                field_of_view: self.field_of_view,
            },
            near: 0.01,
        };
        let size = vec2(self.size.x.max(1.0), self.size.y.max(1.0));
        let area = Rect::from_min_size(pos2(0.0, 0.0), size);
        Some(Projection::new(&eye, area))
    }
}

impl PaintStroke {
    /// What the user chose, with what the action says instead.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What runs the action.
    fn settings(&self, ctx: &ActionContext) -> Result<PaintSettings, ActionError> {
        let mut settings = settings_of(ctx, self.slot.as_deref(), self.part)?;
        let extensions = ctx.extensions;
        let brushes = brushes(extensions).into_iter().map(|it| it.id);
        choose(&mut settings.brush, self.brush.as_deref(), brushes)?;
        settings.radius = self.radius.unwrap_or(settings.radius);
        settings.tolerance = self.tolerance.unwrap_or(settings.tolerance);
        settings.symmetry = self.symmetry.unwrap_or(settings.symmetry);
        settings.levels[0] = self.value.unwrap_or(settings.levels[0]);
        if let Some(color) = self.color {
            let color = color.clamp(Vec3::ZERO, Vec3::ONE) * 255.0;
            settings.colors[0] = color.to_array().map(|level| level.round() as u8);
        }
        let Some(kind) = settings.kind(extensions) else {
            return Err(ActionError::new(tr("No plugin has a brush.")));
        };
        let values = settings.values_mut(&kind);
        values.strength = self.strength.unwrap_or(values.strength);
        let shapes = falloffs(extensions).into_iter().map(|it| it.id);
        choose(&mut values.falloff, self.falloff.as_deref(), shapes)?;
        let modes = blend_modes(extensions).into_iter().map(|it| it.id);
        choose(&mut values.blend, self.blend.as_deref(), modes)?;
        Ok(settings)
    }

    /// The brush to paint with.
    ///
    /// # Arguments
    ///
    /// * `settings` - What the action uses.
    /// * `extensions` - What the plugins bring to the editor.
    fn held(settings: &PaintSettings, extensions: &Extensions) -> Result<Held, ActionError> {
        let kind = settings.kind(extensions);
        let held = kind.and_then(|kind| settings.hold(kind, extensions));
        held.ok_or_else(|| ActionError::new(tr("No plugin has a brush.")))
    }
}

impl Action for PaintStroke {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        let settings = self.settings(ctx)?;
        let target = target_of(ctx, self.object, &settings)?;
        let held = Self::held(&settings, ctx.extensions)?;
        if held.kind.has_source && self.source.is_none() {
            return Err(ActionError::new(tr("This brush needs a place to copy")));
        }
        match target.image {
            _ if self.points.is_empty() => Err(ActionError::new(tr("The brush goes nowhere"))),
            Ok(_) => Ok(()),
            Err(Missing::Image) => {
                let text = tr("There is no texture. Create it with `paint.create_texture`.");
                Err(ActionError::new(text))
            }
            Err(Missing::Pixels) => Err(ActionError::new(tr("The texture is not read."))),
        }
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        let settings = self.settings(ctx)?;
        let target = target_of(ctx, self.object, &settings)?;
        let held = Self::held(&settings, ctx.extensions)?;
        let mut painting = ctx.session.remove::<Painting>().unwrap_or_default();
        let result = self.paint(ctx, &settings, &target, &held, &mut painting);
        ctx.session.insert(painting);
        ctx.commands.run(tr("Paint"), result?);
        Ok(())
    }
}

impl PaintStroke {
    /// Refuses a stroke that is too long for the window to wait.
    ///
    /// # Arguments
    ///
    /// * `held` - The brush.
    /// * `settings` - What the action uses.
    /// * `image` - The size of the image, in pixels.
    fn check_length(
        &self,
        held: &Held,
        settings: &PaintSettings,
        image: UVec2,
    ) -> Result<(), ActionError> {
        let axes = settings.symmetry.iter().filter(|is_on| **is_on).count() as u32;
        let sides = self.eye.map_or(1, |_| 1_u32 << axes);
        let radius = settings.radius;
        let [width, height] = image.to_array().map(f64::from);
        let step = f64::from((radius * 2.0 * held.values.spacing).max(1.0));
        let radius = f64::from(radius);
        let legs = self.points.windows(2);
        let length: f64 = legs.map(|ends| f64::from(ends[0].distance(ends[1]))).sum();
        let (marks, mark) = match held.kind.reach {
            Reach::Circle => {
                let mark = (4.0 * radius * radius).min(width * height).max(1.0);
                (length / step + self.points.len() as f64, mark)
            }
            Reach::Area => (self.points.len() as f64, width * height),
        };
        match marks <= MOST_MARKS && marks * mark * f64::from(sides) <= MOST_WORK {
            true => Ok(()),
            false => Err(too_long()),
        }
    }

    /// Makes the whole stroke. Returns the pixels that change.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What runs the action.
    /// * `settings` - What the action uses.
    /// * `target` - What is painted.
    /// * `held` - The brush.
    /// * `painting` - What was already computed to show the image.
    fn paint(
        &self,
        ctx: &ActionContext,
        settings: &PaintSettings,
        target: &Target,
        held: &Held,
        painting: &mut Painting,
    ) -> Result<ReplacePixels, ActionError> {
        let missing = || ActionError::new(tr("The texture is not read."));
        let image = target.image.clone().map_err(|_| missing())?;
        let size = size_of(ctx.world, &image).ok_or_else(missing)?;
        self.check_length(held, settings, size)?;
        let seams = self.eye.map(|_| {
            let surfaces = &mut painting.surfaces;
            surfaces.seams(ctx.world, target, settings.margin)
        });
        let stroke = new_stroke(ctx.world, &image, seams.unwrap_or_default());
        let stroke = stroke.ok_or_else(missing)?;
        let mut stroke = stroke.with_most_work(MOST_WORK as u64);
        let source = self.source.zip(self.points.first());
        let source = source.map(|(source, start)| source - *start);
        let brush = brush_of(settings, held, target, false, source);
        let flat = FlatCanvas {
            size,
            origin: Vec2::ZERO,
            scale: 1.0,
        };
        let canvases: Vec<&dyn Canvas> = match self.eye {
            Some(eye) => {
                let projection = eye.projection();
                let nowhere = || ActionError::new(tr("The eye looks at its own place"));
                let projection = projection.ok_or_else(nowhere)?;
                let surfaces = &mut painting.surfaces;
                let scene = Scene {
                    world: ctx.world,
                    extensions: ctx.extensions,
                };
                as_canvases(surfaces.model(scene, &projection, target, settings))
            }
            None => vec![&flat],
        };
        for point in &self.points {
            match held.kind.reach {
                Reach::Circle => stroke.go_to(*point, &brush, &canvases),
                Reach::Area => stroke.fill(*point, settings.tolerance, &brush, &canvases),
            }
        }
        if stroke.is_too_long() {
            return Err(too_long());
        }
        let patches = stroke.finish().after;
        match patches.is_empty() {
            true => Err(ActionError::new(tr("The brush touches nothing there"))),
            false => Ok(ReplacePixels::new(image, patches)),
        }
    }
}

/// Why a stroke that would stop the window is refused.
fn too_long() -> ActionError {
    ActionError::new(tr("The stroke is too long for this brush"))
}

/// What the user chose to paint with, for a part of a material.
///
/// # Arguments
///
/// * `ctx` - What runs the action.
/// * `slot` - The image of the material, or none for the one of the user.
/// * `part` - Which part of it.
fn settings_of(
    ctx: &ActionContext,
    slot: Option<&str>,
    part: Option<usize>,
) -> Result<PaintSettings, ActionError> {
    ctx.check_stopped()?;
    let settings = ctx.session.get::<PaintSettings>().cloned();
    let mut settings = settings.unwrap_or_default();
    let all = slots(ctx.extensions);
    choose(&mut settings.slot, slot, all.iter().map(|slot| slot.id))?;
    let chosen = all.iter().find(|slot| slot.id == settings.slot);
    let count = chosen.or(all.first()).map_or(0, |slot| slot.parts.len());
    if part.is_some_and(|part| part >= count) {
        let text = tr_with(
            "There are only {count} parts there, from 0",
            &[("count", &count)],
        );
        return Err(ActionError::new(text));
    }
    settings.part = part.unwrap_or(match slot {
        Some(_) => 0,
        None => settings.part,
    });
    Ok(settings)
}

/// Replaces an id by the one of the settings, if there is one.
///
/// # Arguments
///
/// * `current` - What the user chose.
/// * `given` - The one of the settings.
/// * `known` - Those that plugins bring.
fn choose(
    current: &mut String,
    given: Option<&str>,
    known: impl Iterator<Item = &'static str>,
) -> Result<(), ActionError> {
    let Some(given) = given else {
        return Ok(());
    };
    let known: Vec<_> = known.collect();
    if !known.contains(&given) {
        let text = tr_with(
            "`{given}` does not exist. Choices: {known}",
            &[("given", &given), ("known", &known.join(", "))],
        );
        return Err(ActionError::new(text));
    }
    given.clone_into(current);
    Ok(())
}

/// What is painted on an object.
///
/// # Arguments
///
/// * `ctx` - What runs the action.
/// * `object` - The one of the settings.
/// * `settings` - What the action uses.
fn target_of(
    ctx: &ActionContext,
    object: Option<Entity>,
    settings: &PaintSettings,
) -> Result<Target, ActionError> {
    let object = ctx.object(object)?;
    let target = Target::of(ctx.world, object, ctx.session, settings, ctx.extensions);
    target.map_err(ActionError::new)
}

/// The size of an image, in pixels. `None` if it is not read.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `image` - The path of the image.
fn size_of(world: WorldView, image: &str) -> Option<UVec2> {
    let assets = world.resource::<Assets>()?;
    let image = assets.get::<Image>(image)?;
    Some(UVec2::from(image.size()))
}
