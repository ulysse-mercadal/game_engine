use crate::targets::with_mesh;
use crate::{line, provide, shortcut};
use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use edit_mesh_types::{Domain, EditMesh, EditableMesh, names};
use editor_api::egui::{Key, KeyboardShortcut, Modifiers};
use editor_api::ui_kit::tr;
use editor_api::{Action, ActionContext, ActionError, ActionLook, EditorRegistrar};
use engine_api::ecs::{Component, Entity};
use engine_api::{Assets, CommandError, RemoveComponent, SetComponent};
use mesh_tools_types::{Kept, Selection, parts, split};
use modeling_editor_types::{InSteps, MenuAction, OperationMenu, RightClick, Steps, WorkOn, menus};
use modeling_types::free_paths;
use scene_types::Name;
use std::collections::{BTreeMap, BTreeSet};
use vertex_points_types::VertexPoint;

const KEYS: &[KeyboardShortcut] = &[shortcut(Modifiers::NONE, Key::P)];
/// For what is selected in a mesh.
const IN_MESH: OperationMenu =
    OperationMenu::new("object_tools.separate", "Separate into objects", 32)
        .opened_with(KEYS)
        .inside(&menus::MESH)
        .at_right_click(RightClick::new(84));
/// For whole objects.
const OF_OBJECT: OperationMenu =
    OperationMenu::new("object_tools.separate_objects", "Separate into objects", 51)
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
    /// The selected vertices, edges and faces go in a new object. Only for the last object.
    #[default]
    Selection,
    /// The faces of each material go in another one.
    Material,
    /// Each part that no edge links to the others goes in another one.
    LooseParts,
}

/// Divides the mesh of objects in several ones, at the same place and with the same modifiers. An
/// object that shares its mesh gets its own first.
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
        with_mesh(ctx, &self.objects).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        let objects = ctx.objects(&self.objects)?;
        let mut divided = with_mesh(ctx, &self.objects)?;
        if self.by == SeparateBy::Selection {
            divided.drain(..divided.len() - 1);
        }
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
    let mesh = steps.mesh(object)?.mesh;
    let pieces = match by {
        SeparateBy::Selection => by_selection(&mesh)?,
        SeparateBy::Material => by_material(&mesh),
        SeparateBy::LooseParts => by_loose_parts(&mesh),
    };
    let (pieces, vertices): (Vec<_>, Vec<_>) = pieces.into_iter().unzip();
    let mut pieces = pieces.into_iter();
    let Some(first) = pieces.next().filter(|_| pieces.len() > 0) else {
        return Ok(());
    };
    let path = steps.own_mesh(object)?.path;
    steps.replace(&path, first)?;
    let name = steps.world.get::<Name>(object).map(|name| name.0.clone());
    let name = name.unwrap_or_default();
    let assets = steps.world.resource::<Assets>();
    let paths = free_paths(assets.as_deref(), &name, pieces.len());
    drop(assets);
    let mut objects = vec![object];
    for (piece, path) in pieces.zip(paths) {
        let copy = steps.copy_alone(object)?;
        steps.replace(&path, piece)?;
        steps.run(SetComponent::new(copy, &EditableMesh { path }))?;
        objects.push(copy);
    }
    move_points(steps, &objects, &vertices)
}

/// Puts each point of a divided mesh in the object that has all of its vertices now, with their new
/// numbers. A point whose vertices are not together anymore stops following them, and stays where it is.
///
/// # Arguments
///
/// * `steps` - What makes the changes.
/// * `objects` - The objects of the pieces. The first one has the points.
/// * `pieces` - The old numbers of the vertices of each piece, in order.
fn move_points(
    steps: &mut Steps,
    objects: &[Entity],
    pieces: &[Vec<u32>],
) -> Result<(), CommandError> {
    for child in steps.children(objects[0]) {
        let point = steps.world.get::<VertexPoint>(child);
        let Some(old) = point.map(|point| point.vertices.clone()) else {
            continue;
        };
        let numbers = |piece: &Vec<u32>| {
            let numbers = old.iter().map(|vertex| piece.binary_search(vertex).ok());
            let numbers = numbers.map(|number| Some(number? as u32));
            numbers.collect::<Option<Vec<_>>>()
        };
        let mut found = objects.iter().zip(pieces);
        let found = found.find_map(|(object, piece)| Some((*object, numbers(piece)?)));
        let Some((object, vertices)) = found else {
            steps.run(RemoveComponent::new::<VertexPoint>(child))?;
            continue;
        };
        steps.run(SetComponent::new(child, &VertexPoint { vertices }))?;
        if object != objects[0] {
            steps.move_below(child, Some(object))?;
        }
    }
    Ok(())
}

/// A piece of a mesh, with the old numbers of its vertices, in order.
type Piece = (EditMesh, Vec<u32>);

/// The piece with what stays of a mesh, and what it needs.
///
/// # Arguments
///
/// * `mesh` - The whole mesh.
/// * `kept` - What stays.
fn piece(mesh: &EditMesh, kept: Kept) -> Piece {
    let kept = kept.with_needs(mesh);
    let vertices = (0..).zip(&kept.vertices).filter(|(_, keeps)| **keeps);
    (kept.of(mesh), vertices.map(|(vertex, _)| vertex).collect())
}

/// The parts that no edge links to the others.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn by_loose_parts(mesh: &EditMesh) -> Vec<Piece> {
    let parts = parts(mesh);
    let mut vertices = BTreeMap::<u32, Vec<u32>>::new();
    for (vertex, part) in (0..).zip(&parts) {
        vertices.entry(*part).or_default().push(vertex);
    }
    let pieces = split(mesh, &parts).into_iter();
    pieces.zip(vertices.into_values()).collect()
}

/// The mesh without what is selected, then what is selected. What is between both is in both.
///
/// # Arguments
///
/// * `mesh` - The mesh.
///
/// # Errors
///
/// Fails if nothing is selected, or if everything is.
fn by_selection(mesh: &EditMesh) -> Result<Vec<Piece>, CommandError> {
    let selection = Selection::of(mesh);
    if selection.is_empty() {
        return Err(CommandError::new("nothing is selected"));
    }
    if !selection.vertices.contains(&false) && !selection.faces.contains(&false) {
        return Err(CommandError::new("nothing would stay in the object"));
    }
    let others = |list: &[bool]| list.iter().map(|it| !it).collect();
    let rest = Kept {
        vertices: others(&selection.vertices),
        edges: others(&selection.edges),
        faces: others(&selection.faces),
    };
    let chosen = Kept {
        vertices: selection.vertices,
        edges: selection.edges,
        faces: selection.faces,
    };
    let pieces = [rest, chosen].map(|kept| piece(mesh, kept));
    Ok(pieces.into())
}

/// The faces of each material, in the order of the materials. Vertices and edges without a face are
/// with the first ones.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn by_material(mesh: &EditMesh) -> Vec<Piece> {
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
        let kept = Kept {
            vertices,
            edges,
            faces,
        };
        let (mut piece, vertices) = piece(mesh, kept);
        if let Some(name) = mesh.materials().get(*material) {
            piece.set_materials(vec![name.clone()]);
            piece.remove_values(Domain::Face, names::MATERIAL);
        }
        (piece, vertices)
    });
    pieces.collect()
}
