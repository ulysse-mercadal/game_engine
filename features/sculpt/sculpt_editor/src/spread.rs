use crate::actions::unknown;
use crate::target::{Space, Target};
use crate::whole::{Changed, Job, edited};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology};
use editor_api::ui_kit::tr;
use editor_api::{Action, ActionContext, ActionError, ActionLook, FieldLook, Prepared};
use engine_api::Task;
use engine_api::ecs::{Component, Entity};
use sculpt_editor_types::{SculptSpread, sculpt_spreads};
use sculpt_types::{SculptInput, Spread, SpreadLook, SpreadMade, groups_of};
use std::sync::Arc;

/// Protects a part of a sculpture, or puts it in a group of faces, from a face to as far as wanted along the surface. What
/// is put away stays as it is.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "sculpt.spread")]
pub struct SpreadSculpture {
    /// The mesh, or the last selected object. It must be one that can be edited.
    pub object: Option<Entity>,
    /// What to do: `spread_mask` protects what is close, `spread_mask_normals` protects what looks the same way,
    /// `spread_group` puts what is close in a new group, and `spread_same_group` makes the group of `face` larger. They
    /// all start with `sculpt.`. Other plugins can add more.
    pub spread: String,
    /// The face where it starts.
    pub face: u32,
    /// How far it goes, in meters along the surface. For `spread_mask_normals`, how much the surface turns on the way, in
    /// radians. If the object is not scaled the same along each axis, meters are so on average.
    pub reach: f32,
    /// The axes of the mesh that it is the same on both sides of: X, Y and Z. Not for `spread_same_group`, that starts from
    /// the whole group.
    pub mirror: [bool; 3],
    /// Changes what is farther instead.
    pub is_inverted: bool,
    /// Keeps what is already protected.
    pub keeps_mask: bool,
}

impl Default for SpreadSculpture {
    fn default() -> Self {
        Self {
            object: None,
            spread: "sculpt.spread_mask".to_owned(),
            face: 0,
            reach: 0.5,
            mirror: [false; 3],
            is_inverted: false,
            keeps_mask: false,
        }
    }
}

/// How the action is shown.
pub fn look() -> ActionLook<SpreadSculpture> {
    ActionLook::new("Extend from a place").field(FieldLook::new("reach", "Reach").at_least(0.0))
}

impl SpreadSculpture {
    /// The spread for a sculpture.
    ///
    /// # Arguments
    ///
    /// * `kind` - What it does.
    /// * `input` - The sculpture.
    pub fn held(&self, kind: &SculptSpread, input: &SculptInput) -> Spread {
        let look = SpreadLook {
            made: kind.made,
            is_inverted: self.is_inverted,
            keeps_mask: self.keeps_mask,
        };
        Spread::new(input, self.face, self.mirror, kind.ways, look)
    }

    /// The mesh to change, and what to do.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What runs the action.
    ///
    /// # Errors
    ///
    /// Fails if there is no such spread or face, if the face has no group to make larger, or if nothing can be sculpted.
    fn target(&self, ctx: &ActionContext) -> Result<(Target, SculptSpread), ActionError> {
        ctx.check_stopped()?;
        let all = sculpt_spreads(ctx.extensions);
        let Some(kind) = all.iter().find(|kind| kind.id == self.spread) else {
            let known: Vec<_> = all.iter().map(|kind| kind.id).collect();
            return Err(unknown(&self.spread, &known));
        };
        let object = ctx.object(self.object)?;
        let target = Target::now(ctx.world, object)?;
        if self.face as usize >= target.mesh.count(Domain::Face) {
            return Err(ActionError::new(tr("The mesh does not have this face")));
        }
        if !can_start(kind, &target.mesh, self.face) {
            return Err(ActionError::new(tr("This face is in no group")));
        }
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
        let action = self.clone();
        let reach = in_mesh(&kind, &target.space, self.reach);
        let work = move |mesh: &Arc<EditMesh>, topology: &Arc<Topology>| {
            let mut new = EditMesh::clone(mesh);
            let object = edited(&mut new, topology, |input| {
                Ok(action.held(&kind, &input).edit(mesh, reach))
            })?;
            Ok(Changed { mesh: new, object })
        };
        Ok(Job {
            target,
            label: kind.label,
            work: Box::new(work),
        })
    }
}

/// Whether a spread can start from a face. What makes a group larger needs one.
///
/// # Arguments
///
/// * `kind` - The spread.
/// * `mesh` - The mesh.
/// * `face` - The face, that the mesh has.
pub fn can_start(kind: &SculptSpread, mesh: &EditMesh, face: u32) -> bool {
    kind.made != SpreadMade::SameGroup || groups_of(mesh)[face as usize] != 0
}

/// How far a spread goes in the space of the mesh.
///
/// # Arguments
///
/// * `kind` - The spread.
/// * `space` - Where the object is.
/// * `reach` - See [`SpreadSculpture::reach`].
pub fn in_mesh(kind: &SculptSpread, space: &Space, reach: f32) -> f32 {
    match kind.is_length {
        true => space.length(reach),
        false => reach,
    }
}

impl Action for SpreadSculpture {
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
