use edit_mesh_types::{Domain, EditMesh, EditableMesh, StoredMesh};
use engine_api::Assets;
use engine_api::ecs::{Entity, Resource};
use glam::{Affine3A, Vec3};
use mesh_tools_types::Selection;
use modeling_editor_types::MeshToolContext;
use scene_editor_types::ToolContext;
use scene_types::GlobalTransform;
use std::sync::Arc;

/// What the user works on: the selected vertices, or the selected objects.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Selected {
    /// In the world.
    pub center: Vec3,
    /// Where the object that gives the axes is.
    pub place: Affine3A,
    /// The ends of the box around it, from this object. `None` for objects without a mesh.
    pub bounds: Option<[Vec3; 2]>,
}

/// The box and the center of what is selected in the meshes that were asked for. Going through a large
/// mesh at each frame would be slow.
#[derive(Resource, Clone, Default)]
#[resource(id = "transform_tools.known")]
pub struct Known(Vec<(Arc<EditMesh>, Option<Around>)>);

/// What is around some vertices.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Around {
    center: Vec3,
    bounds: [Vec3; 2],
}

impl Selected {
    /// What the user works on. `None` if nothing is selected.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where the user works.
    pub fn of(ctx: &mut MeshToolContext) -> Option<Self> {
        let Some(edited) = &ctx.edited else {
            return Self::of_objects(ctx.tool);
        };
        let mesh = &edited.mesh;
        let find = || {
            let selection = Selection::of(mesh);
            let vertices = selection.elements(Domain::Vertex);
            let bounds = bounds(vertices.map(|vertex| mesh.position(vertex)))?;
            let center = selection.center(mesh);
            Some(Around { center, bounds })
        };
        let around = known(ctx.tool, mesh, find)?;
        Some(Self {
            center: edited.place.transform_point3(around.center),
            place: edited.place,
            bounds: Some(around.bounds),
        })
    }

    /// The selected objects, with a box along the axes of the last one.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where the user works.
    fn of_objects(ctx: &mut ToolContext) -> Option<Self> {
        let place_of = |object| Some(ctx.world.get::<GlobalTransform>(object)?.affine);
        let place = place_of(ctx.selection.main()?)?;
        let objects = ctx.selection.entities().iter();
        let objects = objects.filter_map(|object| Some((*object, place_of(*object)?)));
        let objects: Vec<(Entity, Affine3A)> = objects.collect();
        let sum: Vec3 = objects
            .iter()
            .map(|(_, it)| Vec3::from(it.translation))
            .sum();
        let mut corners = Vec::new();
        for (object, from) in &objects {
            let to_main = place.inverse() * *from;
            let around = mesh_of(ctx, *object).and_then(|mesh| {
                let positions = || mesh.positions().iter().copied();
                let find = || {
                    let bounds = bounds(positions())?;
                    let center = bounds[0].midpoint(bounds[1]);
                    Some(Around { center, bounds })
                };
                known(ctx, &mesh, find)
            });
            let around = around.map(|around| corners_of(around.bounds)).into_iter();
            corners.extend(
                around
                    .flatten()
                    .map(|corner| to_main.transform_point3(corner)),
            );
        }
        Some(Self {
            center: sum / objects.len() as f32,
            place,
            bounds: bounds(corners.into_iter()).filter(|ends| ends.iter().all(|it| it.is_finite())),
        })
    }
}

/// What is around some vertices of a mesh. It is only looked for once.
///
/// # Arguments
///
/// * `ctx` - What the tool remembers.
/// * `mesh` - The mesh.
/// * `find` - Looks for it.
fn known(
    ctx: &mut ToolContext,
    mesh: &Arc<EditMesh>,
    find: impl FnOnce() -> Option<Around>,
) -> Option<Around> {
    /// Enough for the objects that are selected together.
    const MOST: usize = 64;
    let Known(all) = ctx.session.get_or_default::<Known>();
    if let Some((_, around)) = all.iter().find(|(known, _)| Arc::ptr_eq(known, mesh)) {
        return *around;
    }
    let around = find();
    if all.len() >= MOST {
        all.remove(0);
    }
    all.push((mesh.clone(), around));
    around
}

/// The mesh of an object. `None` if it has none that can be edited.
///
/// # Arguments
///
/// * `ctx` - Where the user works.
/// * `object` - The object.
fn mesh_of(ctx: &ToolContext, object: Entity) -> Option<Arc<EditMesh>> {
    let path = &ctx.world.get::<EditableMesh>(object)?.path;
    let assets = ctx.world.resource::<Assets>()?;
    Some(assets.get::<StoredMesh>(path)?.0.clone())
}

/// The ends of the box around some points. `None` if there is none.
///
/// # Arguments
///
/// * `points` - The points.
fn bounds(points: impl Iterator<Item = Vec3>) -> Option<[Vec3; 2]> {
    let ends = points.map(|point| [point; 2]);
    ends.reduce(|[low, high], [point, _]| [low.min(point), high.max(point)])
}

/// The corners of a box. The bits of the number of each one tell the end that it has on each axis.
///
/// # Arguments
///
/// * `bounds` - The ends of the box.
pub fn corners_of(bounds: [Vec3; 2]) -> [Vec3; 8] {
    std::array::from_fn(|index| {
        let end = |axis: usize| bounds[index >> axis & 1][axis];
        Vec3::new(end(0), end(1), end(2))
    })
}
