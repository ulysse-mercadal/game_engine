//! What the user and AIs can do to sculpt.

use crate::cursor::Cursor;
use crate::plane;
use crate::settings::{BrushSettings, SculptSettings};
use crate::target::{Space, Target};
use bevy_reflect::Reflect;
use edit_mesh_types::{EditMesh, ReplaceMesh};
use editor_api::ui_kit::{tr, tr_with};
use editor_api::{
    Action, ActionContext, ActionError, ActionLook, EditorRegistrar, FieldLook, Prepared,
};
use engine_api::ecs::{Component, Entity, Resource};
use engine_api::{ResourceMap, Task};
use glam::Vec3;
use paint_editor_types::falloffs;
use sculpt_editor_types::{SculptBrushKind, sculpt_brushes};
use sculpt_types::{DabPlace, PenUse, SculptBrush, SculptPlane, SculptStroke, SculptSurface};
use std::sync::Arc;

/// Adds all of them.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    let sculpt = ActionLook::<Sculpt>::new("Sculpt")
        .field(FieldLook::new("strength", "Strength").limits(0.0, 1.0))
        .field(FieldLook::new("hardness", "Hardness").limits(0.0, 1.0))
        .field(FieldLook::new("smoothing", "Smoothing").limits(0.0, 1.0))
        .field(plane::look())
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
    /// What to sculpt with. These add volume: `sculpt.draw`, `draw_sharp`, `clay`, `clay_strips`, `clay_thumb`, `layer`,
    /// `inflate`, `blob`, `crease`, `soft_crease`. These flatten: `smooth`, `sharpen`, `flatten`, `scrape`, `fill`,
    /// `two_planes`, `plateau`, `trim`. These pull: `grab`, `grab_flat`, `grab_silhouette`, `grab_elastic`, `snake`,
    /// `soft_snake`, `pull`, `nudge`, `thumb`, `twist`, `pinch`. They all start with `sculpt.`. Other plugins can add
    /// more.
    pub brush: String,
    /// Where the brush goes, in the world, in order. A brush that takes the surface along holds what is around the
    /// first one, and leaves it at the last one.
    pub points: Vec<Vec3>,
    /// How far from each point the brush goes, in meters.
    pub radius: f32,
    /// The same for each point, in order, if it changes along the stroke. The last ones take the radius.
    pub radii: Vec<f32>,
    /// How hard the user pushed a pen at each point, from 0 to 1, in order. The last ones take 1, as a mouse does.
    pub pressures: Vec<f32>,
    /// What gets weaker with these pressures. Without it, what the user chose for this brush.
    pub pen: Option<PenUse>,
    /// Where the user looks from, in the world. What they do not see then counts less.
    pub eye: Option<Vec3>,
    /// How much it does at its center, or what the user chose for this brush.
    pub strength: Option<f32>,
    /// Between two points, as a part of the width of the brush: each one does less if they are closer. Without it, what
    /// the user chose for this brush.
    pub spacing: Option<f32>,
    /// Goes on from what the stroke just did when it comes back to the same place, so that the relief gets wider. Only for
    /// most of the brushes that add volume. Without it, what the user chose for this brush.
    pub builds_up: Option<bool>,
    /// Does the opposite: digs instead of raising. Without it, what the user chose for this brush: the ones that make
    /// creases dig.
    pub is_inverted: Option<bool>,
    /// How it gets weaker from its center, or what the user chose for this brush.
    pub falloff: Option<String>,
    /// The part of the brush, from its center, where it is the strongest, from 0 to 1. Without it, what the user chose.
    pub hardness: Option<f32>,
    /// How much the brush also smooths what it touches, from 0 to 1. Without it, what the user chose.
    pub smoothing: Option<f32>,
    /// Touches all that the user sees in the circle, however far it is, instead of what is in a ball around the point.
    /// Without it, what the user chose.
    pub is_circle: Option<bool>,
    /// Leaves what does not face `eye` as it is. Without it, what the user chose.
    pub is_front_only: Option<bool>,
    /// The plane that the brush pushes the surface to, and along which it does everything else. Without it, what the
    /// user chose.
    pub plane: Option<SculptPlane>,
    /// The numbers that only some brushes have, in this order. `layer`: its height in meters. `blob`: its roundness.
    /// `crease`, `soft_crease` and `snake`: how much they tighten. `two_planes`: their angle in degrees. `plateau`: how
    /// far above, then below it reaches, in radiuses. `trim`: how deep it cuts, in radiuses. `grab_elastic` and
    /// `soft_snake`: how much volume they keep. Without them, what the user chose.
    pub own: Vec<f32>,
    /// How far the brush turned around the first point, in radians, counterclockwise from outside. Only for a brush
    /// that twists.
    pub turn: f32,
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
            pressures: Vec::new(),
            pen: None,
            eye: None,
            strength: None,
            spacing: None,
            builds_up: None,
            is_inverted: None,
            falloff: None,
            hardness: None,
            smoothing: None,
            is_circle: None,
            is_front_only: None,
            plane: None,
            own: Vec::new(),
            turn: 0.0,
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
            builds_up: Some(settings.builds_up),
            pen: Some(settings.pen),
            is_inverted: Some(settings.is_inverted),
            hardness: Some(settings.hardness),
            smoothing: Some(settings.smoothing),
            is_circle: Some(settings.is_circle),
            is_front_only: Some(settings.is_front_only),
            plane: Some(settings.plane),
            own: settings.own.clone(),
            mirror_x,
            mirror_y,
            mirror_z,
            ..Self::default()
        }
    }

    /// Goes to another point.
    ///
    /// # Arguments
    ///
    /// * `cursor` - Where the brush is.
    /// * `pressure` - How hard the user pushes the pen.
    pub fn go_to(&mut self, cursor: &Cursor, pressure: f32) {
        self.points.push(cursor.center);
        self.radii.push(cursor.radius);
        self.pressures.push(pressure);
    }

    /// Forgets the last points.
    ///
    /// # Arguments
    ///
    /// * `count` - How many are left.
    pub fn go_back(&mut self, count: usize) {
        self.points.truncate(count);
        self.radii.truncate(count);
        self.pressures.truncate(count);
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
            turn: self.turn,
            view: self.eye.map_or(Vec3::ZERO, |eye| eye - center),
            pressure: self
                .pressures
                .get(index)
                .map_or(1.0, |it| it.clamp(0.0, 1.0)),
        }
    }

    /// What it sculpts with.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What runs the action.
    /// * `kind` - The brush.
    /// * `space` - Where the mesh is.
    fn held(&self, ctx: &ActionContext, kind: &SculptBrushKind, space: &Space) -> SculptBrush {
        let settings = ctx.session.get::<SculptSettings>().cloned();
        let mut settings = settings.unwrap_or_default().of(kind);
        settings.strength = self.strength.unwrap_or(settings.strength);
        settings.spacing = self.spacing.unwrap_or(settings.spacing);
        settings.builds_up = self.builds_up.unwrap_or(settings.builds_up);
        settings.pen = self.pen.unwrap_or(settings.pen);
        settings.falloff = self.falloff.clone().unwrap_or(settings.falloff);
        settings.is_inverted = self.is_inverted.unwrap_or(settings.is_inverted);
        settings.hardness = self.hardness.unwrap_or(settings.hardness);
        settings.smoothing = self.smoothing.unwrap_or(settings.smoothing);
        settings.is_circle = self.is_circle.unwrap_or(settings.is_circle);
        settings.is_front_only = self.is_front_only.unwrap_or(settings.is_front_only);
        settings.plane = self.plane.unwrap_or(settings.plane);
        for (own, given) in settings.own.iter_mut().zip(&self.own) {
            *own = *given;
        }
        let symmetry = [self.mirror_x, self.mirror_y, self.mirror_z];
        settings.held(kind, ctx.extensions, space, symmetry)
    }

    /// The mesh once it is sculpted, which takes a while for a dense one.
    ///
    /// # Arguments
    ///
    /// * `target` - What to sculpt.
    /// * `brush` - What to sculpt with.
    fn sculpted(&self, target: &Target, brush: SculptBrush) -> EditMesh {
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
        let numbers = self.radii.iter().chain([&self.radius]);
        if numbers
            .chain(&self.strength)
            .any(|it| !(0.0..=f32::MAX).contains(it))
        {
            return Err(ActionError::new(tr(
                "A size or a strength cannot be below zero",
            )));
        }
        let limits = kind.own.iter().map(|setting| setting.limits);
        let is_out = |(own, [lowest, highest]): (&f32, [f32; 2])| !(lowest..=highest).contains(own);
        if self.own.len() > kind.own.len() || self.own.iter().zip(limits).any(is_out) {
            return Err(wrong_own(kind));
        }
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

    fn prepare(&self, ctx: &ActionContext) -> Option<Task<Prepared>> {
        let (target, kind) = self.target(ctx).ok()?;
        if Sculpted::find(ctx.session, self, &target.mesh).is_some() {
            return None;
        }
        let (action, brush) = (self.clone(), self.held(ctx, &kind, &target.space));
        Some(ctx.tasks.start(move || -> Prepared {
            let sculpted = Sculpted {
                after: Arc::new(action.sculpted(&target, brush)),
                before: target.mesh,
                action,
            };
            Box::new(move |session| sculpted.give(session))
        }))
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let (target, kind) = self.target(ctx)?;
        let known = Sculpted::find(ctx.session, &self, &target.mesh);
        Sculpted::forget(ctx.session, &self);
        let mesh = known.unwrap_or_else(|| {
            let brush = self.held(ctx, &kind, &target.space);
            Arc::new(self.sculpted(&target, brush))
        });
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

/// What an action does, known before it runs: the user already made the stroke, or it was computed in the background.
#[derive(Clone)]
pub struct Sculpted {
    pub action: Sculpt,
    pub before: Arc<EditMesh>,
    pub after: Arc<EditMesh>,
}

/// Those that the actions did not look for yet. It is in the session.
#[derive(Resource, Default)]
#[resource(id = "sculpt.known")]
pub struct Known(Vec<Sculpted>);

impl Sculpted {
    /// Keeps it for its action.
    ///
    /// # Arguments
    ///
    /// * `session` - Where the action finds it.
    pub fn give(self, session: &mut ResourceMap) {
        let mut known = session.remove::<Known>().unwrap_or_default();
        known.0.push(self);
        session.insert(known);
    }

    /// The mesh once it is sculpted, if it is known.
    ///
    /// # Arguments
    ///
    /// * `session` - Where it was given.
    /// * `action` - The action.
    /// * `mesh` - What it changes.
    fn find(session: &ResourceMap, action: &Sculpt, mesh: &Arc<EditMesh>) -> Option<Arc<EditMesh>> {
        let is_it = |it: &&Self| Arc::ptr_eq(&it.before, mesh) && it.action == *action;
        let known = session.get::<Known>()?.0.iter().find(is_it)?;
        Some(known.after.clone())
    }

    /// Lets go of what an action does.
    ///
    /// # Arguments
    ///
    /// * `session` - Where it was given.
    /// * `action` - The action.
    fn forget(session: &mut ResourceMap, action: &Sculpt) {
        let mut known = session.remove::<Known>().unwrap_or_default();
        known.0.retain(|it| it.action != *action);
        session.insert(known);
    }
}

/// Says which numbers a brush can have in [`Sculpt::own`].
///
/// # Arguments
///
/// * `kind` - The brush.
fn wrong_own(kind: &SculptBrushKind) -> ActionError {
    let each = kind.own.iter().map(|setting| {
        let [lowest, highest] = setting.limits;
        format!("{} ({lowest} - {highest})", tr(setting.label))
    });
    let each = each.collect::<Vec<_>>().join(", ");
    ActionError::new(tr_with(
        "What only this brush has, in order: {each}",
        &[("each", &each)],
    ))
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
