use edit_mesh_types::{Domain, EditMesh, EditableMesh, StoredMesh};
use engine_api::Assets;
use engine_api::ecs::{Entity, Resource};
use glam::{Affine3A, Vec3};
use mesh_tools_types::Selection;
use modeling_editor_types::{Cursor, Facing, MeshToolContext, Pivot, chosen_axes};
use scene_editor_types::{ObjectBefore, ToolContext, ToolSettings};
use scene_types::GlobalTransform;
use std::sync::Arc;

/// What the user works on: the selected vertices, or the selected objects.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Selected {
    /// In the world.
    pub center: Vec3,
    /// What gives the local axes.
    pub axes: Affine3A,
    /// Where the main object is. `None` for a mesh.
    pub object: Option<Affine3A>,
}

/// The box around what the user works on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    /// What gives the directions of its sides.
    pub axes: Affine3A,
    /// Whether they are the local axes, instead of those of the world.
    pub is_local: bool,
    /// Its ends, from `axes`.
    pub ends: [Vec3; 2],
}

/// The boxes and the centers of what is selected in the meshes that were asked for. Going through a large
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

/// What to look for in a mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    /// The box around all of it.
    Whole,
    /// The box around the selection, once the mesh is moved like this.
    Box(Affine3A),
    /// The center of the selection, which depends on the pivot, and where it looks.
    Selection { pivot: Pivot, selects: Domain },
}

/// What was found in a part of a mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Around {
    Box([Vec3; 2]),
    Selection { center: Vec3, facing: Facing },
}

impl Selected {
    /// What the user works on. `None` if nothing is selected.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where the user works.
    pub fn of(ctx: &mut MeshToolContext) -> Option<Self> {
        Known::start(ctx.tool);
        let Some(edited) = &ctx.edited else {
            return Self::of_objects(ctx.tool);
        };
        let pivot = *ctx.tool.session.get_or_default::<Pivot>();
        let cursor = ctx.tool.session.get_or_default::<Cursor>().place;
        let known = ctx.tool.session.get_or_default::<Known>();
        let selects = edited.selects;
        let part = Part::Selection { pivot, selects };
        let Around::Selection { center, facing } = known.find(&edited.mesh, part)? else {
            return None;
        };
        let place = &edited.place;
        Some(Self {
            center: match pivot {
                Pivot::Cursor => cursor,
                _ => place.transform_point3(center),
            },
            axes: chosen_axes(ctx.tool, edited.object, place, Some(&|| facing)),
            object: None,
        })
    }

    /// The selected objects.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where the user works.
    fn of_objects(ctx: &mut ToolContext) -> Option<Self> {
        let main = ctx.selection.main()?;
        let place = ctx.world.get::<GlobalTransform>(main)?.affine;
        let tops = ObjectBefore::of_all(ctx.world, ctx.selection.entities());
        let pivot = *ctx.session.get_or_default::<Pivot>();
        let cursor = ctx.session.get_or_default::<Cursor>().place;
        let places = tops.iter().map(ObjectBefore::position);
        Some(Self {
            center: pivot.around(places, Some(place.translation.into()), cursor),
            axes: chosen_axes(ctx, main, &place, None),
            object: Some(place),
        })
    }
}

impl Bounds {
    /// The box around what the user works on, along the axes that they chose. The one of objects is along the
    /// axes of the last one. `None` if nothing is selected, or for objects without a mesh.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where the user works.
    pub fn of(ctx: &mut MeshToolContext) -> Option<Self> {
        Known::start(ctx.tool);
        let Some(edited) = &ctx.edited else {
            return Self::of_objects(ctx.tool);
        };
        let is_local = ctx
            .tool
            .session
            .get_or_default::<ToolSettings>()
            .axes
            .is_local();
        let place = &edited.place;
        let axes = match is_local {
            true => {
                let facing = || Facing::of(&edited.mesh);
                chosen_axes(ctx.tool, edited.object, place, Some(&facing))
            }
            false => Affine3A::IDENTITY,
        };
        let known = ctx.tool.session.get_or_default::<Known>();
        let part = Part::Box(axes.inverse() * *place);
        let Around::Box(ends) = known.find(&edited.mesh, part)? else {
            return None;
        };
        let new = Self {
            axes,
            is_local,
            ends,
        };
        new.checked()
    }

    /// The box around the selected objects.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where the user works.
    fn of_objects(ctx: &mut ToolContext) -> Option<Self> {
        let place_of = |object| Some(ctx.world.get::<GlobalTransform>(object)?.affine);
        let axes = place_of(ctx.selection.main()?)?;
        let objects = ctx.selection.entities().iter();
        let objects = objects.filter_map(|object| Some((*object, place_of(*object)?)));
        let objects: Vec<(Entity, Affine3A)> = objects.collect();
        let mut corners = Vec::new();
        for (object, from) in &objects {
            let to_main = axes.inverse() * *from;
            let mesh = mesh_of(ctx, *object);
            let known = ctx.session.get_or_default::<Known>();
            let around = mesh.and_then(|mesh| known.find(&mesh, Part::Whole));
            if let Some(Around::Box(ends)) = around {
                let around = corners_of(ends).into_iter();
                corners.extend(around.map(|corner| to_main.transform_point3(corner)));
            }
        }
        let new = Self {
            axes,
            is_local: true,
            ends: bounds(corners.into_iter())?,
        };
        new.checked()
    }

    /// The same if it can be shown: an object without a size gives no axes.
    fn checked(self) -> Option<Self> {
        self.ends.iter().all(|it| it.is_finite()).then_some(self)
    }
}

impl Known {
    /// Starts a frame: what is not asked for in it is forgotten.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where the user works.
    fn start(ctx: &mut ToolContext) {
        let known = ctx.session.get_or_default::<Self>();
        known.before = std::mem::take(&mut known.now);
    }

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
        let selected = || {
            let selection = Selection::of(mesh);
            let vertices: Vec<_> = selection.elements(Domain::Vertex).collect();
            vertices.into_iter().map(|vertex| mesh.position(vertex))
        };
        Some(match part {
            Part::Whole => Self::Box(bounds(mesh.positions().iter().copied())?),
            Part::Box(place) => Self::Box(bounds(selected().map(|it| place.transform_point3(it)))?),
            Part::Selection { pivot, selects } => {
                selected().next()?;
                Self::Selection {
                    center: pivot.in_mesh(mesh, selects, Vec3::ZERO),
                    facing: Facing::of(mesh),
                }
            }
        })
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
