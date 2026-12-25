//! What the user and AIs can do to the weights of the bones.

use super::settings::WeightSettings;
use super::target::Target;
use bevy_reflect::Reflect;
use edit_mesh_types::ReplaceMesh;
use editor_api::ui_kit::{tr, tr_with};
use editor_api::{Action, ActionContext, ActionError, ActionLook, EditorRegistrar, FieldLook};
use engine_api::ecs::{Component, Entity};
use glam::Vec3;
use paint_editor_types::falloffs;
use rig_editor_types::weight_brushes;
use rig_types::{StrokeTarget, Touch, WeightBrush, WeightStroke};
use scene_types::GlobalTransform;

/// Adds all of them.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    let level = |name, label| FieldLook::new(name, label).limits(0.0, 1.0);
    let paint = ActionLook::<PaintWeights>::new("Paint weights")
        .field(level("weight", "Weight"))
        .field(level("strength", "Strength"))
        .field(FieldLook::new("radius", "Radius").at_least(0.0));
    registrar.action(paint);
}

/// Changes how much a bone pulls the parts of a mesh, with a brush that goes through points of the
/// world, or everywhere without any point. Distances are from the mesh as it is before its bones
/// move it.
#[derive(Component, Reflect, Clone, Debug)]
#[component(id = "rig.paint_weights")]
pub struct PaintWeights {
    /// The mesh, or the last selected object. It must be attached to bones, and one that can be
    /// edited.
    pub object: Option<Entity>,
    /// The name of the bone, or the one that the user paints.
    pub bone: Option<String>,
    /// Where the brush goes, in the world, in order.
    pub points: Vec<Vec3>,
    /// How far from each point the brush goes, in meters.
    pub radius: f32,
    /// What it does: `rig.draw`, `rig.add`, `rig.subtract`, `rig.blur` or `rig.average`.
    pub brush: String,
    /// What the brush gives, adds or takes away.
    pub weight: f32,
    /// How much it changes at its center.
    pub strength: f32,
    /// How it gets weaker from its center, or the one that the user chose.
    pub falloff: Option<String>,
    /// Paints the other side of the mesh along X, for the bone of the other side.
    pub is_symmetric: bool,
    /// Changes the other bones for the weights of each vertex to add up to 1.
    pub keeps_sum: bool,
}

impl Default for PaintWeights {
    fn default() -> Self {
        Self {
            object: None,
            bone: None,
            points: Vec::new(),
            radius: 0.1,
            brush: "rig.draw".to_owned(),
            weight: 1.0,
            strength: 1.0,
            falloff: None,
            is_symmetric: false,
            keeps_sum: true,
        }
    }
}

impl PaintWeights {
    /// What to paint, with the bone.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What runs the action.
    fn target(&self, ctx: &ActionContext) -> Result<Target, ActionError> {
        ctx.check_stopped()?;
        let settings = ctx.session.get::<WeightSettings>().cloned();
        let mut settings = settings.unwrap_or_default();
        let object = ctx.object(self.object)?;
        let target = Target::find(ctx.world, Some(object), &mut settings);
        let mut target = target.map_err(|missing| ActionError::new(missing.help()))?;
        let Some(bone) = &self.bone else {
            return Ok(target);
        };
        let names = target.bones.iter().map(|bone| bone.name.as_str());
        let names: Vec<_> = names.collect();
        if !names.contains(&bone.as_str()) {
            return Err(unknown(bone, &names));
        }
        target.bone.clone_from(bone);
        Ok(target)
    }
}

impl Action for PaintWeights {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        let brushes = weight_brushes(ctx.extensions);
        let brushes: Vec<_> = brushes.iter().map(|brush| brush.id).collect();
        if !brushes.contains(&self.brush.as_str()) {
            return Err(unknown(&self.brush, &brushes));
        }
        let shapes = falloffs(ctx.extensions);
        let shapes: Vec<_> = shapes.iter().map(|shape| shape.id).collect();
        if let Some(falloff) = &self.falloff
            && !shapes.contains(&falloff.as_str())
        {
            return Err(unknown(falloff, &shapes));
        }
        self.target(ctx).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        let target = self.target(ctx)?;
        let mut brushes = weight_brushes(ctx.extensions).into_iter();
        let kind = brushes.find(|brush| brush.id == self.brush);
        let kind = kind.ok_or_else(|| unknown(&self.brush, &[]))?;
        let mut settings = ctx.session.get::<WeightSettings>().cloned();
        let settings = settings.get_or_insert_default();
        settings.falloff = self.falloff.clone().unwrap_or(settings.falloff.clone());
        let falloff = settings.falloff(ctx.extensions);
        let bones = target.bones.iter().map(|bone| bone.name.clone()).collect();
        let mut stroke = WeightStroke::new(
            &target.mesh,
            &StrokeTarget {
                bone: &target.bone,
                bones: &bones,
                is_symmetric: self.is_symmetric,
                keeps_sum: self.keeps_sum,
            },
        );
        let brush = WeightBrush {
            effect: kind.effect,
            weight: self.weight,
            builds_up: kind.builds_up.unwrap_or(false),
        };
        let place = ctx.world.get::<GlobalTransform>(target.object);
        let place = place.map_or_else(Default::default, |place| place.affine);
        let positions = target.mesh.positions().iter();
        let positions: Vec<_> = positions.map(|it| place.transform_point3(*it)).collect();
        if self.points.is_empty() {
            stroke.mark(&touched(&positions, |_| self.strength), &brush);
        }
        for point in &self.points {
            let amount = |position: Vec3| {
                let distance = position.distance(*point) / self.radius.max(f32::MIN_POSITIVE);
                match distance <= 1.0 {
                    true => falloff(distance).clamp(0.0, 1.0) * self.strength,
                    false => 0.0,
                }
            };
            stroke.mark(&touched(&positions, amount), &brush);
        }
        let nothing = || ActionError::new(tr("The brush touches nothing there"));
        let mesh = stroke.take_result().ok_or_else(nothing)?;
        let change = ReplaceMesh::new(
            &target.path,
            mesh.map_err(|error| ActionError::new(error.to_string()))?,
        );
        ctx.commands.run(tr("Paint weights"), change);
        Ok(())
    }
}

/// Says that something does not exist, with what does.
///
/// # Arguments
///
/// * `given` - What the settings have.
/// * `known` - What they can have.
fn unknown(given: &str, known: &[&str]) -> ActionError {
    ActionError::new(tr_with(
        "`{given}` does not exist. Choices: {known}",
        &[("given", &given), ("known", &known.join(", "))],
    ))
}

/// The vertices that a brush touches.
///
/// # Arguments
///
/// * `positions` - The position of each vertex.
/// * `amount` - How much the brush acts at a position.
fn touched(positions: &[Vec3], amount: impl Fn(Vec3) -> f32) -> Vec<Touch> {
    let all = (0..).zip(positions);
    let all = all.map(|(vertex, position)| Touch {
        vertex,
        amount: amount(*position),
    });
    all.filter(|touch| touch.amount > 0.0).collect()
}
