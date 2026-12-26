//! Keeps what is drawn from one frame to the next, since most objects do not move.

use engine_api::ecs::{Added, Changed, ChildOf, Component, Entity, Moment, Resource, World};
use glam::{Affine3A, Mat4, Vec4};
use render_api::ExtractContext;
use scene_render_types::{
    DeformedMesh, DeformedMeshes, GpuMesh, InstanceData, Sphere, visible_layers,
};
use scene_types::{DrawnMeshes, GlobalTransform, Hidden, Layer, Layers, MeshInstance};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

/// Whether meshes are inside out, by object then by name.
type Sides = HashMap<Entity, HashMap<String, bool>>;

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
    /// Those that have a mesh of their own, and whether it is inside out.
    deformed: Sides,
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
    /// The only object of the group, if its mesh is its own.
    deformed: Option<Entity>,
    pub instances: Range<u32>,
    /// `None` if there is no such mesh. The group is then empty.
    pub uploaded: Option<Arc<GpuMesh>>,
}

type Key<'a> = (&'a str, &'a str, bool, Option<Entity>);

struct Object<'a> {
    entity: Entity,
    place: &'a Affine3A,
}

/// Finds a mesh by name, or the one of the object that it belongs to.
trait FindMesh: FnMut(&str, Option<Entity>) -> Option<Arc<GpuMesh>> {}

impl<F: FnMut(&str, Option<Entity>) -> Option<Arc<GpuMesh>>> FindMesh for F {}

impl Objects {
    /// Reads what changed in the world. Returns the rows that are not the same anymore.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The world and the camera.
    /// * `deformed` - Every mesh that plugins replace.
    /// * `named` - Finds a mesh by the name of its asset, and sends it to the card if needed. `None` if there is nothing to draw yet.
    pub fn update(
        &mut self,
        ctx: &ExtractContext,
        deformed: &DeformedMeshes,
        mut named: impl FnMut(&str) -> Option<Arc<GpuMesh>>,
    ) -> Range<usize> {
        let mut mesh = |name: &str, owner: Option<Entity>| match owner {
            Some(owner) => find(deformed, owner, name).map(|it| it.mesh.clone()),
            None => named(name),
        };
        let since = std::mem::replace(&mut self.moment, ctx.world.moment());
        let is_same = self.has_same_objects(ctx, since)
            && self.has_same_owners(deformed)
            && self.has_same_meshes(&mut mesh);
        let moved = is_same.then(|| self.follow(ctx.world, since)).flatten();
        if moved.is_some() {
            self.bend(ctx.world, deformed);
        }
        moved.unwrap_or_else(|| {
            self.read_all(ctx, deformed, mesh);
            0..self.instances.len()
        })
    }

    /// Where an instance is in the world.
    ///
    /// # Arguments
    ///
    /// * `row` - Its place among the instances.
    pub fn place(&self, row: usize) -> Mat4 {
        let [x, y, z] = self.instances[row].rows.map(Vec4::from);
        Mat4::from_cols(x, y, z, Vec4::W).transpose()
    }

    /// Whether objects are the same as before, wherever they are. They never are in
    /// another world, which may have nothing, not even changes.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The world and the camera.
    /// * `since` - When the world was read the last time.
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
        world.knows(since) && !is_changed && visible_layers(ctx, layers) == self.visible
    }

    /// Whether the same objects as before have meshes of their own, for the same names
    /// and with the same side showing.
    ///
    /// # Arguments
    ///
    /// * `deformed` - Every mesh that plugins replace.
    fn has_same_owners(&self, deformed: &DeformedMeshes) -> bool {
        self.deformed == sides(deformed)
    }

    /// Whether the meshes on the card are the same as before. They can have new versions, that are taken.
    ///
    /// # Arguments
    ///
    /// * `mesh` - Finds the meshes that are on the card.
    fn has_same_meshes(&mut self, mut mesh: impl FindMesh) -> bool {
        let look = |mesh: &GpuMesh| (mesh.revision, mesh.bounds);
        let mut groups = self.groups.iter_mut();
        groups.all(|group| {
            let is_bent = group.deformed.is_some();
            let mesh = mesh(&group.mesh, group.deformed);
            let is_same = match (&group.uploaded, &mesh) {
                (Some(old), Some(new)) if is_bent => old.revision == new.revision,
                (old, new) => old.as_deref().map(look) == new.as_deref().map(look),
            };
            group.uploaded = mesh;
            is_same
        })
    }

    /// Moves the objects that changed place. `None` if one has to go to another group.
    ///
    /// # Arguments
    ///
    /// * `world` - The world.
    /// * `since` - When the world was read the last time.
    fn follow(&mut self, world: &World, since: Moment) -> Option<Range<usize>> {
        let moved =
            world.query_since::<(Entity, &GlobalTransform, Changed<GlobalTransform>)>(since);
        let mut rows = Rows::default();
        for (entity, place, ()) in moved.iter() {
            let bent = self.deformed.get(&entity);
            for (group, row) in self.rows.get(&entity).into_iter().flatten() {
                let (group, row) = (&self.groups[*group], *row);
                let is_bent_over = bent.and_then(|it| it.get(&group.mesh)) == Some(&true);
                if is_mirrored(&place.affine) ^ is_bent_over != group.mirrored {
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

    /// Takes the new shape of the meshes that bend.
    ///
    /// # Arguments
    ///
    /// * `world` - The world.
    /// * `deformed` - Every mesh that plugins replace.
    fn bend(&mut self, world: &World, deformed: &DeformedMeshes) {
        for group in &mut self.groups {
            let mesh = group
                .deformed
                .and_then(|owner| find(deformed, owner, &group.mesh));
            let place = group
                .deformed
                .and_then(|owner| world.get::<GlobalTransform>(owner));
            if let (Some(mesh), Some(place)) = (mesh, place) {
                let mesh = &mesh.mesh;
                let row = group.instances.start as usize;
                Arc::make_mut(&mut self.bounds)[row] = moved_sphere(mesh.bounds, &place.affine);
                group.uploaded = Some(mesh.clone());
            }
        }
    }

    /// Reads the whole world again.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The world and the camera.
    /// * `deformed` - Every mesh that plugins replace.
    /// * `mesh` - Finds the meshes that are on the card.
    fn read_all(
        &mut self,
        ctx: &ExtractContext,
        deformed: &DeformedMeshes,
        mut mesh: impl FindMesh,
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
            deformed: sides(deformed),
            ..Self::default()
        };
        for (key, objects) in group(drawn, deformed) {
            all.add_group(key, &objects, &layers, mesh(key.0, key.3));
        }
        all.layers = Some(layers);
        *self = all;
    }

    /// Adds objects that can be drawn in one go. If their mesh is not on the card, the
    /// group is empty.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the mesh.
    /// * `material` - Name of the material.
    /// * `mirrored` - Whether the triangles are inside out.
    /// * `deformed` - The only object of the group, if its mesh is its own.
    /// * `objects` - The objects.
    /// * `layers` - The layers of the world.
    /// * `mesh` - The mesh, if it is on the card.
    fn add_group(
        &mut self,
        (name, material, mirrored, deformed): Key,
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
            deformed,
            instances: first as u32..self.instances.len() as u32,
            uploaded: mesh,
        });
    }
}

/// The mesh to draw instead of the one that an object names, if any.
///
/// # Arguments
///
/// * `deformed` - Every mesh that plugins replace.
/// * `owner` - The object.
/// * `name` - The mesh that it names.
fn find<'a>(deformed: &'a DeformedMeshes, owner: Entity, name: &str) -> Option<&'a DeformedMesh> {
    deformed.get(&owner)?.get(name)
}

/// Which side each mesh shows.
///
/// # Arguments
///
/// * `deformed` - Every mesh that plugins replace.
fn sides(deformed: &DeformedMeshes) -> Sides {
    let sides = deformed.iter().map(|(owner, meshes)| {
        let meshes = meshes.iter();
        let sides = meshes.map(|(name, it)| (name.clone(), it.is_mirrored));
        (*owner, sides.collect())
    });
    sides.collect()
}

/// The smallest range that has every row.
#[derive(Default)]
struct Rows(Option<Range<usize>>);

impl Rows {
    /// Makes the range larger, for a row to be in it.
    ///
    /// # Arguments
    ///
    /// * `row` - The row.
    fn add(&mut self, row: usize) {
        let range = self.0.get_or_insert(row..row + 1);
        range.start = range.start.min(row);
        range.end = range.end.max(row + 1);
    }
}

/// Whether something happened to a component, anywhere in the world.
///
/// # Arguments
///
/// * `world` - The world.
/// * `since` - When the world was read the last time.
fn is_changed<T: Component>(world: &World, since: Moment) -> bool {
    world.lost_since::<T>(since) || is_any(world.query_since::<Changed<T>>(since).iter())
}

/// Whether there is at least one item.
///
/// # Arguments
///
/// * `items` - The items.
fn is_any(mut items: impl Iterator) -> bool {
    items.next().is_some()
}

/// Puts together what can be drawn in one go. The groups are sorted, so that a scene is
/// always drawn in the same order. Neighbors are often alike, so each object is first
/// compared with the one before, which is faster than looking for its group.
///
/// # Arguments
///
/// * `objects` - The objects, with their mesh and their place.
/// * `deformed` - Every mesh that plugins replace.
fn group<'a>(
    objects: impl Iterator<Item = (Entity, &'a MeshInstance, &'a GlobalTransform)>,
    deformed: &DeformedMeshes,
) -> Vec<(Key<'a>, Vec<Object<'a>>)> {
    let mut groups: Vec<(Key, Vec<Object>)> = Vec::new();
    let mut places: HashMap<Key, usize> = HashMap::new();
    let mut last = 0;
    for (entity, object, place) in objects {
        let place = &place.affine;
        let own = find(deformed, entity, &object.mesh);
        let is_bent_over = own.is_some_and(|it| it.is_mirrored);
        let mirrored = is_mirrored(place) ^ is_bent_over;
        let owner = own.map(|_| entity);
        let key = (&*object.mesh, &*object.material, mirrored, owner);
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
///
/// # Arguments
///
/// * `place` - The place of the object.
fn is_mirrored(place: &Affine3A) -> bool {
    place.matrix3.determinant() < 0.0
}

/// A sphere around an object, from the one around its mesh. It is only larger than needed
/// if the scale goes along a direction between the axes.
///
/// # Arguments
///
/// * `mesh` - The sphere around the mesh.
/// * `place` - The place of the object.
fn moved_sphere(mesh: Sphere, place: &Affine3A) -> Sphere {
    let axes = [place.x_axis, place.y_axis, place.z_axis];
    let scale = axes.map(|axis| axes.iter().map(|it| it.dot(axis).abs()).sum::<f32>());
    Sphere {
        center: place.transform_point3(mesh.center),
        radius: mesh.radius * scale[0].max(scale[1]).max(scale[2]).sqrt(),
    }
}

/// The three first rows of a matrix.
///
/// # Arguments
///
/// * `place` - The place of the object.
fn instance_rows(place: &Affine3A) -> [[f32; 4]; 3] {
    let columns = place.matrix3.to_cols_array_2d();
    let translation = place.translation.to_array();
    std::array::from_fn(|i| [columns[0][i], columns[1][i], columns[2][i], translation[i]])
}
