//! Makes light see a mesh as another shape, such as leaves that are lit like a ball.

use bevy_reflect::Reflect;
use edit_mesh_types::{EditMesh, Topology};
use engine_api::ecs::{Component, Entity};
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use glam::Vec3;
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};

#[derive(Default)]
struct NormalEditPlugin;

export_plugin!(NormalEditPlugin);

impl LogicPlugin for NormalEditPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("normal_edit_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<EditNormals>(registrar);
    }
}

/// Chooses the directions that light sees all over a mesh.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.normal_edit")]
pub struct EditNormals {
    /// The shape that light sees.
    pub shape: SeenShape,
    /// Where the shape is, or what everything looks at. The origin of this object without one.
    pub object: Option<Entity>,
    /// How the new directions go with the others.
    pub mixing: Mixing,
    /// How far to go from the direction before, from 0 to 1.
    pub strength: f32,
    /// The group of vertices whose weights say how much each one changes. All of them change if it is
    /// empty or does not exist.
    pub group: String,
}

/// A shape that light can see.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SeenShape {
    /// A ball around the mesh, as stretched as it is.
    #[default]
    Round,
    /// A flat surface that looks at the object.
    Flat,
}

/// How a direction goes with another one.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mixing {
    #[default]
    Replace,
    Add,
    Subtract,
    Multiply,
}

impl Mixing {
    /// The direction that both make.
    ///
    /// # Arguments
    ///
    /// * `old` - The one before.
    /// * `new` - The one of the modifier.
    fn mix(self, old: Vec3, new: Vec3) -> Vec3 {
        match self {
            Self::Replace => new,
            Self::Add => old + new,
            Self::Subtract => old - new,
            Self::Multiply => old * new,
        }
    }
}

impl Default for EditNormals {
    fn default() -> Self {
        Self {
            shape: SeenShape::default(),
            object: None,
            mixing: Mixing::default(),
            strength: 1.0,
            group: String::new(),
        }
    }
}

impl Modifier for EditNormals {
    fn objects(&self) -> Vec<Entity> {
        self.object.into_iter().collect()
    }

    fn apply(&self, mesh: &EditMesh, places: &Places) -> Result<EditMesh, ModifierError> {
        let place = self.object.and_then(|object| places.get(object));
        let point = place.map(|place| Vec3::from(place.translation));
        if self.shape == SeenShape::Flat && point.is_none() {
            return Err(ModifierError::new("choose the object to look at"));
        }
        let point = point.unwrap_or_default();
        let topology = Topology::new(mesh);
        let weights = mesh.weights();
        let group = weights.group(&self.group);
        let strength = self.strength.clamp(0.0, 1.0);
        let (middle, half) = bounds(mesh);
        let old = mesh.corner_normals(&topology);
        let normals = (0..).zip(old).map(|(corner, old)| {
            let vertex = mesh.corner_vertex(corner);
            let new = match self.shape {
                SeenShape::Round => (mesh.position(vertex) - point) / (half * half),
                SeenShape::Flat => point - middle,
            };
            let new = self
                .mixing
                .mix(old, new.normalize_or(old))
                .normalize_or(old);
            let weight = group.map_or(1.0, |group| weights.value(vertex, group));
            (
                corner,
                Some(old.lerp(new, strength * weight).normalize_or(old)),
            )
        });
        let normals: Vec<_> = normals.collect();
        let mut changed = mesh.clone();
        changed.set_normals(&topology, normals);
        Ok(changed)
    }
}

/// The middle of the box around a mesh, and half of its size. An axis where the mesh is flat gets the
/// largest size, to stay in a ball.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn bounds(mesh: &EditMesh) -> (Vec3, Vec3) {
    let places = mesh.positions().iter().copied();
    let low = places.clone().reduce(Vec3::min).unwrap_or_default();
    let high = places.reduce(Vec3::max).unwrap_or_default();
    let half = (high - low) / 2.0;
    let largest = half.max_element().max(f32::MIN_POSITIVE.sqrt());
    let thick = half.cmpgt(Vec3::splat(largest * 1e-3));
    (
        low.midpoint(high),
        Vec3::select(thick, half, Vec3::splat(largest)),
    )
}
