//! Keeps what is drawn from one frame to the next, since most objects do not move.

use engine_api::ecs::{Added, Changed, ChildOf, Component, Entity, Moment, Resource, World};
use glam::Affine3A;
use render_api::ExtractContext;
use scene_render_types::{GpuMesh, InstanceData, Sphere, visible_layers};
use scene_types::{DrawnMeshes, GlobalTransform, Hidden, Layer, Layers, MeshInstance};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

/// Every object of the frame before, ready to be drawn.
#[derive(Resource, Default)]
#[resource(id = "scene.objects")]
pub struct Objects {
    /// When the world was read.
    moment: Moment,
    /// `None` before the first frame.
    layers: Option<Layers>,
    /// Bits of the layers that the camera sees.
    visible: u32,
    pub groups: Vec<Group>,
    /// Group and row of each mesh of each object. The rows are those of the vectors below.
    rows: HashMap<Entity, Vec<(usize, usize)>>,
    pub instances: Vec<InstanceData>,
    pub entities: Arc<Vec<Entity>>,
    pub bounds: Arc<Vec<Sphere>>,
}

/// What can be drawn in one go.
pub struct Group {
    /// Name of its asset.
    mesh: String,
    pub material: String,
    pub mirrored: bool,
    pub instances: Range<u32>,
    /// `None` if there is no such mesh. The group is then empty.
    pub uploaded: Option<Arc<GpuMesh>>,
}

type Key<'a> = (&'a str, &'a str, bool);

struct Object<'a> {
    entity: Entity,
    place: &'a Affine3A,
}

impl Objects {
    /// Reads what changed in the world. `mesh` gives those that exist, by name. Returns the
    /// rows that are not the same anymore.
    pub fn update(
        &mut self,
        ctx: &ExtractContext,
        mut mesh: impl FnMut(&str) -> Option<Arc<GpuMesh>>,
    ) -> Range<usize> {
        let since = std::mem::replace(&mut self.moment, ctx.world.moment());
        let is_same = self.has_same_objects(ctx, since) && self.has_same_meshes(&mut mesh);
        let moved = is_same.then(|| self.follow(ctx.world, since)).flatten();
        moved.unwrap_or_else(|| {
            self.read_all(ctx, mesh);
            0..self.instances.len()
        })
    }

    /// Whether objects are the same as before, wherever they are.
    fn has_same_objects(&self, ctx: &ExtractContext, since: Moment) -> bool {
        let world = ctx.world;
        let Some(layers) = &self.layers else {
            return false;
        };
        let is_changed = is_changed::<MeshInstance>(world, since)
            || is_changed::<DrawnMeshes>(world, since)
            || is_changed::<Layer>(world, since)
            || is_changed::<Hidden>(world, since)
            || is_changed::<ChildOf>(world, since)
            || world.lost_since::<GlobalTransform>(since)
            || is_any(world.query_since::<Added<GlobalTransform>>(since).iter());
        // Another world may have nothing, not even changes.
        world.knows(since) && !is_changed && visible_layers(ctx, layers) == self.visible
    }

    fn has_same_meshes(&self, mut mesh: impl FnMut(&str) -> Option<Arc<GpuMesh>>) -> bool {
        let revision = |mesh: &Option<Arc<GpuMesh>>| mesh.as_ref().map(|mesh| mesh.revision);
        let mut groups = self.groups.iter();
        groups.all(|group| revision(&group.uploaded) == revision(&mesh(&group.mesh)))
    }

    /// Moves the objects that changed place. `None` if one has to go to another group.
    fn follow(&mut self, world: &World, since: Moment) -> Option<Range<usize>> {
        let moved =
            world.query_since::<(Entity, &GlobalTransform, Changed<GlobalTransform>)>(since);
        let mut rows = Rows::default();
        for (entity, place, ()) in moved.iter() {
            for (group, row) in self.rows.get(&entity).into_iter().flatten() {
                let (group, row) = (&self.groups[*group], *row);
                if is_mirrored(&place.affine) != group.mirrored {
                    return None;
                }
                self.instances[row].rows = instance_rows(&place.affine);
                if let Some(mesh) = &group.uploaded {
                    Arc::make_mut(&mut self.bounds)[row] = moved_sphere(mesh.bounds, &place.affine);
                }
                rows.add(row);
            }
        }
        Some(rows.0.unwrap_or_default())
    }

    fn read_all(
        &mut self,
        ctx: &ExtractContext,
        mut mesh: impl FnMut(&str) -> Option<Arc<GpuMesh>>,
    ) {
        let world = ctx.world;
        let children = |it| world.sources::<ChildOf>(it);
        let hidden = Hidden::spread(&world.query(), children);
        let layers = Layers::new(&world.query(), children);
        let visible = visible_layers(ctx, &layers);
        let instances = world.query::<(Entity, &MeshInstance, &GlobalTransform)>();
        let computed = world.query::<(Entity, &DrawnMeshes, &GlobalTransform)>();
        let computed = computed.iter().flat_map(|(entity, meshes, place)| {
            let meshes = meshes.0.iter();
            meshes.map(move |mesh| (entity, mesh, place))
        });
        let is_drawn = |it| !hidden.contains(&it) && layers.of(it) & visible != 0;
        let drawn = instances.iter().chain(computed);
        let drawn = drawn.filter(|(entity, ..)| is_drawn(*entity));

        let mut all = Self {
            moment: self.moment,
            visible,
            ..Self::default()
        };
        for (key, objects) in group(drawn) {
            all.add_group(key, &objects, &layers, mesh(key.0));
        }
        all.layers = Some(layers);
        *self = all;
    }

    fn add_group(
        &mut self,
        (name, material, mirrored): Key,
        objects: &[Object],
        layers: &Layers,
        mesh: Option<Arc<GpuMesh>>,
    ) {
        let first = self.instances.len();
        if let Some(mesh) = &mesh {
            for object in objects {
                let place = (self.groups.len(), self.instances.len());
                self.rows.entry(object.entity).or_default().push(place);
                self.instances.push(InstanceData {
                    rows: instance_rows(object.place),
                    layer: layers.of(object.entity),
                });
            }
            let entities = objects.iter().map(|object| object.entity);
            Arc::make_mut(&mut self.entities).extend(entities);
            let bounds = objects.iter().map(|it| moved_sphere(mesh.bounds, it.place));
            Arc::make_mut(&mut self.bounds).extend(bounds);
        }
        self.groups.push(Group {
            mesh: name.to_owned(),
            material: material.to_owned(),
            mirrored,
            instances: first as u32..self.instances.len() as u32,
            uploaded: mesh,
        });
    }
}

/// The smallest range that has every row.
#[derive(Default)]
struct Rows(Option<Range<usize>>);

impl Rows {
    fn add(&mut self, row: usize) {
        let range = self.0.get_or_insert(row..row + 1);
        range.start = range.start.min(row);
        range.end = range.end.max(row + 1);
    }
}

fn is_changed<T: Component>(world: &World, since: Moment) -> bool {
    world.lost_since::<T>(since) || is_any(world.query_since::<Changed<T>>(since).iter())
}

fn is_any(mut items: impl Iterator) -> bool {
    items.next().is_some()
}

/// Sorted, so that a scene is always drawn in the same order.
fn group<'a>(
    objects: impl Iterator<Item = (Entity, &'a MeshInstance, &'a GlobalTransform)>,
) -> Vec<(Key<'a>, Vec<Object<'a>>)> {
    let mut groups: Vec<(Key, Vec<Object>)> = Vec::new();
    let mut places: HashMap<Key, usize> = HashMap::new();
    let mut last = 0;
    for (entity, object, place) in objects {
        let place = &place.affine;
        let key = (&*object.mesh, &*object.material, is_mirrored(place));
        // Neighbors are often alike, and comparing is faster than looking for.
        if groups.get(last).is_none_or(|(other, _)| *other != key) {
            last = *places.entry(key).or_insert(groups.len());
            if last == groups.len() {
                groups.push((key, Vec::new()));
            }
        }
        groups[last].1.push(Object { entity, place });
    }
    groups.sort_unstable_by_key(|(key, _)| *key);
    groups
}

/// Whether the front of the triangles goes on the other side.
fn is_mirrored(place: &Affine3A) -> bool {
    place.matrix3.determinant() < 0.0
}

/// Around an object, from what is around its mesh.
fn moved_sphere(mesh: Sphere, place: &Affine3A) -> Sphere {
    let axes = [place.x_axis, place.y_axis, place.z_axis];
    let scale = axes.map(|axis| axis.length_squared());
    Sphere {
        center: place.transform_point3(mesh.center),
        // The scale may go along any direction between the axes.
        radius: mesh.radius * scale.iter().sum::<f32>().sqrt(),
    }
}

/// The three first rows of a matrix.
fn instance_rows(place: &Affine3A) -> [[f32; 4]; 3] {
    let columns = place.matrix3.to_cols_array_2d();
    let translation = place.translation.to_array();
    std::array::from_fn(|i| [columns[0][i], columns[1][i], columns[2][i], translation[i]])
}
