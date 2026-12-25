use crate::steps::{InSteps, Steps};
use crate::{line, provide, shortcut};
use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use edit_mesh_types::{Domain, EditMesh, EditableMesh, names};
use editor_api::egui::{Key, KeyboardShortcut, Modifiers};
use editor_api::ui_kit::tr;
use editor_api::{Action, ActionContext, ActionError, ActionLook, EditorRegistrar};
use engine_api::ecs::{Component, Entity};
use engine_api::{Assets, CommandError, SetComponent};
use mesh_tools_types::{Kept, Selection, parts};
use modeling_editor_types::{MenuAction, OperationMenu, WorkOn, menus};
use modeling_types::free_path;
use scene_types::Name;
use std::collections::BTreeSet;

const KEYS: &[KeyboardShortcut] = &[shortcut(Modifiers::NONE, Key::P)];
/// For what is selected in a mesh.
const IN_MESH: OperationMenu =
    OperationMenu::new("object_tools.separate", "Separate into objects", 24)
        .opened_with(KEYS)
        .inside(&menus::MESH);
/// For whole objects.
const OF_OBJECT: OperationMenu =
    OperationMenu::new("object_tools.separate_objects", "Separate into objects", 10)
        .opened_with(KEYS)
        .inside(&menus::OBJECT);

/// Adds the tool.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    registrar.action(ActionLook::<Separate>::new("Separate into objects"));
    let separate = |by| Separate {
        by,
        ..Separate::default()
    };
    let of_all = [
        ("By material", SeparateBy::Material),
        ("By loose parts", SeparateBy::LooseParts),
    ];
    let selection = ("What is selected", SeparateBy::Selection);
    let in_mesh = std::iter::once(selection).chain(of_all);
    let in_mesh = in_mesh.map(|(label, by)| {
        let line = MenuAction::new(label, &IN_MESH, separate(by));
        line.only_on(WorkOn::Mesh)
    });
    provide(registrar, in_mesh);
    let of_objects = of_all.map(|(label, by)| line(label, &OF_OBJECT, separate(by)));
    provide(registrar, of_objects);
}

/// What goes in another object.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum SeparateBy {
    /// The selected vertices, edges and faces go in a new object.
    #[default]
    Selection,
    /// The faces of each material go in another one.
    Material,
    /// Each part that no edge links to the others goes in another one.
    LooseParts,
}

/// Divides the mesh of objects in several ones, at the same place and with the same modifiers.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "mesh.separate")]
pub struct Separate {
    /// Those to divide, or the selected ones if there is none.
    pub objects: Vec<Entity>,
    /// What goes in another object.
    pub by: SeparateBy,
}

impl Action for Separate {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        ctx.check_stopped()?;
        ctx.objects(&self.objects).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        let objects = ctx.objects(&self.objects)?;
        let divided = match self.by {
            SeparateBy::Selection => objects[objects.len() - 1..].to_vec(),
            _ => objects.clone(),
        };
        let by = self.by;
        let change = move |steps: &mut Steps| {
            let mut divided = divided.into_iter();
            divided.try_for_each(|object| separate(steps, object, by))
        };
        ctx.commands
            .run(tr("Separate into objects"), InSteps { objects, change });
        Ok(())
    }
}

/// Divides the mesh of an object. The first piece stays in it.
///
/// # Arguments
///
/// * `steps` - What makes the changes.
/// * `object` - The object.
/// * `by` - What goes in another one.
fn separate(steps: &mut Steps, object: Entity, by: SeparateBy) -> Result<(), CommandError> {
    let stored = steps.mesh(object)?;
    let pieces = match by {
        SeparateBy::Selection => by_selection(&stored.mesh)?,
        SeparateBy::Material => by_material(&stored.mesh),
        SeparateBy::LooseParts => by_part(&stored.mesh),
    };
    let mut pieces = pieces.into_iter();
    let Some(first) = pieces.next().filter(|_| pieces.len() > 0) else {
        return Ok(());
    };
    steps.replace(&stored.path, first)?;
    let name = steps.world.get::<Name>(object).map(|name| name.0.clone());
    let name = name.unwrap_or_default();
    for piece in pieces {
        let copy = steps.copy_alone(object)?;
        let path = free_path(steps.world.resource::<Assets>().as_deref(), &name, &[]);
        steps.replace(&path, piece)?;
        steps.run(SetComponent::new(copy, &EditableMesh { path }))?;
    }
    Ok(())
}

/// The mesh without what is selected, then what is selected. What is between both is in both.
///
/// # Arguments
///
/// * `mesh` - The mesh.
///
/// # Errors
///
/// Fails if nothing is selected.
fn by_selection(mesh: &EditMesh) -> Result<Vec<EditMesh>, CommandError> {
    let selection = Selection::of(mesh);
    if selection.is_empty() {
        return Err(CommandError::new("nothing is selected"));
    }
    if !selection.vertices.contains(&false) && !selection.faces.contains(&false) {
        return Ok(vec![mesh.clone()]);
    }
    let others = |list: &[bool]| list.iter().map(|it| !it).collect();
    let rest = needed(
        mesh,
        others(&selection.vertices),
        others(&selection.edges),
        others(&selection.faces),
    );
    let chosen = needed(mesh, selection.vertices, selection.edges, selection.faces);
    Ok(vec![rest.of(mesh), chosen.of(mesh)])
}

/// The faces of each material, in the order of the materials. Vertices and edges without a face are
/// with the first ones.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn by_material(mesh: &EditMesh) -> Vec<EditMesh> {
    let faces = 0..mesh.count(Domain::Face) as u32;
    let materials: Vec<_> = faces.map(|face| mesh.face_material(face)).collect();
    let used: BTreeSet<_> = materials.iter().copied().collect();
    let mut has_face = [Domain::Vertex, Domain::Edge].map(|it| vec![false; mesh.count(it)]);
    for face in mesh.faces() {
        for (vertex, edge) in face.vertices().zip(face.edges()) {
            has_face[0][vertex as usize] = true;
            has_face[1][edge as usize] = true;
        }
    }
    let pieces = used.iter().enumerate().map(|(index, material)| {
        let is_loose = |list: &[bool]| list.iter().map(|it| index == 0 && !it).collect();
        let faces = materials.iter().map(|it| it == material).collect();
        let [vertices, edges] = has_face.each_ref().map(|list| is_loose(list));
        let mut piece = needed(mesh, vertices, edges, faces).of(mesh);
        if let Some(name) = mesh.materials().get(*material) {
            piece.set_materials(vec![name.clone()]);
            piece.remove_values(Domain::Face, names::MATERIAL);
        }
        piece
    });
    pieces.collect()
}

/// Each part that no edge links to the others.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn by_part(mesh: &EditMesh) -> Vec<EditMesh> {
    let parts = parts(mesh);
    let known: BTreeSet<_> = parts.iter().copied().collect();
    let pieces = known.into_iter().map(|part| {
        let is_in = |vertex: u32| parts[vertex as usize] == part;
        let faces = mesh.faces();
        let faces = faces.map(|face| face.vertices().next().is_some_and(is_in));
        let kept = Kept {
            vertices: parts.iter().map(|it| *it == part).collect(),
            edges: mesh.edges().iter().map(|[end, _]| is_in(*end)).collect(),
            faces: faces.collect(),
        };
        kept.of(mesh)
    });
    pieces.collect()
}

/// Some faces, edges and vertices, with what they need.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `vertices` - Whether to have each vertex.
/// * `edges` - Whether to have each edge.
/// * `faces` - Whether to have each face.
fn needed(
    mesh: &EditMesh,
    mut vertices: Vec<bool>,
    mut edges: Vec<bool>,
    faces: Vec<bool>,
) -> Kept {
    for (face, _) in mesh.faces().zip(&faces).filter(|(_, keeps)| **keeps) {
        face.edges().for_each(|edge| edges[edge as usize] = true);
    }
    for (ends, _) in mesh.edges().iter().zip(&edges).filter(|(_, keeps)| **keeps) {
        ends.iter().for_each(|end| vertices[*end as usize] = true);
    }
    Kept {
        vertices,
        edges,
        faces,
    }
}
