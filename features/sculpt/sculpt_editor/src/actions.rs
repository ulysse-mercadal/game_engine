//! What the user and AIs can do to sculpt.

use crate::cloth_panel;
use crate::colors::{of_screen, on_screen};
use crate::cursor::Cursor;
use crate::detail::StrokeDetail;
use crate::guards::{GuardInUse, guards_of};
use crate::plane;
use crate::settings::{BrushSettings, SculptSettings, color_modes};
use crate::symmetry_panel;
use crate::target::{Space, Target};
use crate::texture::{self, BrushTexture, View, reads_texture};
use crate::texture_panel;
use bevy_reflect::Reflect;
use edit_mesh_types::EditMesh;
use editor_api::ui_kit::{tr, tr_with};
use editor_api::{
    Action, ActionContext, ActionError, ActionLook, EditorRegistrar, FieldLook, Prepared,
};
use engine_api::ecs::{Component, Entity, Resource};
use engine_api::{ResourceMap, Task};
use glam::Vec3;
use mesh_detail_types::Detail;
use modeling_types::{ReplaceSculpture, Sculpture};
use paint_editor_types::falloffs;
use sculpt_editor_types::{
    DetailUse, OwnSetting, OwnUnit, SculptBrushKind, sculpt_brushes, sculpt_guards,
};
use sculpt_types::{
    ClothFeel, DabPlace, FineSurface, Footprint, Guard, Pattern, PenUse, SculptBrush, SculptGoal,
    SculptPlane, SculptStroke, SculptSurface, SculptSymmetry, SculptTexture, TextureLook,
    is_same_sculpture,
};
use std::path::PathBuf;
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
        .field(cloth_panel::look())
        .field(symmetry_panel::look())
        .field(texture_panel::look())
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
    /// What to sculpt with. These add volume: `sculpt.draw`, `draw_sharp`, `clay`, `clay_strips`, `clay_thumb`,
    /// `layer`, `inflate`, `blob`, `crease`, `soft_crease`. These flatten: `smooth`, `sharpen`, `flatten`, `scrape`,
    /// `fill`, `two_planes`, `plateau`, `trim`. These pull: `grab`, `grab_flat`, `grab_silhouette`, `grab_elastic`,
    /// `snake`, `soft_snake`, `pull`, `nudge`, `thumb`, `twist`, `pose`, `border`, `pinch`, and
    /// `project` lays the surface on the other visible objects. These move the surface as
    /// cloth, that follows and folds: `cloth_drag`, `cloth_push`, `cloth_grab`, `cloth_grab_flat`, `cloth_grab_random`,
    /// `cloth_gather`, `cloth_fold`, `cloth_inflate`, `cloth_grow`, `cloth_stretch`, `cloth_bend`, `cloth_bend_border`,
    /// `cloth_twist_border`. These protect from the others: `mask`, `smooth_mask`. These put faces together: `group`,
    /// `relax_groups`. These leave the shape as it is: `density` changes how fine the faces are, `slide` and `gather`
    /// move them. These only change the details that a mesh has on several levels: `erase_relief`, `smear_relief`. These change the colors over the material: `paint_soft`, `paint_hard`, `paint_square`, `airbrush`,
    /// `blend_soft`, `blend_hard`, `blend_square`, `blur`, `smear`. They all start with `sculpt.`. Other plugins can
    /// add more.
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
    /// What a brush that paints lays, as red, green and blue on a screen, from 0 to 1. Without it, what the user chose.
    pub color: Option<Vec3>,
    /// How this color goes with the one below. Without it, what the user chose for this brush.
    pub blend: Option<String>,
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
    /// What the cloth is made of, for the brushes that move some. Its mass only counts for those that push it: `cloth_drag`,
    /// `cloth_push`, `cloth_gather`, `cloth_fold` and `cloth_inflate`. Without it, what the user chose.
    pub cloth: Option<ClothFeel>,
    /// An image that changes how strong the brush is in each place. Without it, what the user chose.
    pub texture: Option<BrushTexture>,
    /// How the user sees the mesh, for a texture that is laid as they see it. Without it, from `eye` to the first point.
    pub view: Option<View>,
    /// Another number gives another chance to a texture that is laid or turned at random.
    pub seed: u32,
    /// The numbers that only some brushes have, in this order. `layer`: its height in meters. `blob`: its roundness.
    /// `crease`, `soft_crease` and `snake`: how much they tighten. `two_planes`: their angle in degrees. `plateau`: how
    /// far above, then below it reaches, in radiuses. `trim`: how deep it cuts, in radiuses. `grab_elastic` and
    /// `soft_snake`: how much volume they keep. `pose`: how soft the joint is, then how far it goes from the brush, in
    /// radiuses. `border`: 0 bends it, 1 twists it, 2 makes it larger, 3 inflates it and 4 moves it.
    /// `cloth_grab_random`: the size of the folds, in radiuses. `project`: 0 goes along the view, 1 along the brush and 2
    /// to the closest place. Without them, what the user chose.
    pub own: Vec<f32>,
    /// How far the brush turned around the first point, in radians, counterclockwise from outside. Only for a brush
    /// that twists.
    pub turn: f32,
    /// Where else the brush does the same, and which way it can move the surface. Without it, only what it touches moves.
    pub symmetry: SculptSymmetry,
    /// What the brush leaves as it is. Without it, only the mask protects.
    pub guards: Vec<GuardInUse>,
    /// The size that the faces below the brush get, for it to have enough of them. Without it, the faces stay as they are.
    /// `sculpt.density` needs it, and does nothing else. Brushes that smooth, protect, or bring the surface back to how it
    /// was cannot have it.
    pub detail: Option<StrokeDetail>,
}

/// What an action sculpts with.
struct InHand {
    brush: SculptBrush,
    /// How the image is laid.
    look: TextureLook,
    /// The image. `None` without one.
    file: Option<PathBuf>,
    guards: Vec<Guard>,
    /// Where the brush brings the vertices, if it needs to know.
    goal: Option<Arc<dyn SculptGoal>>,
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
            color: None,
            blend: None,
            builds_up: None,
            is_inverted: None,
            falloff: None,
            hardness: None,
            smoothing: None,
            is_circle: None,
            is_front_only: None,
            plane: None,
            cloth: None,
            texture: None,
            view: None,
            seed: 0,
            own: Vec::new(),
            turn: 0.0,
            symmetry: SculptSymmetry::NONE,
            guards: Vec::new(),
            detail: None,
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
    /// * `all` - What they chose for all the brushes.
    pub fn new(
        object: Entity,
        kind: &SculptBrushKind,
        settings: &BrushSettings,
        all: &SculptSettings,
    ) -> Self {
        let color = all.colors[settings.color_index()];
        Self {
            object: Some(object),
            brush: kind.id.to_owned(),
            strength: Some(settings.strength),
            spacing: Some(settings.spacing),
            color: Some(of_screen(color)),
            builds_up: Some(settings.builds_up),
            pen: Some(settings.pen),
            is_inverted: Some(settings.is_inverted),
            hardness: Some(settings.hardness),
            smoothing: Some(settings.smoothing),
            is_circle: Some(settings.is_circle),
            is_front_only: Some(settings.is_front_only),
            plane: Some(settings.plane),
            cloth: kind.cloth.map(|_| settings.cloth),
            texture: Some(settings.texture.clone()),
            own: settings.own.clone(),
            symmetry: all.symmetry,
            guards: all.guards.clone(),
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

    /// How large the triangles have to be at one of the points, in the space of the mesh. `None` if they stay as they are.
    ///
    /// # Arguments
    ///
    /// * `index` - Which one.
    /// * `space` - Where the mesh is.
    pub fn detail_at(&self, index: usize, space: &Space) -> Option<Detail> {
        Some(self.detail.as_ref()?.at(index, space))
    }

    /// The color that a brush lays, as it is written for a screen.
    ///
    /// # Arguments
    ///
    /// * `all` - What the user chose.
    /// * `settings` - The same, for this brush only.
    fn color(&self, all: &SculptSettings, settings: &BrushSettings) -> [u8; 3] {
        let chosen = all.colors[settings.color_index()];
        self.color.map_or(chosen, on_screen)
    }

    /// The image of the brush, as it is laid on the mesh.
    ///
    /// # Arguments
    ///
    /// * `pattern` - The image.
    /// * `look` - How it is laid.
    /// * `space` - Where the mesh is.
    pub fn laid(&self, pattern: Pattern, look: TextureLook, space: &Space) -> SculptTexture {
        let first = self.points.first();
        let view = self.view.or_else(|| Some(View::toward(self.eye?, *first?)));
        SculptTexture {
            pattern,
            look,
            camera: view.map(|view| view.camera(space)),
            meters: space.meters(),
            seed: self.seed,
        }
    }

    /// What it sculpts with.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What runs the action.
    /// * `kind` - The brush.
    /// * `space` - Where the mesh is.
    ///
    /// # Errors
    ///
    /// If the image of the brush does not exist, or if nobody looks and the brush needs it.
    fn held(
        &self,
        ctx: &ActionContext,
        kind: &SculptBrushKind,
        space: &Space,
    ) -> Result<InHand, ActionError> {
        let all = ctx.session.get::<SculptSettings>().cloned();
        let all = all.unwrap_or_default();
        let mut settings = all.of(kind);
        settings.strength = self.strength.unwrap_or(settings.strength);
        settings.spacing = self.spacing.unwrap_or(settings.spacing);
        settings.builds_up = self.builds_up.unwrap_or(settings.builds_up);
        settings.pen = self.pen.unwrap_or(settings.pen);
        settings.blend = self.blend.clone().unwrap_or(settings.blend);
        settings.falloff = self.falloff.clone().unwrap_or(settings.falloff);
        settings.is_inverted = self.is_inverted.unwrap_or(settings.is_inverted);
        settings.hardness = self.hardness.unwrap_or(settings.hardness);
        settings.smoothing = self.smoothing.unwrap_or(settings.smoothing);
        settings.is_circle = self.is_circle.unwrap_or(settings.is_circle);
        settings.is_front_only = self.is_front_only.unwrap_or(settings.is_front_only);
        settings.plane = self.plane.unwrap_or(settings.plane);
        settings.cloth = self.cloth.unwrap_or(settings.cloth);
        for (own, given) in settings.own.iter_mut().zip(&self.own) {
            *own = *given;
        }
        let mut texture = self.texture.clone().unwrap_or(settings.texture.clone());
        if !reads_texture(kind) {
            texture = BrushTexture::default();
        }
        let mut brush = settings.held(kind, ctx.extensions, space, self.symmetry);
        brush.paint = settings.paint(ctx.extensions, self.color(&all, &settings));
        if self.detail.is_some() && brush.footprint == Footprint::Circle && self.eye.is_none() {
            return Err(ActionError::new(tr(
                "A circle needs `eye` to change the size of the faces",
            )));
        }
        brush.builds_up |= self.detail.is_some();
        Ok(InHand {
            file: texture.file(ctx.world)?,
            look: texture.look(kind),
            guards: guards_of(&sculpt_guards(ctx.extensions), &self.guards),
            goal: None,
            brush,
        })
    }

    /// The same, with where the brush brings the vertices.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What runs the action.
    /// * `kind` - The brush.
    /// * `target` - What to sculpt.
    ///
    /// # Errors
    ///
    /// The same, or if what the brush goes toward is not there.
    fn held_with_goal(
        &self,
        ctx: &ActionContext,
        kind: &SculptBrushKind,
        target: &Target,
    ) -> Result<InHand, ActionError> {
        Ok(InHand {
            goal: target.goal(kind, ctx.world, ctx.extensions, None)?,
            ..self.held(ctx, kind, &target.space)?
        })
    }

    /// The mesh once it is sculpted, which takes a while for a dense one.
    ///
    /// # Arguments
    ///
    /// * `target` - What to sculpt.
    /// * `hand` - What to sculpt with.
    ///
    /// # Errors
    ///
    /// If the image cannot be read.
    fn sculpted(&self, target: &Target, hand: InHand) -> Result<EditMesh, ActionError> {
        let pattern = hand.file.map(texture::read).transpose()?;
        let texture = pattern.map(|pattern| self.laid(pattern, hand.look, &target.space));
        let mut stroke = SculptStroke::new(hand.brush).with_texture(texture);
        stroke = stroke.with_guards(hand.guards).with_goal(hand.goal);
        let mut surface = SculptSurface::new(&target.mesh);
        let places = (0..self.points.len()).map(|index| target.space.dab(self.dab(index)));
        if self.detail.is_some() {
            let mut fine = FineSurface::new(&surface);
            let sizes = (0..self.points.len()).map(|index| self.detail_at(index, &target.space));
            let mut last = None;
            for (place, detail) in places.zip(sizes.flatten()) {
                stroke.touch_fine(&surface, &mut fine, place, &detail);
                last = Some(detail);
            }
            if let Some(detail) = last {
                stroke.end_fine(&surface, &mut fine, &detail);
            }
            return Ok(fine.mesh());
        }
        places.for_each(|place| _ = stroke.touch(&mut surface, place));
        stroke.end(&mut surface);
        Ok(surface.mesh().clone())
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
        let is_between = |(own, setting): (&f32, &OwnSetting)| {
            matches!(setting.unit, OwnUnit::Choice(_)) && own.fract() != 0.0
        };
        let is_wrong = self.own.iter().zip(limits).any(is_out)
            || self.own.iter().zip(kind.own).any(is_between);
        if self.own.len() > kind.own.len() || is_wrong {
            return Err(wrong_own(kind));
        }
        let is_valid = |feel: ClothFeel| kind.cloth.is_some() && feel.is_valid();
        if !self.cloth.is_none_or(is_valid) {
            return Err(ActionError::new(tr("This brush cannot move such cloth")));
        }
        let is_wrong = match &self.detail {
            Some(detail) => !kind.can_refine() || !detail.is_valid(),
            None => kind.detail == DetailUse::Only,
        };
        if is_wrong {
            return Err(ActionError::new(tr(
                "This brush cannot give that size to the faces",
            )));
        }
        let shapes = falloffs(ctx.extensions);
        let shapes: Vec<_> = shapes.iter().map(|shape| shape.id).collect();
        let falloff = self.falloff.as_deref();
        if let Some(falloff) = falloff.filter(|falloff| !shapes.contains(falloff)) {
            return Err(unknown(falloff, &shapes));
        }
        let modes = color_modes(ctx.extensions);
        let modes: Vec<_> = modes.iter().map(|mode| mode.id).collect();
        let blend = self.blend.as_deref();
        if let Some(blend) = blend.filter(|blend| !modes.contains(blend)) {
            return Err(unknown(blend, &modes));
        }
        let known = sculpt_guards(ctx.extensions);
        self.guards.iter().try_for_each(|used| used.check(&known))?;
        let object = ctx.object(self.object)?;
        let target = Target::now(ctx.world, object)?;
        if self.detail.is_some() {
            target.check_faces()?;
        }
        Ok((target, *kind))
    }
}

impl Action for Sculpt {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        let (target, kind) = self.target(ctx)?;
        if self.symmetry.locked == [true; 3] && kind.mark.is_none() {
            return Err(ActionError::new(tr("Every axis is locked")));
        }
        self.held(ctx, &kind, &target.space).map(drop)
    }

    fn prepare(&self, ctx: &ActionContext) -> Option<Task<Prepared>> {
        let (target, kind) = self.target(ctx).ok()?;
        if Sculpted::find(ctx.session, self, &target.mesh).is_some() {
            return None;
        }
        let hand = self.held_with_goal(ctx, &kind, &target).ok()?;
        let action = self.clone();
        Some(ctx.tasks.start(move || -> Prepared {
            let after = action.sculpted(&target, hand);
            let after = after.ok().and_then(|after| {
                let after = target.sculpture.with(Arc::new(after)).ok()?;
                Some(Sculpted {
                    after,
                    before: target.mesh,
                    action,
                })
            });
            Box::new(move |session| {
                if let Some(sculpted) = after {
                    sculpted.give(session);
                }
            })
        }))
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let (target, kind) = self.target(ctx)?;
        let known = Sculpted::find(ctx.session, &self, &target.mesh);
        Sculpted::forget(ctx.session, &self);
        let before = target.mesh.clone();
        let change = match known {
            Some(sculpture) => ReplaceSculpture {
                path: target.path,
                sculpture,
            },
            None => {
                let hand = self.held_with_goal(ctx, &kind, &target)?;
                let mesh = self.sculpted(&target, hand)?;
                target.replace(mesh)?
            }
        };
        if is_same_sculpture(&change.sculpture.mesh, &before) {
            return Err(ActionError::new(tr("The brush touches nothing there")));
        }
        ctx.commands.run(tr("Sculpt"), change);
        Ok(())
    }
}

/// What an action does, known before it runs: the user already made the stroke, or it was computed in the background.
#[derive(Clone)]
pub struct Sculpted {
    pub action: Sculpt,
    pub before: Arc<EditMesh>,
    pub after: Sculpture,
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

    /// What the mesh becomes, if it is known.
    ///
    /// # Arguments
    ///
    /// * `session` - Where it was given.
    /// * `action` - The action.
    /// * `mesh` - What it changes.
    fn find(session: &ResourceMap, action: &Sculpt, mesh: &Arc<EditMesh>) -> Option<Sculpture> {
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
        let values = match setting.unit {
            OwnUnit::Choice(names) => {
                let names = (0..).zip(names);
                let names = names.map(|(number, name): (u32, _)| format!("{number}: {}", tr(name)));
                names.collect::<Vec<_>>().join(", ")
            }
            _ => format!("{lowest} - {highest}"),
        };
        format!("{} ({values})", tr(setting.label))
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
pub fn unknown(given: &str, known: &[&str]) -> ActionError {
    ActionError::new(tr_with(
        "`{given}` does not exist. Choices: {known}",
        &[("given", &given), ("known", &known.join(", "))],
    ))
}
