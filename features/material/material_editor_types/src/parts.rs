use edit_mesh_types::{EditMesh, EditableMesh, ReplaceMesh, StoredMesh};
use editor_api::WorldView;
use engine_api::ecs::{Entity, Resource};
use engine_api::{Assets, Command, SetComponent};
use scene_types::{DrawnMeshes, MeshInstance};
use std::collections::BTreeMap;
use std::sync::Arc;

/// A place where the name of a material is written: on an object, or in the mesh that it
/// shares with others.
#[derive(Clone, Debug)]
pub struct MaterialPart {
    owner: Owner,
    /// Empty if there is none yet.
    pub material: String,
}

#[derive(Clone, Debug)]
enum Owner {
    Object(Entity, MeshInstance),
    Mesh {
        path: String,
        mesh: Arc<EditMesh>,
        /// Which of its materials it is.
        index: usize,
    },
}

/// Which part of the selected object the user works on. It is in the session.
#[derive(Resource, Default)]
#[resource(id = "material.chosen_part")]
pub struct ChosenPart {
    object: Option<Entity>,
    index: usize,
}

impl ChosenPart {
    /// Remembers which part of an object the user works on.
    ///
    /// # Arguments
    ///
    /// * `object` - What has the material.
    /// * `index` - The position of the part.
    pub fn choose(&mut self, object: Entity, index: usize) {
        self.object = Some(object);
        self.index = index;
    }

    /// Which part of an object the user works on: the first one until they choose.
    ///
    /// # Arguments
    ///
    /// * `object` - What has the material.
    /// * `count` - How many parts the object has.
    pub fn of(&self, object: Entity, count: usize) -> usize {
        let is_known = self.object == Some(object) && self.index < count;
        if is_known { self.index } else { 0 }
    }
}

impl MaterialPart {
    /// The mesh that has it, if it can be edited, and which of its materials it is.
    pub fn mesh(&self) -> Option<(&str, &Arc<EditMesh>, usize)> {
        match &self.owner {
            Owner::Object(..) => None,
            Owner::Mesh { path, mesh, index } => Some((path, mesh, *index)),
        }
    }
}

/// The parts of an object that can have a material of their own.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `object` - What has the material.
pub fn parts_of(world: WorldView, object: Entity) -> Vec<MaterialPart> {
    let instance = world.get::<MeshInstance>(object);
    let mut parts: Vec<_> = instance
        .map(|instance| of_object(object, &instance))
        .into_iter()
        .collect();
    let mesh = world.get::<EditableMesh>(object);
    parts.extend(mesh.into_iter().flat_map(|mesh| of_mesh(world, &mesh.path)));
    parts
}

/// What to show to choose one of them: two may have the same material, or none.
///
/// # Arguments
///
/// * `parts` - Those of an object.
pub fn part_names(parts: &[MaterialPart]) -> Vec<String> {
    let names = parts.iter().zip(1..).map(|(part, number)| {
        let name = part.material.rsplit(['/', '#']).next().unwrap_or_default();
        let name = name.rsplit_once('.').map_or(name, |(start, _)| start);
        format!("{number}. {name}").trim_end().to_owned()
    });
    names.collect()
}

/// The parts of all the objects that have a material.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `material` - The path of the material.
pub fn parts_with(world: WorldView, material: &str) -> Vec<MaterialPart> {
    let objects = world.query::<(Entity, &MeshInstance)>();
    let objects = objects
        .iter()
        .map(|(object, instance)| of_object(object, instance));
    let meshes = world.query::<&EditableMesh>();
    let mut paths: Vec<_> = meshes.iter().map(|mesh| mesh.path.as_str()).collect();
    paths.sort_unstable();
    paths.dedup();
    let meshes = paths.into_iter().flat_map(|path| of_mesh(world, path));
    let parts = objects.chain(meshes);
    parts.filter(|part| part.material == material).collect()
}

/// Gives a material to these parts. Each mesh is replaced once, whatever the number of its parts.
///
/// # Arguments
///
/// * `parts` - What gets the material.
/// * `material` - The path of the material.
pub fn assign(parts: &[MaterialPart], material: &str) -> Vec<Box<dyn Command>> {
    let mut changes: Vec<Box<dyn Command>> = Vec::new();
    let mut meshes = BTreeMap::new();
    for part in parts {
        match &part.owner {
            Owner::Object(object, instance) => {
                let instance = MeshInstance {
                    material: material.to_owned(),
                    ..instance.clone()
                };
                changes.push(Box::new(SetComponent::new(*object, &instance)));
            }
            Owner::Mesh { path, mesh, index } => {
                let new = meshes
                    .entry(path.as_str())
                    .or_insert_with(|| EditMesh::clone(mesh));
                let mut materials = new.materials().to_vec();
                materials.resize(materials.len().max(index + 1), String::new());
                material.clone_into(&mut materials[*index]);
                new.set_materials(materials);
            }
        }
    }
    let meshes = meshes.into_iter();
    changes.extend(
        meshes.map(|(path, mesh)| -> Box<dyn Command> { Box::new(ReplaceMesh::new(path, mesh)) }),
    );
    changes
}

/// What draws an object: its meshes, with their materials.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `object` - What is drawn.
pub fn drawn(world: WorldView, object: Entity) -> Vec<MeshInstance> {
    let own = world.get::<MeshInstance>(object);
    let computed = world.get::<DrawnMeshes>(object);
    let own = own.map(|it| it.clone()).into_iter();
    own.chain(computed.into_iter().flat_map(|it| it.0.clone()))
        .collect()
}

/// The part of an object whose mesh cannot be edited.
///
/// # Arguments
///
/// * `object` - What has the material.
/// * `instance` - Its mesh and its material.
fn of_object(object: Entity, instance: &MeshInstance) -> MaterialPart {
    MaterialPart {
        owner: Owner::Object(object, instance.clone()),
        material: instance.material.clone(),
    }
}

/// The parts of a mesh that can be edited. There are none until it is read. Without any material,
/// there is a place for the first one.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `path` - The file, from the folder of the project.
fn of_mesh(world: WorldView, path: &str) -> Vec<MaterialPart> {
    let assets = world.resource::<Assets>();
    let mesh = assets.and_then(|assets| Some(assets.get::<StoredMesh>(path)?.0.clone()));
    let Some(mesh) = mesh else {
        return Vec::new();
    };
    let count = mesh.materials().len().max(1);
    let parts = (0..count).map(|index| MaterialPart {
        material: mesh.materials().get(index).cloned().unwrap_or_default(),
        owner: Owner::Mesh {
            path: path.to_owned(),
            mesh: mesh.clone(),
            index,
        },
    });
    parts.collect()
}
