use edit_mesh_types::{Domain, EditMesh, EditableMesh, StoredMesh};
use engine_api::Assets;
use engine_api::ecs::{Entity, Resource};
use glam::{Affine3A, Vec3};
use mesh_tools_types::Selection;
use modeling_editor_types::{Cursor, MeshToolContext, Pivot};
use scene_editor_types::{ObjectBefore, ToolContext};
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
#[derive(Resource, Default)]
#[resource(id = "transform_tools.known")]
pub struct Known {
    now: Vec<KnownMesh>,
    /// Those of the last frame. What is not asked for again is forgotten.
    before: Vec<KnownMesh>,
}

/// What was found in a mesh.
struct KnownMesh {
    mesh: Arc<EditMesh>,
    part: Part,
    around: Option<Around>,
}

/// What to look at in a mesh. The center of a selection depends on the pivot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Whole,
    Selection { pivot: Pivot, selects: Domain },
}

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
        let known = ctx.tool.session.get_or_default::<Known>();
        known.before = std::mem::take(&mut known.now);
        let Some(edited) = &ctx.edited else {
            return Self::of_objects(ctx.tool);
        };
        let pivot = *ctx.tool.session.get_or_default::<Pivot>();
        let cursor = ctx.tool.session.get_or_default::<Cursor>().0;
        let known = ctx.tool.session.get_or_default::<Known>();
        let selects = edited.selects;
        let around = known.find(&edited.mesh, Part::Selection { pivot, selects })?;
        Some(Self {
            center: match pivot {
                Pivot::Cursor => cursor,
                _ => edited.place.transform_point3(around.center),
            },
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
        let tops = ObjectBefore::of_all(ctx.world, ctx.selection.entities());
        let pivot = *ctx.session.get_or_default::<Pivot>();
        let cursor = ctx.session.get_or_default::<Cursor>().0;
        let places = tops.iter().map(ObjectBefore::position);
        let center = pivot.around(places, Some(place.translation.into()), cursor);
        let mut corners = Vec::new();
        for (object, from) in &objects {
            let to_main = place.inverse() * *from;
            let mesh = mesh_of(ctx, *object);
            let known = ctx.session.get_or_default::<Known>();
            let around = mesh.and_then(|mesh| known.find(&mesh, Part::Whole));
            let around = around.map(|around| corners_of(around.bounds)).into_iter();
            corners.extend(
                around
                    .flatten()
                    .map(|corner| to_main.transform_point3(corner)),
            );
        }
        Some(Self {
            center,
            place,
            bounds: bounds(corners.into_iter()).filter(|ends| ends.iter().all(|it| it.is_finite())),
        })
    }
}

impl Known {
    /// What is around a part of a mesh. It is only looked for once.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `part` - What to look at.
    fn find(&mut self, mesh: &Arc<EditMesh>, part: Part) -> Option<Around> {
        let is_it = |known: &KnownMesh| Arc::ptr_eq(&known.mesh, mesh) && known.part == part;
        if let Some(known) = self.now.iter().find(|known| is_it(known)) {
            return known.around;
        }
        let before = self.before.iter().position(is_it);
        let known = match before {
            Some(index) => self.before.swap_remove(index),
            None => KnownMesh {
                mesh: mesh.clone(),
                part,
                around: Around::of(mesh, part),
            },
        };
        let around = known.around;
        self.now.push(known);
        around
    }
}

impl Around {
    /// Looks at a part of a mesh. `None` if there is nothing.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `part` - What to look at.
    fn of(mesh: &EditMesh, part: Part) -> Option<Self> {
        let Part::Selection { pivot, selects } = part else {
            let bounds = bounds(mesh.positions().iter().copied())?;
            let center = bounds[0].midpoint(bounds[1]);
            return Some(Self { center, bounds });
        };
        let selection = Selection::of(mesh);
        let vertices = selection.elements(Domain::Vertex);
        let bounds = bounds(vertices.map(|vertex| mesh.position(vertex)))?;
        let center = pivot.in_mesh(mesh, selects, Vec3::ZERO);
        Some(Self { center, bounds })
    }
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
