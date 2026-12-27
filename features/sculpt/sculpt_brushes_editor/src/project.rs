use engine_api::Assets;
use engine_api::ecs::{ChildOf, Entity};
use glam::{Affine3A, Vec3};
use mesh_tools_types::{MeshRays, Ray};
use scene_editor_types::MeshShapes;
use scene_types::{DrawnMeshes, GlobalTransform, Hidden, Mesh, MeshInstance};
use sculpt_editor_types::{GoalScene, OwnSetting, OwnUnit};
use sculpt_types::{GoalInput, SculptGoal};
use std::any::Any;
use std::sync::{Arc, OnceLock};

/// What the user chooses.
pub const OWN: [OwnSetting; 1] = [OwnSetting {
    label: "Direction",
    start: 0.0,
    limits: [0.0, 2.0],
    unit: OwnUnit::Choice(&["Along the view", "Along the brush", "To the closest place"]),
}];

/// Which way the vertices go to the other objects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    /// As the user sees them, or as the brush looks if nobody does.
    View,
    Brush,
    Closest,
}

/// The surfaces of the other objects, in the space of the mesh.
struct Others(Vec<Arc<Surface>>);

/// What says whether a surface is still the same.
#[derive(Clone, Debug, PartialEq)]
struct Version {
    entity: Entity,
    /// The asset of the mesh.
    name: String,
    revision: u64,
    /// See [`MeshShape::pose`](scene_editor_types::MeshShape::pose).
    pose: Option<u64>,
    /// Where the object is, in the space of the mesh that the user sculpts.
    place: Affine3A,
}

/// What is drawn of an object.
struct Surface {
    version: Version,
    places: Vec<Vec3>,
    triangles: Vec<[u32; 3]>,
    /// The box around it.
    limits: [Vec3; 2],
    /// Only sorted once something needs it, as it takes a while.
    rays: OnceLock<MeshRays>,
}

/// Finds the other objects that are visible.
///
/// # Arguments
///
/// * `scene` - Where they are.
///
/// # Errors
///
/// If there are none.
pub fn others(scene: &GoalScene) -> Result<Arc<dyn SculptGoal>, &'static str> {
    let children = |it| scene.world.sources::<ChildOf>(it);
    let hidden = Hidden::spread(&scene.world.query(), children);
    let instances = scene.world.query::<(Entity, &MeshInstance)>();
    let computed = scene.world.query::<(Entity, &DrawnMeshes)>();
    let computed = computed.iter().flat_map(|(entity, meshes)| {
        let meshes = meshes.0.iter();
        meshes.map(move |mesh| (entity, mesh))
    });
    let all = instances.iter().chain(computed);
    let others = all.filter(|(it, _)| *it != scene.object && !hidden.contains(it));
    let last = scene.last.map(|goal| &**goal as &dyn Any);
    let last = last.and_then(|goal| goal.downcast_ref::<Others>());
    let known = last.map_or(&[][..], |others| &others.0);
    let surfaces = others.filter_map(|(it, instance)| surface(scene, known, it, &instance.mesh));
    let surfaces: Vec<_> = surfaces.collect();
    match surfaces.is_empty() {
        true => Err("Another object must be visible"),
        false => Ok(Arc::new(Others(surfaces))),
    }
}

/// Reads what is drawn of an object. `None` if nothing is.
///
/// # Arguments
///
/// * `scene` - Where the object is.
/// * `known` - The surfaces of the last time.
/// * `entity` - The object.
/// * `name` - The asset of its mesh.
fn surface(
    scene: &GoalScene,
    known: &[Arc<Surface>],
    entity: Entity,
    name: &str,
) -> Option<Arc<Surface>> {
    let assets = scene.world.resource::<Assets>()?;
    let (mesh, revision) = assets.get_with_revision::<Mesh>(name)?;
    let to_world = scene.world.get::<GlobalTransform>(entity)?.affine;
    let mut poses = scene.extensions.get::<MeshShapes>();
    let version = Version {
        entity,
        name: name.to_owned(),
        revision,
        pose: poses.find_map(|it| it.call(|it| it.pose(scene.world, entity, name, mesh))?),
        place: scene.to_mesh * to_world,
    };
    if let Some(same) = known.iter().find(|surface| surface.version == version) {
        return Some(same.clone());
    }
    let mut shapes = scene.extensions.get::<MeshShapes>();
    let bent = shapes.find_map(|it| it.call(|it| it.shape(scene.world, entity, name, mesh))?);
    Surface::new(bent.as_ref().unwrap_or(mesh), version).map(Arc::new)
}

impl Surface {
    /// A surface that is not sorted yet. `None` if it is empty.
    ///
    /// # Arguments
    ///
    /// * `mesh` - What it is made of.
    /// * `version` - Where it is, and what says that it is the same.
    fn new(mesh: &Mesh, version: Version) -> Option<Self> {
        let places = mesh.vertices().iter();
        let places = places.map(|it| version.place.transform_point3(it.position.into()));
        let places: Vec<_> = places.collect();
        let corners = places.iter().map(|place| [*place; 2]);
        let limits = corners.reduce(|[low, high], [a, b]| [low.min(a), high.max(b)])?;
        let triangles = mesh.indices().as_chunks().0.to_vec();
        Some(Self {
            version,
            places,
            triangles,
            limits,
            rays: OnceLock::new(),
        })
    }

    /// The same, sorted.
    fn rays(&self) -> &MeshRays {
        self.rays
            .get_or_init(|| MeshRays::of(&self.places, self.triangles.iter().copied()))
    }
}

impl Way {
    /// The one that the user chose.
    ///
    /// # Arguments
    ///
    /// * `own` - What only this brush has.
    fn of(own: [f32; 2]) -> Self {
        match own[0] as u32 {
            0 => Self::View,
            1 => Self::Brush,
            _ => Self::Closest,
        }
    }
}

impl SculptGoal for Others {
    fn place(&self, input: &GoalInput) -> Option<Vec3> {
        let from = input.surface.position(input.vertex);
        let dab = input.dab;
        let direction = match Way::of(dab.own) {
            Way::View if dab.place.view != Vec3::ZERO => dab.place.view,
            Way::View | Way::Brush => dab.normal,
            Way::Closest => return self.closest(from),
        };
        self.along(from, direction)
    }
}

impl Others {
    /// The closest place of all of them. `None` if there is none.
    ///
    /// # Arguments
    ///
    /// * `from` - Where to look from.
    fn closest(&self, from: Vec3) -> Option<Vec3> {
        let mut place = None;
        let mut longest = f32::MAX.sqrt();
        for surface in &self.0 {
            let [low, high] = surface.limits;
            if from.distance(from.clamp(low, high)) > longest {
                continue;
            }
            if let Some(point) = surface.rays().nearest(from, longest) {
                longest = point.place.distance(from);
                place = Some(point.place);
            }
        }
        place
    }

    /// The closest place of all of them in a direction, or in the other one. `None` if there is none.
    ///
    /// # Arguments
    ///
    /// * `origin` - Where to look from.
    /// * `direction` - Where to look, with a length of 1.
    fn along(&self, origin: Vec3, direction: Vec3) -> Option<Vec3> {
        if direction == Vec3::ZERO {
            return None;
        }
        let mut place = None;
        let mut longest = f32::MAX.sqrt();
        for direction in [direction, -direction] {
            let ray = Ray { origin, direction };
            for surface in &self.0 {
                if !ray.crosses(surface.limits, 0.0..longest) {
                    continue;
                }
                if let Some(hit) = surface.rays().hit(origin, direction, 0.0..longest) {
                    longest = hit.distance;
                    place = Some(origin + direction * longest);
                }
            }
        }
        place
    }
}
