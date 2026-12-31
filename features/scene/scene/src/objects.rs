//! Keeps what is drawn from one frame to the next, since most objects do not move.

use bytemuck::Zeroable;
use engine_api::ecs::{
    Added, Changed, ChildOf, Component, Entity, Moment, Query, ReadOnlyQueryData, Resource, World,
};
use glam::{Affine3A, Mat4, Vec4};
use render_api::ExtractContext;
use scene_render_types::{
    DeformedMesh, DeformedMeshes, GpuMesh, InstanceData, Sphere, visible_layers,
};
use scene_types::{DrawnMeshes, GlobalTransform, Hidden, Layer, Layers, LeftOut, MeshInstance};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

/// Up to that many objects or rows are not worth reading the whole world again.
const FEW: usize = 1024;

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
    /// Those that are not drawn, with everything below them.
    hidden: HashSet<Entity>,
    /// Those that only this view does not draw.
    left_out: LeftOut,
    /// Bits of the layers that the camera sees.
    visible: u32,
    /// Those that have a mesh of their own, and whether it is inside out.
    deformed: Sides,
    /// They stay where they are when all their objects are gone.
    groups: Vec<Group>,
    /// Where each group that has objects is in the vector, in the order to draw them.
    places: BTreeMap<OwnedKey, usize>,
    /// Group of each mesh of each object, and its place in it.
    rows: HashMap<Entity, Vec<(usize, usize)>>,
    /// Each group has a part of the three next vectors. It can be larger than the group, which then has room to grow.
    pub instances: Vec<InstanceData>,
    pub entities: Arc<Vec<Entity>>,
    pub bounds: Arc<Vec<Sphere>>,
    /// How many rows no group has anymore, with the times that an object had no mesh to draw: its group stays too.
    lost_rows: usize,
}

/// The objects that only this view does not draw.
///
/// # Arguments
///
/// * `ctx` - What was asked for.
fn left_out(ctx: &ExtractContext) -> LeftOut {
    let left_out = ctx.settings.get::<LeftOut>();
    left_out.cloned().unwrap_or_default()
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
    /// How many rows it has, from the first one of its instances.
    room: usize,
    /// `None` if there is no such mesh. The group is then empty.
    pub uploaded: Option<Arc<GpuMesh>>,
}

type Key<'a> = (&'a str, &'a str, bool, Option<Entity>);

type OwnedKey = (String, String, bool, Option<Entity>);

/// An object that changed place.
type Moved = (Entity, &'static GlobalTransform, Changed<GlobalTransform>);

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
    ) -> Vec<Range<usize>> {
        let mut mesh = |name: &str, owner: Option<Entity>| match owner {
            Some(owner) => find(deformed, owner, name).map(|it| it.mesh.clone()),
            None => named(name),
        };
        let since = std::mem::replace(&mut self.moment, ctx.world.moment());
        let is_same = ctx.world.knows(since)
            && self.has_same_owners(deformed)
            && self.has_same_meshes(&mut mesh);
        let changed = is_same.then(|| self.follow(ctx, since, &mut mesh));
        if let Some(changed) = changed.flatten() {
            self.bend(ctx.world, deformed);
            return changed.ranges();
        }
        self.read_all(ctx, deformed, mesh);
        std::iter::once(0..self.instances.len()).collect()
    }

    /// The groups to draw. They are sorted, so that faces of two materials at the same place do not change sides when
    /// another object is added. In a group, the order depends on what happened before.
    pub fn groups(&self) -> impl Iterator<Item = &Group> {
        self.places.values().map(|index| &self.groups[*index])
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

    /// The objects that may be in another group than before, or not drawn anymore, or that are new. `None` if they
    /// are too many, or if the view shows other ones.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The world and the camera.
    /// * `since` - When the world was read the last time.
    fn replaced(&mut self, ctx: &ExtractContext, since: Moment) -> Option<HashSet<Entity>> {
        if left_out(ctx) != self.left_out {
            return None;
        }
        let world = ctx.world;
        let mut all = changed::<Changed<MeshInstance>>(world, since);
        all.extend(changed::<Changed<DrawnMeshes>>(world, since));
        all.extend(changed::<Added<GlobalTransform>>(world, since));
        all.extend(world.losses_since::<MeshInstance>(since)?);
        all.extend(world.losses_since::<DrawnMeshes>(since)?);
        all.extend(world.losses_since::<GlobalTransform>(since)?);
        let before = self.layers.as_ref()?;
        let has_parents = !self.hidden.is_empty() || before.has_entities();
        let is_moved = is_changed::<Layer>(world, since)
            || is_changed::<Hidden>(world, since)
            || has_parents && is_changed::<ChildOf>(world, since);
        if is_moved {
            let children = |it| world.sources::<ChildOf>(it);
            let layers = Layers::new(&world.query(), children);
            let hidden = Hidden::spread(&world.query(), children);
            all.extend(layers.moved_since(before)?);
            all.extend(hidden.symmetric_difference(&self.hidden));
            (self.layers, self.hidden) = (Some(layers), hidden);
        }
        let is_same = visible_layers(ctx, self.layers.as_ref()?) == self.visible;
        (is_same && all.len() <= (self.rows.len() / 4).max(FEW)).then_some(all)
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

    /// Moves the objects that changed place, and puts in their groups those that changed. Returns the rows that are not
    /// the same anymore. `None` if it is faster to read the whole world again.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The world and the camera.
    /// * `since` - When the world was read the last time.
    /// * `mesh` - Finds the meshes that are on the card.
    fn follow(
        &mut self,
        ctx: &ExtractContext,
        since: Moment,
        mut mesh: impl FindMesh,
    ) -> Option<Rows> {
        let mut replaced = self.replaced(ctx, since)?;
        let mut rows = Rows::default();
        self.move_objects(&ctx.world.query_since(since), &mut replaced, &mut rows);
        if replaced.is_empty() {
            return Some(rows);
        }
        let world = ctx.world;
        let instances = world.query::<(&MeshInstance, &GlobalTransform)>();
        let computed = world.query::<(&DrawnMeshes, &GlobalTransform)>();
        let mut replaced: Vec<_> = replaced.into_iter().collect();
        replaced.sort_unstable();
        for entity in replaced {
            self.remove(entity, &mut rows);
            let layer = self.layers.as_ref()?.of(entity);
            let is_hidden = self.hidden.contains(&entity) || self.left_out.0.contains(&entity);
            if is_hidden || layer & self.visible == 0 {
                continue;
            }
            let own = instances.get(entity);
            let own = own.map(|(it, place)| (std::slice::from_ref(it), place));
            let computed = computed.get(entity);
            let computed = computed.map(|(it, place)| (it.0.as_slice(), place));
            for (meshes, place) in own.into_iter().chain(computed) {
                for it in meshes {
                    let object = Object {
                        entity,
                        place: &place.affine,
                    };
                    self.add(it, &object, layer, &mut mesh, &mut rows);
                }
            }
        }
        (self.lost_rows <= FEW.max(self.instances.len() / 2)).then_some(rows)
    }

    /// Moves the objects that changed place.
    ///
    /// # Arguments
    ///
    /// * `moved` - The objects.
    /// * `replaced` - Gets those that have to go to another group.
    /// * `rows` - Gets the rows that changed.
    fn move_objects(
        &mut self,
        moved: &Query<Moved>,
        replaced: &mut HashSet<Entity>,
        rows: &mut Rows,
    ) {
        for (entity, place, ()) in moved.iter() {
            let bent = self.deformed.get(&entity);
            for (group, row) in self.rows.get(&entity).into_iter().flatten() {
                let group = &self.groups[*group];
                let is_bent_over = bent.and_then(|it| it.get(&group.mesh)) == Some(&true);
                if is_mirrored(&place.affine) ^ is_bent_over != group.mirrored {
                    replaced.insert(entity);
                    break;
                }
                let row = group.instances.start as usize + row;
                self.instances[row].rows = instance_rows(&place.affine);
                if let Some(mesh) = &group.uploaded {
                    Arc::make_mut(&mut self.bounds)[row] = moved_sphere(mesh.bounds, &place.affine);
                }
                rows.add(row..row + 1);
            }
        }
    }

    /// Takes an object out of its groups. The last one of each group takes its place.
    ///
    /// # Arguments
    ///
    /// * `entity` - The object.
    /// * `rows` - Gets the rows that changed.
    fn remove(&mut self, entity: Entity, rows: &mut Rows) {
        let mut own = self.rows.remove(&entity).unwrap_or_default();
        own.sort_unstable();
        for (index, row) in own.into_iter().rev() {
            let group = &mut self.groups[index];
            group.instances.end -= 1;
            let last = group.instances.len();
            let first = group.instances.start as usize;
            if last > row {
                let moved = self.entities[first + last];
                self.instances[first + row] = self.instances[first + last];
                Arc::make_mut(&mut self.bounds)[first + row] = self.bounds[first + last];
                Arc::make_mut(&mut self.entities)[first + row] = moved;
                let mut places = self.rows.get_mut(&moved).into_iter().flatten();
                let place = places.find(|it| **it == (index, last));
                *place.expect("each row has its object") = (index, row);
                rows.add(first + row..first + row + 1);
            }
            if last == 0 {
                self.end_group(index);
            }
        }
    }

    /// Forgets a group whose objects are all gone.
    ///
    /// # Arguments
    ///
    /// * `index` - Its place among the groups.
    fn end_group(&mut self, index: usize) {
        let group = &mut self.groups[index];
        self.lost_rows += std::mem::take(&mut group.room);
        group.uploaded = None;
        let names = (
            std::mem::take(&mut group.mesh),
            std::mem::take(&mut group.material),
        );
        self.places
            .remove(&(names.0, names.1, group.mirrored, group.deformed));
    }

    /// Puts an object in its group.
    ///
    /// # Arguments
    ///
    /// * `look` - The mesh and the material.
    /// * `object` - The object.
    /// * `layer` - The bit of its layer.
    /// * `mesh` - Finds the meshes that are on the card.
    /// * `rows` - Gets the rows that changed.
    fn add(
        &mut self,
        look: &MeshInstance,
        object: &Object,
        layer: u32,
        mut mesh: impl FindMesh,
        rows: &mut Rows,
    ) {
        let bent = self.deformed.get(&object.entity);
        let bent = bent.and_then(|it| it.get(&look.mesh));
        let mirrored = is_mirrored(object.place) ^ (bent == Some(&true));
        let owner = bent.map(|_| object.entity);
        let key = (look.mesh.clone(), look.material.clone(), mirrored, owner);
        let index = self.places.get(&key).copied().unwrap_or_else(|| {
            let uploaded = mesh(&look.mesh, owner);
            self.add_empty_group((&look.mesh, &look.material, mirrored, owner), uploaded)
        });
        let Some(bounds) = self.groups[index].uploaded.as_ref().map(|it| it.bounds) else {
            self.lost_rows += 1;
            return;
        };
        if self.groups[index].room == self.groups[index].instances.len() {
            self.make_room(index, rows);
        }
        let instances = &mut self.groups[index].instances;
        let place = (index, instances.len());
        let row = instances.end as usize;
        instances.end += 1;
        self.rows.entry(object.entity).or_default().push(place);
        self.instances[row] = InstanceData {
            rows: instance_rows(object.place),
            layer,
        };
        Arc::make_mut(&mut self.entities)[row] = object.entity;
        Arc::make_mut(&mut self.bounds)[row] = moved_sphere(bounds, object.place);
        rows.add(row..row + 1);
    }

    /// Moves a group to the end of the vectors, with twice as much room.
    ///
    /// # Arguments
    ///
    /// * `index` - Its place among the groups.
    /// * `rows` - Gets the rows that changed.
    fn make_room(&mut self, index: usize, rows: &mut Rows) {
        const LEAST: usize = 4;
        let group = &mut self.groups[index];
        let old = group.instances.start as usize..group.instances.end as usize;
        let start = self.instances.len();
        self.lost_rows += group.room;
        group.room = (group.room * 2).max(LEAST);
        group.instances = start as u32..(start + old.len()) as u32;
        let end = start + group.room;
        let (entities, bounds) = (
            Arc::make_mut(&mut self.entities),
            Arc::make_mut(&mut self.bounds),
        );
        self.instances.extend_from_within(old.clone());
        self.instances.resize(end, InstanceData::zeroed());
        entities.extend_from_within(old.clone());
        entities.resize(end, Entity::default());
        bounds.extend_from_within(old.clone());
        bounds.resize(end, Sphere::default());
        rows.add(start..start + old.len());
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
        let left_out = left_out(ctx);
        let is_hidden = |it: Entity| hidden.contains(&it) || left_out.0.contains(&it);
        let is_drawn = |it: Entity| !is_hidden(it) && layers.of(it) & visible != 0;
        let drawn = instances.iter().chain(computed);
        let drawn = drawn.filter(|(entity, ..)| is_drawn(*entity));

        let mut all = Self {
            moment: self.moment,
            visible,
            deformed: sides(deformed),
            ..Self::default()
        };
        let groups = group(drawn, deformed);
        for (key, objects) in groups {
            all.add_group(key, &objects, &layers, mesh(key.0, key.3));
        }
        (all.layers, all.hidden) = (Some(layers), hidden);
        all.left_out = left_out;
        *self = all;
    }

    /// Adds objects that can be drawn in one go. If their mesh is not on the card, the
    /// group is empty.
    ///
    /// # Arguments
    ///
    /// * `key` - What they have in common.
    /// * `objects` - The objects.
    /// * `layers` - The layers of the world.
    /// * `mesh` - The mesh, if it is on the card.
    fn add_group(
        &mut self,
        key: Key,
        objects: &[Object],
        layers: &Layers,
        mesh: Option<Arc<GpuMesh>>,
    ) {
        let bounds = mesh.as_ref().map(|mesh| mesh.bounds);
        let index = self.add_empty_group(key, mesh);
        let Some(bounds) = bounds else {
            return;
        };
        for (row, object) in objects.iter().enumerate() {
            self.rows
                .entry(object.entity)
                .or_default()
                .push((index, row));
            self.instances.push(InstanceData {
                rows: instance_rows(object.place),
                layer: layers.of(object.entity),
            });
        }
        let entities = objects.iter().map(|object| object.entity);
        Arc::make_mut(&mut self.entities).extend(entities);
        let bounds = objects.iter().map(|it| moved_sphere(bounds, it.place));
        Arc::make_mut(&mut self.bounds).extend(bounds);
        let group = &mut self.groups[index];
        group.room = objects.len();
        group.instances.end = self.instances.len() as u32;
    }

    /// Adds a group without objects, and returns its place.
    ///
    /// # Arguments
    ///
    /// * `key` - What its objects have in common.
    /// * `mesh` - The mesh, if it is on the card.
    fn add_empty_group(&mut self, key: Key, mesh: Option<Arc<GpuMesh>>) -> usize {
        let (name, material, mirrored, deformed) = key;
        let index = self.groups.len();
        let first = self.instances.len() as u32;
        self.groups.push(Group {
            mesh: name.to_owned(),
            material: material.to_owned(),
            mirrored,
            deformed,
            instances: first..first,
            room: 0,
            uploaded: mesh,
        });
        let key = (name.to_owned(), material.to_owned(), mirrored, deformed);
        self.places.insert(key, index);
        index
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

/// The rows that are not the same anymore.
#[derive(Default)]
struct Rows(Vec<Range<usize>>);

impl Rows {
    /// Adds rows to the others. When there are too many parts, sending what is between them is faster than sorting them.
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows.
    fn add(&mut self, rows: Range<usize>) {
        const MOST: usize = 4096;
        if self.0.len() == MOST {
            let start = self.0.iter().map(|rows| rows.start).min();
            let end = self.0.iter().map(|rows| rows.end).max();
            self.0.clear();
            self.0.extend(start.zip(end).map(|(start, end)| start..end));
        }
        match self.0.last_mut().filter(|last| last.end == rows.start) {
            Some(last) => last.end = rows.end,
            None => self.0.push(rows),
        }
    }

    /// All of them, in as few parts as is useful: a short gap costs less than another part.
    fn ranges(mut self) -> Vec<Range<usize>> {
        const LARGEST_GAP: usize = 256;
        self.0.sort_unstable_by_key(|rows| rows.start);
        self.0.dedup_by(|next, last| {
            let is_close = next.start <= last.end + LARGEST_GAP;
            if is_close {
                last.end = last.end.max(next.end);
            }
            is_close
        });
        self.0
    }
}

/// The entities for which something changed.
///
/// # Arguments
///
/// * `world` - The world.
/// * `since` - When the world was read the last time.
fn changed<T: ReadOnlyQueryData>(world: &World, since: Moment) -> HashSet<Entity> {
    let changed = world.query_since::<(Entity, T)>(since);
    changed.iter().map(|(entity, _)| entity).collect()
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

/// Puts together what can be drawn in one go. Neighbors are often alike, so each object is
/// first compared with the one before, which is faster than looking for its group.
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
