//! Changes the weights of a group of vertices from how far an object is.

use bevy_reflect::Reflect;
use edit_mesh_types::EditMesh;
use engine_api::ecs::{Component, Entity};
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use glam::Vec3;
use mesh_tools_types::{Fade, MeshRays, Nearest, group_weights, in_parallel};
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};

#[derive(Default)]
struct WeightProximityPlugin;

export_plugin!(WeightProximityPlugin);

impl LogicPlugin for WeightProximityPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("weight_proximity_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<WeightProximity>(registrar);
    }
}

/// Changes the weights of a group of vertices from how far another object is, for the modifiers that come
/// after.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.weight_proximity")]
pub struct WeightProximity {
    /// The group to change. Vertices that are not in it stay out.
    pub group: String,
    /// The other object. Nothing changes without one.
    pub object: Option<Entity>,
    /// What to measure the distance to.
    pub measures: Measure,
    /// The distance where the weight is 0, in the space of the mesh.
    pub lowest: f32,
    /// The distance where the weight is 1. If it is shorter than `lowest`, weights are higher near the
    /// object.
    pub highest: f32,
    /// How the weights go from 0 to 1.
    pub fade: Fade,
    /// Makes the high weights low, and the low ones high.
    pub is_inverted: bool,
    /// How far weights go to their new value, from 0 to 1.
    pub strength: f32,
    /// Another group, whose weights say how much each vertex changes. All of them change if it is empty or
    /// does not exist.
    pub mask: String,
}

/// What is near or far.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Measure {
    /// The center of the object.
    #[default]
    Object,
    /// The closest vertex of its mesh.
    Vertices,
    /// The closest place of its edges.
    Edges,
    /// The closest place of its faces.
    Surface,
}

impl Default for WeightProximity {
    fn default() -> Self {
        Self {
            group: String::new(),
            object: None,
            measures: Measure::default(),
            lowest: 0.0,
            highest: 1.0,
            fade: Fade::Linear,
            is_inverted: false,
            strength: 1.0,
            mask: String::new(),
        }
    }
}

/// Longer than any mesh, but not too long to be multiplied by itself.
const FAR: f32 = 1e18;

impl Modifier for WeightProximity {
    fn objects(&self) -> Vec<Entity> {
        self.object.into_iter().collect()
    }

    fn meshes(&self) -> Vec<Entity> {
        match self.measures {
            Measure::Object => Vec::new(),
            _ => self.objects(),
        }
    }

    fn apply(&self, mesh: &EditMesh, places: &Places) -> Result<EditMesh, ModifierError> {
        let weights = mesh.weights();
        let Some((group, object)) = weights.group(&self.group).zip(self.object) else {
            return Ok(mesh.clone());
        };
        let distances = self.distances(mesh, object, places)?;
        let amounts = group_weights(mesh, &self.mask).into_iter().zip(distances);
        let values = (0..).zip(amounts).map(|(vertex, (amount, distance))| {
            let old = weights.find(vertex, group)?;
            let new = self.weight(distance);
            Some((old + (new - old) * amount * self.strength).clamp(0.0, 1.0))
        });
        let weights = weights.with_group(&self.group, values);
        let mut changed = mesh.clone();
        changed
            .set_weights(weights)
            .map_err(|error| ModifierError::new(error.to_string()))?;
        Ok(changed)
    }
}

impl WeightProximity {
    /// How far each vertex is from the object.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `object` - The object.
    /// * `places` - Where it is, with its mesh.
    ///
    /// # Errors
    ///
    /// Fails if a mesh is needed and the object has none.
    fn distances(
        &self,
        mesh: &EditMesh,
        object: Entity,
        places: &Places,
    ) -> Result<Vec<f32>, ModifierError> {
        let vertices = mesh.positions();
        if self.measures == Measure::Object {
            let gone = || ModifierError::new("the other object is gone");
            let center = Vec3::from(places.get(object).ok_or_else(gone)?.translation);
            return Ok(vertices
                .iter()
                .map(|place| place.distance(center))
                .collect());
        }
        let (other, place) = places.followed(object)?;
        let other = other.placed(place);
        let lines = match self.measures {
            Measure::Edges => MeshRays::edges(&other),
            Measure::Surface => MeshRays::whole(&other),
            Measure::Object | Measure::Vertices => {
                let points = other.positions().iter().copied().zip(0..);
                let points = Nearest::new(points.collect());
                let distance = |vertex: usize| points.distance(vertices[vertex], FAR);
                return Ok(in_parallel(vertices.len(), distance));
            }
        };
        let distance = |vertex: usize| {
            let nearest = lines.nearest(vertices[vertex], FAR);
            nearest.map_or(FAR, |point| point.place.distance(vertices[vertex]))
        };
        Ok(in_parallel(vertices.len(), distance))
    }

    /// The weight of a vertex, from 0 to 1.
    ///
    /// # Arguments
    ///
    /// * `distance` - How far it is from the object.
    fn weight(&self, distance: f32) -> f32 {
        let range = self.highest - self.lowest;
        let share = match range == 0.0 {
            true => f32::from(u8::from(distance > self.lowest)),
            false => ((distance - self.lowest) / range).clamp(0.0, 1.0),
        };
        let weight = self.fade.at(1.0 - share, 1.0);
        if self.is_inverted {
            1.0 - weight
        } else {
            weight
        }
    }
}
