use crate::sculptor::Sculptor;
use crate::target::Target;
use edit_mesh_types::{AttributeValue, Domain, EditMesh, EditableMesh, Topology, names};
use editor_api::ui_kit::tr;
use editor_api::{Action, ActionContext, ActionError, Prepared};
use engine_api::ecs::{Entity, Resource};
use engine_api::{Assets, ResourceMap, SetComponent, Task};
use glam::Vec4;
use mesh_tools_types::hide_faces;
use modeling_editor_types::{InSteps, Steps};
use modeling_types::{ReplaceSculpture, Sculpture, free_path};
use scene_types::Name;
use sculpt_types::{SculptEdit, SculptInput, groups_of, is_same_sculpture, is_same_view, mask_of};
use std::any::Any;
use std::sync::Arc;

/// Makes the new sculpture from the old mesh, and from what is around each of its elements. Or says why it cannot, with
/// a sentence to translate.
pub type Work =
    Box<dyn FnOnce(&Arc<EditMesh>, &Arc<Topology>) -> Result<Changed, &'static str> + Send>;

/// What a sculpture becomes.
#[derive(Clone)]
pub struct Changed {
    pub mesh: EditMesh,
    /// What goes in another object.
    pub object: Option<EditMesh>,
}

/// A change of a whole sculpture, that can take a while.
pub struct Job {
    pub target: Target,
    /// What the user reads when they undo it.
    pub label: &'static str,
    pub work: Work,
}

/// The mesh once it is changed, computed in the background. It is in the session until the action takes it.
#[derive(Resource)]
#[resource(id = "sculpt.changed")]
struct Ready {
    /// What the action was.
    action: Box<dyn Any + Send + Sync>,
    object: Entity,
    before: Arc<EditMesh>,
    after: Result<Changed, &'static str>,
    /// The same, if the user saw it already.
    shown: Option<Sculpture>,
}

impl Ready {
    /// Whether it is what an action does to an object now.
    ///
    /// # Arguments
    ///
    /// * `action` - The action.
    /// * `target` - The object.
    fn is_for<A: Action + PartialEq>(&self, action: &A, target: &Target) -> bool {
        self.action.downcast_ref() == Some(action)
            && self.object == target.object
            && Arc::ptr_eq(&self.before, &target.mesh)
    }
}

/// Keeps what an action does, for it not to compute it again: the user already saw it.
///
/// # Arguments
///
/// * `session` - Where the action finds it.
/// * `action` - The action, that comes next.
/// * `object` - What it changes.
/// * `before` - The mesh of this object.
/// * `after` - What it becomes.
pub fn know<A: Action + Clone + Sync>(
    session: &mut ResourceMap,
    action: &A,
    object: Entity,
    before: Arc<EditMesh>,
    after: Sculpture,
) {
    session.insert(Ready {
        action: Box::new(action.clone()),
        object,
        before,
        after: Ok(Changed {
            mesh: EditMesh::clone(&after.mesh),
            object: None,
        }),
        shown: Some(after),
    });
}

impl Job {
    /// Starts the work in the background, for [`finish`](Self::finish) not to wait.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What runs the action.
    /// * `action` - The action that needs it.
    pub fn prepare(self, ctx: &ActionContext, action: impl Action + Sync) -> Task<Prepared> {
        let sculptor = ctx.session.get::<Sculptor>();
        let topology = sculptor.and_then(|it| it.topology(&self.target.mesh));
        ctx.tasks.start(move || -> Prepared {
            let before = self.target.mesh;
            let topology = topology.unwrap_or_else(|| Arc::new(Topology::new(&before)));
            let after = (self.work)(&before, &topology);
            let ready = Ready {
                action: Box::new(action),
                object: self.target.object,
                before,
                after,
                shown: None,
            };
            Box::new(move |session| session.insert(ready))
        })
    }

    /// Whether the result of an action is known already, for it not to be prepared.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What runs the action.
    /// * `action` - The action.
    pub fn is_ready<A: Action + PartialEq>(&self, ctx: &ActionContext, action: &A) -> bool {
        let ready = ctx.session.get::<Ready>();
        ready.is_some_and(|ready| ready.is_for(action, &self.target))
    }

    /// Changes the mesh of the scene, with what was prepared if it is still for the same mesh.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What runs the action.
    /// * `action` - The action.
    ///
    /// # Errors
    ///
    /// Fails if the work does, or if nothing changes.
    pub fn finish<A: Action + PartialEq>(
        self,
        ctx: &mut ActionContext,
        action: &A,
    ) -> Result<(), ActionError> {
        let Self {
            target,
            label,
            work,
        } = self;
        let ready = ctx.session.remove::<Ready>();
        let (changed, shown) = match ready.filter(|ready| ready.is_for(action, &target)) {
            Some(ready) => (ready.after, ready.shown),
            None => {
                let topology = Arc::new(Topology::new(&target.mesh));
                (work(&target.mesh, &topology), None)
            }
        };
        let Changed { mesh, object } = changed.map_err(|reason| ActionError::new(tr(reason)))?;
        if object.is_some() {
            target.check_faces()?;
        }
        if let Some(piece) = object {
            divide(ctx, label, &target, mesh, piece);
            return Ok(());
        }
        if is_same_sculpture(&mesh, &target.mesh) && is_same_view(&mesh, &target.mesh) {
            return Err(ActionError::new(tr("Nothing would change")));
        }
        let change = match shown {
            Some(sculpture) => ReplaceSculpture {
                path: target.path,
                sculpture,
            },
            None => target.replace(mesh)?,
        };
        ctx.commands.run(tr(label), change);
        Ok(())
    }
}

/// Changes the mesh of an object, and puts a piece in a copy of this object.
///
/// # Arguments
///
/// * `ctx` - What runs the action.
/// * `label` - What the user reads when they undo it.
/// * `target` - The object.
/// * `rest` - What its mesh becomes, without the other objects that use it.
/// * `piece` - The mesh of the copy.
fn divide(ctx: &mut ActionContext, label: &str, target: &Target, rest: EditMesh, piece: EditMesh) {
    let object = target.object;
    let rest = (rest != *target.mesh).then_some(rest);
    let change = move |steps: &mut Steps| {
        if let Some(rest) = rest {
            let own = steps.own_mesh(object)?;
            steps.replace(&own.path, rest)?;
        }
        let name = steps.world.get::<Name>(object).map(|name| name.0.clone());
        let assets = steps.world.resource::<Assets>();
        let path = free_path(assets.as_deref(), &name.unwrap_or_default(), &[]);
        drop(assets);
        let copy = steps.copy_alone(object)?;
        steps.replace(&path, piece)?;
        steps.run(SetComponent::new(copy, &EditableMesh { path }))?;
        Ok(())
    };
    let objects = vec![object];
    ctx.commands.run(tr(label), InSteps { objects, change });
}

/// Changes a sculpture once. Returns what goes in another object, if something does.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - What is around each element of the mesh.
/// * `edit` - Says what it becomes, see [`read`].
///
/// # Errors
///
/// Fails if nothing can be done, with the reason, to translate.
pub fn edited(
    mesh: &mut EditMesh,
    topology: &Topology,
    edit: impl FnOnce(SculptInput) -> Result<SculptEdit, &'static str>,
) -> Result<Option<EditMesh>, &'static str> {
    let edit = read(mesh, topology, edit)?;
    Ok(apply(mesh, topology, edit))
}

/// Gives what a sculpture is, without a face that the user points at, with a seed, a thickness and a tolerance of 0, and no
/// color.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - What is around each element of the mesh.
/// * `use_it` - What needs it.
pub fn read<T>(mesh: &EditMesh, topology: &Topology, use_it: impl FnOnce(SculptInput) -> T) -> T {
    let hidden = mesh.values::<bool>(Domain::Face, names::HIDDEN);
    let hidden = hidden.map_or_else(|| vec![false; mesh.count(Domain::Face)], <[bool]>::to_vec);
    use_it(SculptInput {
        mesh,
        topology,
        mask: &mask_of(mesh),
        groups: &groups_of(mesh),
        hidden: &hidden,
        face: None,
        seed: 0,
        thickness: 0.0,
        color: Vec4::ZERO,
        tolerance: 0.0,
    })
}

/// Changes a mesh. What is put away keeps its mask. Returns what goes in another object, if something does.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - What is around each element of the mesh.
/// * `edit` - What it becomes.
fn apply(mesh: &mut EditMesh, topology: &Topology, edit: SculptEdit) -> Option<EditMesh> {
    match edit {
        SculptEdit::Mask(mut mask) => {
            if let Some(hidden) = mesh.values::<bool>(Domain::Vertex, names::HIDDEN) {
                let old = mask_of(mesh);
                let hidden = hidden
                    .iter()
                    .zip(&old)
                    .map(|(is_it, old)| is_it.then_some(*old));
                let kept = mask.iter_mut().zip(hidden);
                kept.for_each(|(new, old)| *new = old.unwrap_or(*new));
            }
            store(mesh, Domain::Vertex, names::MASK, mask);
        }
        SculptEdit::Groups(groups) => store(mesh, Domain::Face, names::GROUP, groups),
        SculptEdit::Hidden(hidden) => hide_faces(mesh, topology, &hidden),
        SculptEdit::Mesh(new) => replace(mesh, *new),
        SculptEdit::Split { rest, object } => {
            if let Some(rest) = rest {
                replace(mesh, *rest);
            }
            return Some(*object);
        }
        SculptEdit::Places(places) => mesh.positions_mut().copy_from_slice(&places),
        SculptEdit::Colors(colors) => store(mesh, colors.domain, names::COLOR, colors.values),
    }
    None
}

/// Changes a whole mesh. What only the faces that are put away use is put away too.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `new` - What it becomes.
fn replace(mesh: &mut EditMesh, new: EditMesh) {
    *mesh = new;
    let hidden = mesh.values::<bool>(Domain::Face, names::HIDDEN);
    if let Some(hidden) = hidden.map(<[bool]>::to_vec) {
        hide_faces(mesh, &Topology::new(mesh), &hidden);
    }
}

/// Gives new values to a mesh, and forgets them if none of them counts.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `domain` - What has the values.
/// * `name` - The one of the values.
/// * `values` - The values.
fn store<T: AttributeValue + PartialEq>(
    mesh: &mut EditMesh,
    domain: Domain,
    name: &str,
    values: Vec<T>,
) {
    match values.iter().all(|value| *value == T::default()) {
        true => _ = mesh.remove_values(domain, name),
        false => mesh.values_mut::<T>(domain, name).copy_from_slice(&values),
    }
}
