//! Bends a mesh with bones, among the other modifiers.

mod blend;

use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use blend::Blend;
use edit_mesh_types::EditMesh;
use engine_api::ecs::{Component, Entity};
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use glam::{Affine3A, Vec3};
use mesh_tools_types::group_weights;
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};

#[derive(Default)]
struct ArmaturePlugin;

export_plugin!(ArmaturePlugin);

impl LogicPlugin for ArmaturePlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("armature_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<Armature>(registrar);
    }
}

/// Bends a mesh with bones, at this place among the modifiers. An object that is attached to its bones
/// does not need it: it would bend twice.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.armature")]
pub struct Armature {
    /// An object with bones below it, or one of them.
    pub skeleton: Option<Entity>,
    /// The bones as they were when the mesh was bound. Empty while it is not. `modifier.bind` fills
    /// it.
    pub bones: Vec<BoundBone>,
    /// What tells which bones a vertex follows.
    pub uses: Uses,
    /// How far around a bone vertices follow it, in the space of the mesh, when groups are
    /// not used.
    pub reach: f32,
    /// Keeps the thickness of what twists or bends a lot.
    pub keeps_volume: bool,
    /// The group of vertices whose weights say how much each one moves. All of them move if it is
    /// empty or does not exist.
    pub group: String,
}

/// A bone that a mesh is bound to.
#[derive(Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Default)]
pub struct BoundBone {
    /// The group of vertices that follow it has the same name.
    pub name: String,
    pub bone: Entity,
    /// Where the bone was in the mesh.
    pub rest: Affine3A,
    /// Where it ended, in the mesh.
    pub ends: Vec<Vec3>,
}

/// What tells which bones a vertex follows.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Uses {
    /// The groups with the names of the bones.
    #[default]
    Groups,
    /// How far the vertex is from each bone.
    Distance,
}

impl Default for Armature {
    fn default() -> Self {
        Self {
            skeleton: None,
            bones: Vec::new(),
            uses: Uses::default(),
            reach: 0.25,
            keeps_volume: false,
            group: String::new(),
        }
    }
}

impl Modifier for Armature {
    fn objects(&self) -> Vec<Entity> {
        self.bones.iter().map(|bone| bone.bone).collect()
    }

    fn apply(&self, mesh: &EditMesh, places: &Places) -> Result<EditMesh, ModifierError> {
        let moves = self.bones.iter().map(|bone| {
            let gone = || ModifierError::new("a bone is not there anymore: bind the mesh again");
            Ok(places.get(bone.bone).ok_or_else(gone)? * bone.rest.inverse())
        });
        let moves = moves.collect::<Result<Vec<_>, ModifierError>>()?;
        if !moves.iter().all(|it| it.is_finite()) {
            return Err(ModifierError::new(
                "a bone was flat when the mesh was bound",
            ));
        }
        let blend = Blend::new(&moves, self.keeps_volume);
        let pulls = self.pulls(mesh);
        let weights = group_weights(mesh, &self.group);
        let mut bent = mesh.clone();
        let vertices = bent.positions_mut().iter_mut().zip(weights).enumerate();
        for (vertex, (position, weight)) in vertices {
            let end = blend.moved(*position, &pulls(vertex, *position));
            *position = position.lerp(end, weight);
        }
        Ok(bent)
    }
}

impl Armature {
    /// Gives how much each bone pulls a vertex, from its number and its place. A bone is a number too,
    /// and those that do not pull are left out.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    fn pulls<'a>(&'a self, mesh: &'a EditMesh) -> impl Fn(usize, Vec3) -> Vec<(usize, f32)> + 'a {
        let weights = mesh.weights();
        let groups = self.bones.iter().map(|bone| weights.group(&bone.name));
        let groups: Vec<_> = groups.collect();
        move |vertex, position| {
            let pull = |bone: usize| match self.uses {
                Uses::Groups => {
                    groups[bone].map_or(0.0, |group| weights.value(vertex as u32, group))
                }
                Uses::Distance => self.bones[bone].pull(position, self.reach),
            };
            let pulls = (0..groups.len()).map(|bone| (bone, pull(bone)));
            pulls.filter(|(_, pull)| *pull > 0.0).collect()
        }
    }
}

impl BoundBone {
    /// How much the bone pulls a place, from 0 to 1.
    ///
    /// # Arguments
    ///
    /// * `place` - The place.
    /// * `reach` - How far the bone reaches.
    fn pull(&self, place: Vec3, reach: f32) -> f32 {
        let start = Vec3::from(self.rest.translation);
        let distances = self.ends.iter().map(|end| {
            let along = *end - start;
            let share = (place - start).dot(along) / along.length_squared().max(f32::MIN_POSITIVE);
            place.distance(start + along * share.clamp(0.0, 1.0))
        });
        let distance = distances.fold(place.distance(start), f32::min);
        (1.0 - distance / reach.max(f32::MIN_POSITIVE))
            .max(0.0)
            .powi(2)
    }
}
