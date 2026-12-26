//! What the user and AIs can do to sculpt.

use crate::sculptor::Sculptor;
use crate::settings::{BrushSettings, SculptSettings};
use crate::target::Target;
use bevy_reflect::Reflect;
use edit_mesh_types::{EditMesh, ReplaceMesh};
use editor_api::ui_kit::{tr, tr_with};
use editor_api::{Action, ActionContext, ActionError, ActionLook, EditorRegistrar, FieldLook};
use engine_api::ecs::{Component, Entity};
use glam::Vec3;
use paint_editor_types::falloffs;
use sculpt_editor_types::{SculptBrushKind, sculpt_brushes};
use sculpt_types::{DabPlace, SculptStroke, SculptSurface};
use std::sync::Arc;

/// Adds all of them.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    let sculpt = ActionLook::<Sculpt>::new("Sculpt")
        .field(FieldLook::new("strength", "Strength").limits(0.0, 1.0))
        .field(FieldLook::new("spacing", "Spacing").at_least(0.0))
        .field(FieldLook::new("radius", "Radius").at_least(0.0));
    registrar.action(sculpt);
}

/// Sculpts a mesh with a brush that goes through points of the world. The points have to be on the surface, or
/// close to it, and closer to each other than the size of the brush for the stroke to have no gap.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "sculpt.sculpt")]
pub struct Sculpt {
    /// The mesh, or the last selected object. It must be one that can be edited.
    pub object: Option<Entity>,
    /// What to sculpt with: `sculpt.draw`, `sculpt.smooth` or `sculpt.grab`, or a brush of another plugin.
    pub brush: String,
    /// Where the brush goes, in the world, in order. A brush that takes the surface along holds what is around the
    /// first one, and leaves it at the last one.
    pub points: Vec<Vec3>,
    /// How far from each point the brush goes, in meters.
    pub radius: f32,
    /// The same for each point, in order, if it changes along the stroke. The last ones take the radius.
    pub radii: Vec<f32>,
    /// Where the user looks from, in the world. What they do not see then counts less.
    pub eye: Option<Vec3>,
    /// How much it does at its center, or what the user chose for this brush.
    pub strength: Option<f32>,
    /// Between two points, as a part of the width of the brush: each one does less if they are closer. Without it, what
    /// the user chose for this brush.
    pub spacing: Option<f32>,
    /// Does the opposite: digs instead of raising.
    pub is_inverted: bool,
    /// How it gets weaker from its center, or what the user chose for this brush.
    pub falloff: Option<String>,
    /// Sculpts the other side along X too, from the origin of the object.
    pub mirror_x: bool,
    /// Sculpts the other side along Y too.
    pub mirror_y: bool,
    /// Sculpts the other side along Z too.
    pub mirror_z: bool,
}

impl Default for Sculpt {
    fn default() -> Self {
        Self {
            object: None,
            brush: "sculpt.draw".to_owned(),
            points: Vec::new(),
            radius: 0.1,
            radii: Vec::new(),
            eye: None,
            strength: None,
            spacing: None,
            is_inverted: false,
            falloff: None,
            mirror_x: false,
            mirror_y: false,
            mirror_z: false,
        }
    }
}

impl Sculpt {
    /// A stroke with what the user holds, that goes nowhere yet.
    ///
    /// # Arguments
    ///
    /// * `object` - What the user sculpts.
    /// * `kind` - The brush.
    /// * `settings` - What the user chose for it.
    /// * `symmetry` - The axes along which the other side is sculpted too.
    pub fn new(
        object: Entity,
        kind: &SculptBrushKind,
        settings: &BrushSettings,
        symmetry: [bool; 3],
    ) -> Self {
        let [mirror_x, mirror_y, mirror_z] = symmetry;
        Self {
            object: Some(object),
            brush: kind.id.to_owned(),
            strength: Some(settings.strength),
            spacing: Some(settings.spacing),
            falloff: Some(settings.falloff.clone()).filter(|it| !it.is_empty()),
            mirror_x,
            mirror_y,
            mirror_z,
            ..Self::default()
        }
    }

    /// Where the brush is at one of the points, in the world.
    ///
    /// # Arguments
    ///
    /// * `index` - Which one.
    pub fn dab(&self, index: usize) -> DabPlace {
        let center = self.points[index];
        DabPlace {
            center,
            radius: self.radii.get(index).copied().unwrap_or(self.radius),
            motion: center - self.points[index.saturating_sub(1)],
            drag: center - self.points[0],
            view: self.eye.map_or(Vec3::ZERO, |eye| eye - center),
        }
    }

    /// The mesh once it is sculpted.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What runs the action.
    /// * `target` - What to sculpt.
    /// * `kind` - The brush.
    fn sculpted(&self, ctx: &ActionContext, target: &Target, kind: &SculptBrushKind) -> EditMesh {
        let settings = ctx.session.get::<SculptSettings>().cloned();
        let mut settings = settings.unwrap_or_default().of(kind);
        settings.strength = self.strength.unwrap_or(settings.strength);
        settings.spacing = self.spacing.unwrap_or(settings.spacing);
        settings.falloff = self.falloff.clone().unwrap_or(settings.falloff);
        let symmetry = [self.mirror_x, self.mirror_y, self.mirror_z];
        let brush = settings.held(kind, ctx.extensions, self.is_inverted, symmetry);
        let mut stroke = SculptStroke::new(brush);
        let mut surface = SculptSurface::new(&target.mesh);
        for index in 0..self.points.len() {
            stroke.touch(&mut surface, target.space.dab(self.dab(index)));
        }
        surface.mesh().clone()
    }

    /// What to sculpt, and with which brush.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What runs the action.
    fn target(&self, ctx: &ActionContext) -> Result<(Target, SculptBrushKind), ActionError> {
        ctx.check_stopped()?;
        let brushes = sculpt_brushes(ctx.extensions);
        let Some(kind) = brushes.iter().find(|brush| brush.id == self.brush) else {
            let known = brushes.iter().map(|brush| brush.id);
            return Err(unknown(&self.brush, &known.collect::<Vec<_>>()));
        };
        let shapes = falloffs(ctx.extensions);
        let shapes: Vec<_> = shapes.iter().map(|shape| shape.id).collect();
        let falloff = self.falloff.as_deref();
        if let Some(falloff) = falloff.filter(|falloff| !shapes.contains(falloff)) {
            return Err(unknown(falloff, &shapes));
        }
        let object = ctx.object(self.object)?;
        let target = Target::find(ctx.world, Some(object));
        let target = target.map_err(|missing| ActionError::new(missing.help()))?;
        Ok((target, *kind))
    }
}

impl Action for Sculpt {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        self.target(ctx).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let (target, kind) = self.target(ctx)?;
        let sculptor = ctx.session.get::<Sculptor>();
        let known = sculptor.and_then(|it| it.result(&self, &target.mesh));
        let mesh = known.unwrap_or_else(|| Arc::new(self.sculpted(ctx, &target, &kind)));
        if mesh.positions() == target.mesh.positions() {
            return Err(ActionError::new(tr("The brush touches nothing there")));
        }
        let change = ReplaceMesh {
            path: target.path,
            mesh: Some(mesh),
        };
        ctx.commands.run(tr("Sculpt"), change);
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
