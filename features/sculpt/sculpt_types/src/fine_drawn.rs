use crate::surface::compute;
use crate::{DrawnSource, DrawnValues, FineSurface, group_color};
use edit_mesh_types::{Domain, drawn_color, names};
use glam::Vec3;
use mesh_detail_types::CornerLook;
use scene_types::{Mesh, MeshChange, Vertex};
use std::sync::Arc;

/// How much room for other triangles a mesh gets each time that it is full, as a part of those that it has.
const ROOM: f32 = 0.5;

/// The least room that it gets.
const LEAST_ROOM: usize = 2048;

/// What is drawn for a [`FineSurface`]. Each triangle has vertices of its own, so that one that changes is the only thing to
/// send to the card. There is room for more of them.
#[derive(Clone, Debug)]
pub struct FineDrawn {
    parts: Vec<Part>,
    /// The part that draws each face of the first mesh. `None` for those that are hidden.
    part_of_face: Vec<Option<u32>>,
    /// The part of each triangle, with its place there. `None` for those that are not drawn.
    places: Vec<Option<(u32, u32)>>,
    /// The mask of each mesh, or none if nothing is protected.
    masks: Arc<Vec<DrawnValues<f32>>>,
    /// The colors of the groups of each mesh, or none if no face is in a group.
    groups: Arc<Vec<DrawnValues<[u8; 4]>>>,
}

/// A mesh of the renderer.
#[derive(Clone, Debug)]
struct Part {
    name: String,
    /// Three for each triangle, and as many for each place that is free.
    vertices: Vec<Vertex>,
    /// The places that no triangle has.
    free: Vec<u32>,
}

/// What to change in a [`Part`].
#[derive(Default)]
struct PartChange {
    vertices: Vec<(u32, Vertex)>,
    masks: Vec<(u32, f32)>,
    groups: Vec<(u32, [u8; 4])>,
    /// Whether it got more room.
    has_grown: bool,
}

impl FineDrawn {
    /// Links a surface that just started to change to what is drawn for it. Returns it with the meshes to draw instead.
    ///
    /// # Arguments
    ///
    /// * `fine` - The surface, that no brush touched yet.
    /// * `parts` - For each mesh that is drawn, its name and what it comes from.
    pub fn new(
        fine: &FineSurface,
        parts: &[(String, DrawnSource)],
    ) -> (Self, Vec<(String, MeshChange)>) {
        let faces = fine.base().count(Domain::Face);
        let mut starts = vec![u32::MAX; faces];
        for triangle in (0..fine.count() as u32).rev() {
            if let Some(face) = fine.face(triangle) {
                starts[face as usize] = triangle;
            }
        }
        let mut drawn = Self {
            parts: Vec::new(),
            part_of_face: vec![None; faces],
            places: vec![None; fine.count()],
            masks: Arc::default(),
            groups: Arc::default(),
        };
        for (index, (name, source)) in (0..).zip(parts) {
            let mut triangles = Vec::with_capacity(source.faces.len());
            for (place, face) in (0..).zip(source.faces) {
                let start = &mut starts[*face as usize];
                drawn.part_of_face[*face as usize] = Some(index);
                drawn.places[*start as usize] = Some((index, place));
                triangles.push(*start);
                *start += 1;
            }
            let looks = compute(&triangles, |triangle| fine.look(triangle));
            let vertices = looks.into_iter().flat_map(|look| look.unwrap_or_default());
            drawn.parts.push(Part {
                name: name.clone(),
                vertices: vertices.map(vertex).collect(),
                free: Vec::new(),
            });
        }
        drawn.draw_values(fine);
        let meshes = drawn.parts.iter_mut().map(|part| {
            part.grow();
            (part.name.clone(), MeshChange::Whole(part.mesh()))
        });
        let meshes = meshes.collect();
        drawn.make_room();
        (drawn, meshes)
    }

    /// The mask of each mesh. None if nothing is protected.
    pub fn masks(&self) -> &Arc<Vec<DrawnValues<f32>>> {
        &self.masks
    }

    /// The colors of the groups of each mesh. None if no face is in a group.
    pub fn groups(&self) -> &Arc<Vec<DrawnValues<[u8; 4]>>> {
        &self.groups
    }

    /// Draws triangles again. Returns what to change in the meshes.
    ///
    /// # Arguments
    ///
    /// * `fine` - The surface.
    /// * `triangles` - Those that changed. One can be there several times.
    pub fn redraw(
        &mut self,
        fine: &FineSurface,
        mut triangles: Vec<u32>,
    ) -> Vec<(String, MeshChange)> {
        triangles.sort_unstable();
        triangles.dedup();
        self.places.resize(fine.count(), None);
        let mut changes: Vec<_> = self.parts.iter().map(|_| PartChange::default()).collect();
        for triangle in &triangles {
            self.settle(fine, *triangle, &mut changes);
        }
        let looks = compute(&triangles, |triangle| fine.look(triangle));
        for (triangle, look) in triangles.iter().zip(looks) {
            let (Some((part, place)), Some(look)) = (self.places[*triangle as usize], look) else {
                continue;
            };
            let change = &mut changes[part as usize];
            let corners = (place * 3..).zip(look);
            let corners = corners.map(|(index, corner)| (index, vertex(corner)));
            change.vertices.extend(corners);
            let mask = fine.mask(*triangle).into_iter().flatten();
            change.masks.extend((place * 3..).zip(mask));
            let color = (!self.groups.is_empty()).then(|| color_of(fine, *triangle));
            change.groups.extend(color.map(|color| (place, color)));
        }
        self.apply(changes)
    }

    /// Gives a triangle a place in the right mesh, and frees the one that it had if it is gone.
    ///
    /// # Arguments
    ///
    /// * `fine` - The surface.
    /// * `triangle` - The triangle.
    /// * `changes` - What to change in each mesh.
    fn settle(&mut self, fine: &FineSurface, triangle: u32, changes: &mut [PartChange]) {
        let face = fine.face(triangle);
        let part = face.and_then(|face| self.part_of_face[face as usize]);
        let old = self.places[triangle as usize];
        if old.map(|(part, _)| part) == part {
            return;
        }
        if let Some((part, place)) = old {
            let own = &mut self.parts[part as usize];
            own.free.push(place);
            let nothing = own.nothing();
            let corners = place * 3..place * 3 + 3;
            let corners = corners.map(|index| (index, nothing));
            changes[part as usize].vertices.extend(corners);
        }
        self.places[triangle as usize] = part.map(|part| {
            let own = &mut self.parts[part as usize];
            let place = own.free.pop().unwrap_or_else(|| {
                own.grow();
                changes[part as usize].has_grown = true;
                own.free.pop().unwrap_or_default()
            });
            (part, place)
        });
    }

    /// Changes the meshes, with their masks and their groups.
    ///
    /// # Arguments
    ///
    /// * `changes` - What to change in each of them.
    fn apply(&mut self, changes: Vec<PartChange>) -> Vec<(String, MeshChange)> {
        if changes.iter().any(|change| change.has_grown) {
            self.make_room();
        }
        let masks = Arc::make_mut(&mut self.masks).iter_mut().zip(&changes);
        masks.for_each(|(mask, change)| mask.change(&change.masks));
        let groups = Arc::make_mut(&mut self.groups).iter_mut().zip(&changes);
        groups.for_each(|(group, change)| group.change(&change.groups));
        let parts = self.parts.iter_mut().zip(changes);
        let changed = parts.filter(|(_, change)| !change.vertices.is_empty());
        let changed = changed.map(|(part, change)| {
            for (index, vertex) in &change.vertices {
                part.vertices[*index as usize] = *vertex;
            }
            let change = match change.has_grown {
                true => MeshChange::Whole(part.mesh()),
                false => MeshChange::Vertices(change.vertices),
            };
            (part.name.clone(), change)
        });
        changed.collect()
    }

    /// Makes the masks and the groups as long as the meshes.
    fn make_room(&mut self) {
        let masks = Arc::make_mut(&mut self.masks).iter_mut();
        for (mask, part) in masks.zip(&self.parts) {
            let room = part.vertices.len() - mask.count();
            mask.extend(&vec![0.0; room]);
        }
        let groups = Arc::make_mut(&mut self.groups).iter_mut();
        for (group, part) in groups.zip(&self.parts) {
            let room = part.vertices.len() / 3 - group.count();
            group.extend(&vec![[0; 4]; room]);
        }
    }

    /// Draws the masks and the groups of all the triangles, if there are some.
    ///
    /// # Arguments
    ///
    /// * `fine` - The surface.
    fn draw_values(&mut self, fine: &FineSurface) {
        let has_mask = fine
            .base()
            .values::<f32>(Domain::Vertex, names::MASK)
            .is_some();
        let has_groups = fine
            .base()
            .values::<i32>(Domain::Face, names::GROUP)
            .is_some();
        let counts = self.parts.iter().map(|part| part.vertices.len());
        let mut masks: Vec<_> = counts.clone().map(|count| vec![0.0; count]).collect();
        let mut groups: Vec<_> = counts.map(|count| vec![[0; 4]; count / 3]).collect();
        for (triangle, place) in (0..).zip(&self.places) {
            let Some((part, place)) = place.map(|(part, place)| (part as usize, place as usize))
            else {
                continue;
            };
            if let Some(mask) = fine.mask(triangle) {
                masks[part][place * 3..place * 3 + 3].copy_from_slice(&mask);
            }
            if has_groups {
                groups[part][place] = color_of(fine, triangle);
            }
        }
        let names = self.parts.iter().map(|part| part.name.clone());
        if has_mask {
            let masks = names.clone().zip(&masks);
            let masks = masks.map(|(name, values)| DrawnValues::new(name, values));
            self.masks = Arc::new(masks.collect());
        }
        if has_groups {
            let groups = names.zip(&groups);
            let groups = groups.map(|(name, values)| DrawnValues::new(name, values));
            self.groups = Arc::new(groups.collect());
        }
    }
}

impl Part {
    /// Adds places for other triangles.
    fn grow(&mut self) {
        let count = self.vertices.len() / 3;
        let room = ((count as f32 * ROOM) as usize).max(LEAST_ROOM);
        self.vertices.resize((count + room) * 3, self.nothing());
        self.free
            .extend((count as u32..(count + room) as u32).rev());
    }

    /// The corners of what is not drawn: a point that is on the surface, for the box around it to stay the same.
    fn nothing(&self) -> Vertex {
        self.vertices.first().copied().unwrap_or_default()
    }

    /// What the renderer gets.
    ///
    /// # Panics
    ///
    /// Panics if the vertices are not those of whole triangles.
    fn mesh(&self) -> Mesh {
        let vertices = self.vertices.clone();
        let indices = 0..vertices.len() as u32;
        let mesh = Mesh::new(vertices, indices.collect());
        let mut mesh = mesh.expect("there are three vertices for each triangle");
        mesh.move_vertices([]);
        mesh
    }
}

/// A corner of a triangle for the renderer.
///
/// # Arguments
///
/// * `corner` - Where it is, and how it is drawn.
fn vertex(corner: (Vec3, CornerLook)) -> Vertex {
    let (place, look) = corner;
    Vertex {
        position: place.to_array(),
        normal: look.normal.to_array(),
        uv: look.uv.to_array(),
        color: drawn_color(look.color),
    }
}

/// The color of the group of a triangle.
///
/// # Arguments
///
/// * `fine` - The surface.
/// * `triangle` - The triangle.
fn color_of(fine: &FineSurface, triangle: u32) -> [u8; 4] {
    let groups = fine.base().values::<i32>(Domain::Face, names::GROUP);
    let group = groups.zip(fine.face(triangle));
    group_color(group.map_or(0, |(groups, face)| groups[face as usize]))
}
