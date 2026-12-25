//! What the user and AIs can do to meshes, apart from the operations and the modifiers of plugins.

use crate::area::{Mode, selected};
use crate::objects::{CopyObjects, can_edit};
use crate::operations::replace;
use crate::state::Modeling;
use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use edit_mesh_types::{Domain, EditMesh, EditableMesh};
use editor_api::ui_kit::tr;
use editor_api::{Action, ActionContext, ActionError, ActionLook, EditorRegistrar, FieldLook};
use engine_api::ecs::{Component, Entity, Value};
use glam::Vec3;
use mesh_tools_types::{Selection, active, pick};
use modeling_editor_types::{AddMesh, ChangeLast, MakeMeshEditable, MeshToChange, Operate, counts};
use modeling_types::{MakeEditable, ModifiedMeshes, OwnMeshes};
use serde_json::json;
use std::sync::Arc;

/// Adds all of them.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    registrar.action(ActionLook::<Operate>::new("Change the mesh"));
    registrar.action(ActionLook::<AddMesh>::new("Add a mesh"));
    registrar.action(ActionLook::<ChangeLast>::new("Change the last operation"));
    registrar.action(ActionLook::<MakeMeshEditable>::new(
        "Make the mesh editable",
    ));
    registrar.action(ActionLook::<ReadMesh>::new("Read a mesh"));
    let angle = FieldLook::new("angle", "Angle").limits(0.0, 180.0);
    registrar.action(ActionLook::<SelectElements>::new("Select in a mesh").field(angle));
    registrar.action(ActionLook::<SetMode>::new("Edit the mesh"));
    registrar.action(ActionLook::<GiveOwnMesh>::new("Give it its own mesh"));
    registrar.action(ActionLook::<CopyMeshes>::new("Duplicate with their meshes"));
}

/// The parts of a mesh.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum Parts {
    /// The points.
    #[default]
    Vertices,
    /// The lines between two vertices.
    Edges,
    /// The surfaces between edges.
    Faces,
}

impl Parts {
    /// The same for the mesh.
    pub fn domain(self) -> Domain {
        match self {
            Self::Vertices => Domain::Vertex,
            Self::Edges => Domain::Edge,
            Self::Faces => Domain::Face,
        }
    }

    /// Those of a mesh.
    ///
    /// # Arguments
    ///
    /// * `domain` - What the mesh calls them.
    pub fn of(domain: Domain) -> Self {
        match domain {
            Domain::Vertex => Self::Vertices,
            Domain::Edge => Self::Edges,
            Domain::Face | Domain::Corner => Self::Faces,
        }
    }
}

/// Tells how a mesh is made, and changes nothing: how many vertices, edges and faces it has, how many
/// are selected, its bounds, its materials and its modifiers. It also describes the vertices, the
/// edges or the faces that are asked for, with their numbers. Places are those of the mesh, not of
/// the world.
#[derive(Component, Reflect, Clone, Debug)]
#[component(id = "mesh.read")]
pub struct ReadMesh {
    /// What has the mesh, or the last selected object.
    pub object: Option<Entity>,
    /// What to describe one by one.
    pub parts: Parts,
    /// The numbers of those to describe, or the selected ones if none is given.
    pub elements: Option<Vec<u32>>,
    /// Describes at most this many of them. 0 for only the whole mesh.
    pub limit: u32,
}

impl Default for ReadMesh {
    fn default() -> Self {
        Self {
            object: None,
            parts: Parts::Faces,
            elements: None,
            limit: 50,
        }
    }
}

impl Action for ReadMesh {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        MeshToChange::read(ctx, self.object).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let target = MeshToChange::read(ctx, self.object)?;
        let mesh = &*target.mesh;
        let domain = self.parts.domain();
        let elements = match self.elements {
            Some(elements) => elements,
            None => Selection::of(mesh).elements(domain).collect(),
        };
        check_elements(mesh, domain, &elements)?;
        let shown = elements.iter().take(self.limit as usize);
        let shown = shown.map(|element| describe(mesh, self.parts, *element));
        let mut answer = counts(mesh);
        answer["version"] = target.version().into();
        answer["bounds"] = bounds(mesh.positions().iter().copied());
        answer["materials"] = json!(mesh.materials());
        answer["modifiers"] = modifiers(ctx, target.object);
        answer["elements"] = shown.collect::<Vec<_>>().into();
        let left_out = elements.len().saturating_sub(self.limit as usize);
        if left_out > 0 {
            answer["left_out"] = left_out.into();
        }
        ctx.answer = answer;
        Ok(())
    }
}

/// The modifiers of an object, in the order that they are applied.
///
/// # Arguments
///
/// * `ctx` - What runs the action.
/// * `object` - The one with the modifiers.
fn modifiers(ctx: &ActionContext, object: Entity) -> Value {
    let meshes = ctx.world.resource::<ModifiedMeshes>();
    let modified = meshes.as_ref().and_then(|meshes| meshes.0.get(&object));
    let known = crate::modifiers_panel::modifiers(ctx.world, ctx.extensions, object);
    let modifiers = known.iter().map(|modifier| {
        let error = modified.and_then(|modified| modified.errors.get(&modifier.entity));
        let kind = modifier.look.component;
        json!({
            "modifier": modifier.entity,
            "kind": kind,
            "is_enabled": ctx.world.is_enabled(modifier.entity, kind),
            "error": error,
        })
    });
    modifiers.collect()
}

/// What there is to know of a part of a mesh.
///
/// # Arguments
///
/// * `mesh` - Where it is.
/// * `parts` - What it is.
/// * `element` - Its number.
fn describe(mesh: &EditMesh, parts: Parts, element: u32) -> Value {
    match parts {
        Parts::Vertices => json!({ "number": element, "place": mesh.position(element) }),
        Parts::Edges => json!({ "number": element, "vertices": mesh.edges()[element as usize] }),
        Parts::Faces => {
            let vertices: Vec<_> = mesh.face(element).vertices().collect();
            json!({
                "number": element,
                "center": middle(mesh, Domain::Face, element),
                "normal": mesh.face_normal(element),
                "material": mesh.face_material(element),
                "vertices": vertices,
            })
        }
    }
}

/// The smallest box around points.
///
/// # Arguments
///
/// * `places` - The points.
fn bounds(places: impl Iterator<Item = Vec3>) -> Value {
    let around = places.map(|place| (place, place));
    let around = around.reduce(|(low, high), (place, _)| (low.min(place), high.max(place)));
    around.map_or(
        Value::Null,
        |(low, high)| json!({ "low": low, "high": high }),
    )
}

/// The vertices of a part of a mesh.
///
/// # Arguments
///
/// * `mesh` - Where it is.
/// * `domain` - What it is.
/// * `element` - Its number.
fn vertices(mesh: &EditMesh, domain: Domain, element: u32) -> Vec<u32> {
    match domain {
        Domain::Vertex => vec![element],
        Domain::Edge => mesh.edges()[element as usize].to_vec(),
        Domain::Face | Domain::Corner => mesh.face(element).vertices().collect(),
    }
}

/// The middle of a part of a mesh.
///
/// # Arguments
///
/// * `mesh` - Where it is.
/// * `domain` - What it is.
/// * `element` - Its number.
fn middle(mesh: &EditMesh, domain: Domain, element: u32) -> Vec3 {
    let vertices = vertices(mesh, domain, element);
    let sum: Vec3 = vertices.iter().map(|vertex| mesh.position(*vertex)).sum();
    sum / vertices.len().max(1) as f32
}

/// Refuses numbers that a mesh does not have.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `domain` - What the numbers are for.
/// * `elements` - The numbers.
fn check_elements(mesh: &EditMesh, domain: Domain, elements: &[u32]) -> Result<(), ActionError> {
    let count = mesh.count(domain);
    match elements.iter().all(|element| (*element as usize) < count) {
        true => Ok(()),
        false => Err(ActionError::new(tr("The mesh does not have this element"))),
    }
}

/// Selects vertices, edges or faces of a mesh, for the operations that come next. They are chosen by
/// their numbers, by where they are, by where they face, or with all of these at once. The answer
/// tells how many are selected. The last number that is given is the active element, which operations
/// such as `mesh.select_path` start from. There are also operations that select, such as `mesh.select_linked`.
#[derive(Component, Reflect, Clone, Debug)]
#[component(id = "mesh.select")]
pub struct SelectElements {
    /// What has the mesh, or the last selected object.
    pub object: Option<Entity>,
    /// What to select.
    pub parts: Parts,
    /// The numbers of the elements, as `mesh.read` gives them, or every one if none is given. An
    /// empty list is for nothing.
    pub elements: Option<Vec<u32>>,
    /// Only those that are whole inside of this box.
    pub inside: Option<Zone>,
    /// Only the faces that look this way, up to the angle.
    pub facing: Option<Vec3>,
    /// How far from this direction they can look, in degrees.
    pub angle: f32,
    /// What to do with what was selected before.
    pub mode: Mode,
    /// The version that `mesh.read` gave with the numbers: nothing is done if they are not those of
    /// the same elements anymore.
    pub version: Option<String>,
}

/// A box along the axes of a mesh.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq)]
#[reflect(Default)]
pub struct Zone {
    /// The corner with the smallest numbers, in the space of the mesh.
    pub low: Vec3,
    /// The corner with the largest numbers.
    pub high: Vec3,
}

impl Default for SelectElements {
    fn default() -> Self {
        Self {
            object: None,
            parts: Parts::Vertices,
            elements: None,
            inside: None,
            facing: None,
            angle: 30.0,
            mode: Mode::Replace,
            version: None,
        }
    }
}

impl Action for SelectElements {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        if self.facing.is_some() && self.parts != Parts::Faces {
            return Err(ActionError::new(tr("Only faces look somewhere")));
        }
        MeshToChange::of(ctx, self.object).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let target = MeshToChange::of(ctx, self.object)?;
        target.check_version(self.version.as_deref())?;
        let mesh = &target.mesh;
        let domain = self.parts.domain();
        let is_picked = self.elements.is_some() && self.mode != Mode::Remove;
        let mut found = match self.elements {
            Some(elements) => elements,
            None => (0..mesh.count(domain) as u32).collect(),
        };
        check_elements(mesh, domain, &found)?;
        if let Some(Zone { low, high }) = self.inside {
            let is_inside = |vertex: u32| {
                let place = mesh.position(vertex);
                place.cmpge(low).all() && place.cmple(high).all()
            };
            let vertices = |element: &u32| vertices(mesh, domain, *element).into_iter();
            found.retain(|element| vertices(element).all(is_inside));
        }
        if let Some(direction) = self.facing {
            let no_direction = || ActionError::new(tr("The direction has no length"));
            let direction = direction.try_normalize().ok_or_else(no_direction)?;
            let limit = self.angle.to_radians().cos() - 1e-4;
            found.retain(|face| mesh.face_normal(*face).dot(direction) >= limit);
        }
        let selection = selected(mesh, domain, &found, self.mode);
        let is_new = selection.is_some();
        let mut new = EditMesh::clone(mesh);
        let selection = selection.unwrap_or_else(|| Selection::of(mesh));
        selection.write(&mut new);
        if is_picked {
            found.retain(|element| selection.list(domain)[*element as usize]);
            pick(&mut new, domain, &found);
        }
        if is_new || active(&new, domain) != active(mesh, domain) {
            let change = replace(&target.path, Arc::new(new.clone()));
            ctx.commands.run(tr("Select"), change);
        }
        ctx.answer = counts(&new);
        Ok(())
    }
}

/// Chooses what the user works on in the modeling workspace: whole objects, or the vertices, the edges
/// or the faces of the last selected one. The other actions on meshes do not need it.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "mesh.set_mode")]
pub struct SetMode {
    /// The object whose mesh to edit, or the last selected one.
    pub object: Option<Entity>,
    /// Whether to edit the mesh instead of the objects, or none to keep this. A mesh of a file
    /// becomes one that can be edited.
    pub is_editing: Option<bool>,
    /// What the clicks in the view select, or none to keep it. What is selected already stays, as far
    /// as it can.
    pub parts: Option<Parts>,
    /// Whether what is behind the mesh can be seen and selected, or none to keep this.
    pub sees_through: Option<bool>,
}

impl Action for SetMode {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        let state = ctx.session.get::<Modeling>();
        if state.is_some_and(Modeling::is_busy) {
            return Err(ActionError::new(tr("End what you started first")));
        }
        if self.is_editing != Some(true) {
            return Ok(());
        }
        ctx.check_stopped()?;
        match can_edit(ctx.world, ctx.object(self.object)?) {
            true => Ok(()),
            false => Err(ActionError::new(tr("The object has no mesh"))),
        }
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        if self.is_editing == Some(true) {
            let object = ctx.object(self.object)?;
            if ctx.selection.main() != Some(object) {
                ctx.selection.select(object);
            }
            if ctx.world.get::<EditableMesh>(object).is_none() {
                let label = tr("Make the mesh editable");
                ctx.commands.run(label, MakeEditable(object));
            }
        }
        let main = ctx.selection.main();
        let state = ctx.session.get_or_default::<Modeling>();
        state.is_editing = self.is_editing.unwrap_or(state.is_editing);
        state.sees_through = self.sees_through.unwrap_or(state.sees_through);
        let Some(parts) = self.parts else {
            return Ok(());
        };
        state.selects = parts.domain();
        let Some(edited) = state.edited(ctx.world, main) else {
            return Ok(());
        };
        let (domain, old) = (parts.domain(), Selection::of(&edited.mesh));
        let list = old.list(domain);
        let new = Selection::of_elements(&edited.mesh, domain, |it| list[it as usize]);
        if new != old && ctx.check_stopped().is_ok() {
            let mut mesh = EditMesh::clone(&edited.mesh);
            new.write(&mut mesh);
            let change = replace(&edited.path, Arc::new(mesh));
            ctx.commands.run(tr("Select"), change);
        }
        Ok(())
    }
}

/// Gives objects a copy of their mesh, so that changing it does not change the other objects that have
/// the same.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "mesh.make_own")]
pub struct GiveOwnMesh {
    /// Those to change, or the selected ones if there is none.
    pub objects: Vec<Entity>,
}

impl Action for GiveOwnMesh {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        ctx.check_stopped()?;
        ctx.objects(&self.objects).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let objects = ctx.objects(&self.objects)?;
        let label = tr("Give it its own mesh");
        ctx.commands.run(label, OwnMeshes(objects));
        Ok(())
    }
}

/// Copies objects, with everything below them. Each copy gets its own mesh, unlike with
/// `scene.duplicate`: changing it does not change the first one.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "mesh.duplicate_objects")]
pub struct CopyMeshes {
    /// Those to copy, or the selected ones if there is none.
    pub objects: Vec<Entity>,
}

impl Action for CopyMeshes {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        ctx.check_stopped()?;
        ctx.objects(&self.objects).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let objects = ctx.objects(&self.objects)?;
        ctx.commands.run(tr("Duplicate"), CopyObjects(objects));
        Ok(())
    }
}
