use crate::actions::unknown;
use crate::axes::AxesOf;
use crate::target::{Space, Target};
use crate::texture::View;
use crate::whole::{Changed, Job, edited};
use bevy_reflect::Reflect;
use edit_mesh_types::{EditMesh, Topology};
use editor_api::ui_kit::tr;
use editor_api::{Action, ActionContext, ActionError, ActionLook, Prepared};
use engine_api::Task;
use engine_api::ecs::{Component, Entity};
use glam::{Affine3A, Mat3, Vec3};
use sculpt_editor_types::{SculptPivotKind, sculpt_pivots};
use sculpt_types::{PivotInput, SculptEdit, SculptTransform};
use std::sync::Arc;

/// Moves, turns and resizes a sculpture, or what its mask leaves free. What is partly protected follows less, and what is
/// put away stays there. It is resized first, then turned, then moved.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "sculpt.transform")]
pub struct TransformSculpture {
    /// The mesh, or the last selected object. It must be one that can be edited.
    pub object: Option<Entity>,
    /// How far it goes along each axis, in meters.
    pub offset: Vec3,
    /// What it turns around, along the axes. Any length but 0.
    pub axis: Vec3,
    /// How much it turns, in degrees.
    pub angle: f32,
    /// How many times larger it is along each axis.
    pub factors: Vec3,
    /// Whose axes these are.
    pub axes_of: AxesOf,
    /// How the user sees the world, for the axes of their screen.
    pub view: View,
    /// What it is turned and resized around, in the world.
    pub pivot: Option<Vec3>,
    /// Without a `pivot`, where it is: `sculpt.pivot_free` for the middle of what the mask leaves free,
    /// `sculpt.pivot_border` for the middle of the border of the mask, or `sculpt.pivot_origin` for the origin of the
    /// object. Other plugins can add more.
    pub pivot_at: String,
    /// Along which axes of the mesh the other side does the same, seen in a mirror.
    pub mirror: [bool; 3],
}

impl Default for TransformSculpture {
    fn default() -> Self {
        Self {
            object: None,
            offset: Vec3::ZERO,
            axis: Vec3::Y,
            angle: 0.0,
            factors: Vec3::ONE,
            axes_of: AxesOf::World,
            view: View::default(),
            pivot: None,
            pivot_at: "sculpt.pivot_free".to_owned(),
            mirror: [false; 3],
        }
    }
}

/// How the action is shown.
pub fn look() -> ActionLook<TransformSculpture> {
    ActionLook::new("Transform the sculpture")
}

impl TransformSculpture {
    /// What happens to the mesh.
    ///
    /// # Arguments
    ///
    /// * `space` - Where the object is.
    /// * `pivot` - What it is done around, in the space of the mesh.
    pub fn held(&self, space: &Space, pivot: Vec3) -> SculptTransform {
        if !self.does_something() {
            return SculptTransform {
                change: Affine3A::IDENTITY,
                pivot,
                mirror: self.mirror,
            };
        }
        let axes = self.axes_of.in_world(space, &self.view);
        let turn = match self.axis.try_normalize() {
            Some(axis) => Mat3::from_axis_angle(axis, self.angle.to_radians()),
            None => Mat3::IDENTITY,
        };
        let change = axes * turn * Mat3::from_diagonal(self.factors) * axes.transpose();
        let center = space.to_world.transform_point3(pivot);
        let to = center + axes * self.offset - change * center;
        let in_world = Affine3A::from_mat3_translation(change, to);
        SculptTransform {
            change: space.to_mesh * in_world * space.to_world,
            pivot,
            mirror: self.mirror,
        }
    }

    /// Whether anything moves. Otherwise, going to the world and back would still move the mesh a little.
    fn does_something(&self) -> bool {
        self.offset != Vec3::ZERO || self.angle != 0.0 || self.factors != Vec3::ONE
    }

    /// The mesh to change, and where its pivot is without one in the settings.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What runs the action.
    ///
    /// # Errors
    ///
    /// Fails if there is no such pivot, or if nothing can be sculpted.
    fn target(&self, ctx: &ActionContext) -> Result<(Target, SculptPivotKind), ActionError> {
        ctx.check_stopped()?;
        let all = sculpt_pivots(ctx.extensions);
        let Some(kind) = all.iter().find(|kind| kind.id == self.pivot_at) else {
            let known: Vec<_> = all.iter().map(|kind| kind.id).collect();
            return Err(unknown(&self.pivot_at, &known));
        };
        if self.angle != 0.0 && self.axis == Vec3::ZERO {
            return Err(ActionError::new(tr("The axis has no direction")));
        }
        let object = ctx.object(self.object)?;
        let target = Target::find(ctx.world, Some(object));
        let target = target.map_err(|missing| ActionError::new(missing.help()))?;
        Ok((target, *kind))
    }

    /// The work to do.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What runs the action.
    ///
    /// # Errors
    ///
    /// Fails if the action cannot be done.
    fn job(&self, ctx: &ActionContext) -> Result<Job, ActionError> {
        let (target, kind) = self.target(ctx)?;
        let (action, space) = (self.clone(), target.space);
        let work = move |mesh: &Arc<EditMesh>, topology: &Arc<Topology>| {
            let mut new = EditMesh::clone(mesh);
            let object = edited(&mut new, topology, |input| {
                let pivot = match action.pivot {
                    Some(pivot) => space.to_mesh.transform_point3(pivot),
                    None => {
                        let input = PivotInput::new(&input, action.mirror);
                        (kind.place)(&input).ok_or("This pivot is nowhere")?
                    }
                };
                let transform = action.held(&space, pivot);
                let places = transform.places(mesh.positions(), &input.free(None));
                Ok(SculptEdit::Places(places))
            })?;
            Ok(Changed { mesh: new, object })
        };
        Ok(Job {
            target,
            label: self.label(),
            work: Box::new(work),
        })
    }

    /// What the user reads when they undo it.
    fn label(&self) -> &'static str {
        let is_moved = self.offset != Vec3::ZERO;
        let is_turned = self.angle != 0.0;
        match (is_moved, is_turned, self.factors != Vec3::ONE) {
            (_, false, false) => "Move",
            (false, true, false) => "Rotate",
            (false, false, true) => "Resize",
            _ => "Transform the sculpture",
        }
    }
}

impl Action for TransformSculpture {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        self.target(ctx).map(drop)
    }

    fn prepare(&self, ctx: &ActionContext) -> Option<Task<Prepared>> {
        let job = self.job(ctx).ok()?;
        if job.is_ready(ctx, self) {
            return None;
        }
        Some(job.prepare(ctx, self.clone()))
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.job(ctx)?.finish(ctx, &self)
    }
}
