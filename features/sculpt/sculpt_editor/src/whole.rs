use crate::sculptor::Sculptor;
use crate::target::Target;
use edit_mesh_types::{AttributeValue, Domain, EditMesh, ReplaceMesh, Topology, names};
use editor_api::ui_kit::tr;
use editor_api::{Action, ActionContext, ActionError, Prepared};
use engine_api::Task;
use engine_api::ecs::Resource;
use sculpt_types::{SculptEdit, SculptInput, groups_of, is_same_sculpture, is_same_view, mask_of};
use std::any::Any;
use std::sync::Arc;

/// Makes the new mesh from the old one, and from what is around each of its elements. Or says why it cannot, with a
/// sentence to translate.
pub type Work = Box<dyn FnOnce(&EditMesh, &Topology) -> Result<EditMesh, &'static str> + Send>;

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
    before: Arc<EditMesh>,
    after: Result<Arc<EditMesh>, &'static str>,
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
                before,
                after: after.map(Arc::new),
            };
            Box::new(move |session| session.insert(ready))
        })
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
        let is_it = |it: &Ready| {
            it.action.downcast_ref() == Some(action) && Arc::ptr_eq(&it.before, &target.mesh)
        };
        let mesh = match ready.filter(is_it) {
            Some(ready) => ready.after,
            None => work(&target.mesh, &Topology::new(&target.mesh)).map(Arc::new),
        };
        let mesh = mesh.map_err(|reason| ActionError::new(tr(reason)))?;
        if is_same_sculpture(&mesh, &target.mesh) && is_same_view(&mesh, &target.mesh) {
            return Err(ActionError::new(tr("Nothing would change")));
        }
        let change = ReplaceMesh {
            path: target.path,
            mesh: Some(mesh),
        };
        ctx.commands.run(tr(label), change);
        Ok(())
    }
}

/// Changes a sculpture once.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - What is around each element of the mesh.
/// * `edit` - Says what it becomes. It is given what the sculpture is, without a face that the user points at and with a
///   seed of 0.
///
/// # Errors
///
/// Fails if nothing can be done, with the reason, to translate.
pub fn edited(
    mesh: &mut EditMesh,
    topology: &Topology,
    edit: impl FnOnce(SculptInput) -> Result<SculptEdit, &'static str>,
) -> Result<(), &'static str> {
    let hidden = mesh.values::<bool>(Domain::Face, names::HIDDEN);
    let hidden = hidden.map_or_else(|| vec![false; mesh.count(Domain::Face)], <[bool]>::to_vec);
    let edit = edit(SculptInput {
        mesh,
        topology,
        mask: &mask_of(mesh),
        groups: &groups_of(mesh),
        hidden: &hidden,
        face: None,
        seed: 0,
    })?;
    apply(mesh, topology, edit);
    Ok(())
}

/// Changes a mesh. What is put away keeps its mask.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - What is around each element of the mesh.
/// * `edit` - What it becomes.
fn apply(mesh: &mut EditMesh, topology: &Topology, edit: SculptEdit) {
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
        SculptEdit::Hidden(hidden) => hide(mesh, topology, &hidden),
        SculptEdit::Mesh(new) => {
            *mesh = *new;
            let hidden = mesh.values::<bool>(Domain::Face, names::HIDDEN);
            if let Some(hidden) = hidden.map(<[bool]>::to_vec) {
                hide(mesh, &Topology::new(mesh), &hidden);
            }
        }
        SculptEdit::Places(places) => mesh.positions_mut().copy_from_slice(&places),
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

/// Puts faces away, with the edges and the vertices that only they use. Those that no face uses stay as they are, unless
/// everything is shown.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - What is around each element of the mesh.
/// * `faces` - Whether each face is put away.
fn hide(mesh: &mut EditMesh, topology: &Topology, faces: &[bool]) {
    if !faces.contains(&true) {
        for domain in [Domain::Vertex, Domain::Edge, Domain::Face] {
            mesh.remove_values(domain, names::HIDDEN);
        }
        return;
    }
    let is_left = |users: &mut dyn Iterator<Item = u32>, is_hidden: bool| {
        let mut users = users.peekable();
        match users.peek() {
            Some(_) => users.all(|face| faces[face as usize]),
            None => is_hidden,
        }
    };
    let edges = mesh.values_mut::<bool>(Domain::Edge, names::HIDDEN);
    for (edge, is_hidden) in (0..).zip(edges) {
        *is_hidden = is_left(&mut topology.edge_faces(edge), *is_hidden);
    }
    let vertices = mesh.values_mut::<bool>(Domain::Vertex, names::HIDDEN);
    for (vertex, is_hidden) in (0..).zip(vertices) {
        *is_hidden = is_left(&mut topology.vertex_faces(vertex), *is_hidden);
    }
    let own = mesh.values_mut::<bool>(Domain::Face, names::HIDDEN);
    own.copy_from_slice(faces);
}
