use crate::digest::digest;
use engine_api::ecs::Component;
use import_types::{GivenComponent, ImportedComponent, ImportedLight, ImportedNode};
use light_types::{DirectionalLight, PointLight};
use scene_types::{Camera, MeshInstance, Name, Transform};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;

/// What the entities of a model are made from.
pub struct Content {
    /// Parents come before their children.
    pub objects: Vec<Object>,
    pub digest: u64,
}

/// An entity to create.
#[derive(Debug, Default)]
pub struct Object {
    /// Position in the list of objects.
    pub parent: Option<usize>,
    /// See [`import_types::ModelPart`].
    pub key: String,
    pub given: Vec<GivenComponent>,
    pub name: Name,
    pub transform: Transform,
    pub mesh: Option<MeshInstance>,
    pub camera: Option<Camera>,
    pub point_light: Option<PointLight>,
    pub sun: Option<DirectionalLight>,
    /// What the plugin that read the file adds.
    pub others: Vec<ImportedComponent>,
}

impl Content {
    /// Turns the nodes of a file into objects. The parent of a node must come before
    /// it: any other one is a mistake of the importer, and the node then goes in the
    /// model itself.
    ///
    /// # Arguments
    ///
    /// * `nodes` - The nodes.
    pub fn new(nodes: &[ImportedNode]) -> Self {
        let mut list = List::default();
        let mut positions = Vec::with_capacity(nodes.len());
        for node in nodes {
            let parent = node.parent.and_then(|parent| positions.get(parent));
            positions.push(list.add_node(node, parent.copied()));
        }
        let objects = list.objects;
        let parts = objects.iter().map(|object| (&object.key, &object.given));
        let parts: Vec<_> = parts.collect();
        let digest = digest(&parts);
        Self { objects, digest }
    }
}

#[derive(Default)]
struct List {
    objects: Vec<Object>,
    keys: BTreeSet<String>,
    /// How many keys were tried for each name.
    tries: BTreeMap<String, usize>,
}

impl List {
    /// Adds a node. Returns the position of its object.
    ///
    /// # Arguments
    ///
    /// * `node` - The node.
    /// * `parent` - Position of the object of its parent.
    fn add_node(&mut self, node: &ImportedNode, parent: Option<usize>) -> usize {
        let (point_light, sun) = match node.light.clone() {
            Some(ImportedLight::Point(light)) => (Some(light), None),
            Some(ImportedLight::Directional(light)) => (None, Some(light)),
            None => (None, None),
        };
        let mut others = node.components.clone();
        let (mesh, parts) = match node.meshes.as_slice() {
            [mesh] => {
                others.extend(node.mesh_components.iter().cloned());
                (Some(mesh.clone()), [].as_slice())
            }
            meshes => (None, meshes),
        };
        let position = self.add(Object {
            parent,
            name: Name(node.name.clone()),
            transform: node.transform,
            mesh,
            camera: node.camera.clone(),
            point_light,
            sun,
            others,
            ..Object::default()
        });
        self.add_parts(position, parts, &node.mesh_components);
        position
    }

    /// An entity only draws one mesh, so the others go in children.
    ///
    /// # Arguments
    ///
    /// * `parent` - Position of the object that has these meshes.
    /// * `meshes` - The meshes.
    /// * `others` - What each of them also gets.
    fn add_parts(&mut self, parent: usize, meshes: &[MeshInstance], others: &[ImportedComponent]) {
        for (index, mesh) in meshes.iter().enumerate() {
            self.add(Object {
                parent: Some(parent),
                name: Name(format!("Part {}", index + 1)),
                mesh: Some(mesh.clone()),
                others: others.to_vec(),
                ..Object::default()
            });
        }
    }

    /// Adds an object. Returns its position.
    ///
    /// # Arguments
    ///
    /// * `object` - The object.
    fn add(&mut self, mut object: Object) -> usize {
        object.key = self.create_key(&object);
        object.given = object.given();
        self.objects.push(object);
        self.objects.len() - 1
    }

    /// What tells an object from the others, from one version of the file to the next.
    /// Several objects can have the same name in the same parent.
    ///
    /// # Arguments
    ///
    /// * `object` - The object.
    fn create_key(&mut self, object: &Object) -> String {
        let name = &object.name.0;
        let base = match object.parent {
            Some(parent) => format!("{}/{name}", self.objects[parent].key),
            None => name.clone(),
        };
        let tries = self.tries.entry(base.clone()).or_default();
        loop {
            *tries += 1;
            let key = match *tries {
                1 => base.clone(),
                number => format!("{base}#{number}"),
            };
            if self.keys.insert(key.clone()) {
                return key;
            }
        }
    }
}

impl Object {
    fn given(&self) -> Vec<GivenComponent> {
        let given = [
            Some(give(&self.name)),
            Some(give(&self.transform)),
            self.mesh.as_ref().map(give),
            self.camera.as_ref().map(give),
            self.point_light.as_ref().map(give),
            self.sun.as_ref().map(give),
        ];
        let others = self.others.iter().map(give_other);
        given.into_iter().flatten().chain(others).collect()
    }
}

/// What the file gives for a component that only the importer knows.
///
/// # Arguments
///
/// * `component` - The component.
pub fn give_other(component: &ImportedComponent) -> GivenComponent {
    GivenComponent {
        id: component.id().to_owned(),
        digest: digest(&component.reflect()),
    }
}

/// What the file gives for a component.
///
/// # Arguments
///
/// * `component` - The component.
pub fn give<C: Component + Debug>(component: &C) -> GivenComponent {
    GivenComponent {
        id: C::ID.to_owned(),
        digest: digest(component),
    }
}
