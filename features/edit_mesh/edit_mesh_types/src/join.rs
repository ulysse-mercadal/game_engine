use crate::mesh::Corner;
use crate::relief::Taken;
use crate::{Attribute, Domain, EditMesh, Mix, Relief, Weight, Weights, names};
use glam::{Affine3A, Vec3};
use std::collections::HashMap;
use std::sync::Arc;

impl EditMesh {
    /// Both meshes as a single one. The elements of the other one come after those of this one,
    /// in the same order. Attributes, groups and materials with the same name become one, and
    /// those that only one mesh has get their default value on the other.
    ///
    /// # Arguments
    ///
    /// * `other` - The mesh to add.
    /// * `place` - Where the other one is, from this one.
    #[must_use]
    pub fn joined(&self, other: &Self, place: Affine3A) -> Self {
        let mut other = other.placed(place);
        other.share_uv(self);
        let mut joined = self.clone();
        joined.share_materials(&mut other);
        let [vertices, edges, corners] =
            [Domain::Vertex, Domain::Edge, Domain::Corner].map(|it| self.count(it) as u32);
        joined.attributes = joined_attributes(&joined, &other);
        joined.weights = Arc::new(joined_weights(self, &other));
        let reliefs = [self, &other].map(|it| (it.relief(), it.count(Domain::Corner)));
        joined.relief = Relief::joined(reliefs);
        Arc::make_mut(&mut joined.positions).extend(other.positions.iter());
        let ends = other
            .edges
            .iter()
            .map(|ends| ends.map(|end| vertices + end));
        Arc::make_mut(&mut joined.edges).extend(ends);
        let ends = other.face_ends.iter().map(|end| corners + end);
        Arc::make_mut(&mut joined.face_ends).extend(ends);
        let others = other.corners.iter().map(|corner| Corner {
            vertex: vertices + corner.vertex,
            edge: edges + corner.edge,
        });
        Arc::make_mut(&mut joined.corners).extend(others);
        joined
    }

    /// The same mesh somewhere else. In a mirror, its faces still look at the same side of the
    /// surface.
    ///
    /// # Arguments
    ///
    /// * `place` - Where it goes, from where it is.
    #[must_use]
    pub fn placed(&self, place: Affine3A) -> Self {
        let mut placed = match place.matrix3.determinant() < 0.0 {
            true => self.turned_over(),
            false => self.clone(),
        };
        placed.transform(place, |_| true);
        placed
    }

    /// The same surface, seen from the other side.
    fn turned_over(&self) -> Self {
        let order = self.faces().flat_map(|face| face.indices().rev());
        let order: Vec<_> = order.collect();
        let mut turned = self.clone();
        let corners = self.faces().flat_map(|face| {
            let mut edges: Vec<_> = face.edges().rev().collect();
            edges.rotate_left(1);
            let corners = face.vertices().rev().zip(edges);
            let corners = corners.map(|(vertex, edge)| Corner { vertex, edge });
            corners.collect::<Vec<_>>()
        });
        turned.corners = Arc::new(corners.collect());
        turned.relief = self.relief.as_ref().map(|relief| {
            let corners = order.iter().map(|corner| Taken {
                corner: Some(*corner),
                is_turned: true,
                is_inside_out: true,
            });
            relief.taken(&corners.collect::<Vec<_>>())
        });
        let mixes: Vec<_> = order.into_iter().map(Mix::copy).collect();
        for attribute in &mut turned.attributes {
            if attribute.domain == Domain::Corner {
                attribute.values = Arc::new(attribute.values.mixed(&mixes));
            }
        }
        if self.values::<Vec3>(Domain::Corner, names::NORMAL).is_some() {
            let faces = 0..self.count(Domain::Face) as u32;
            let faces: Vec<_> = faces.map(Mix::copy).collect();
            turned.take_normals(self, &mixes, &faces, &HashMap::new());
        }
        turned
    }

    /// Gives the texture coordinates that are drawn the name that they have in another mesh, so
    /// that both are drawn once they are joined. If others have this name, they get the old one.
    ///
    /// # Arguments
    ///
    /// * `other` - The one with the name to take.
    fn share_uv(&mut self, other: &Self) {
        let (Some(name), Some(wanted)) = (self.drawn_uv(), other.drawn_uv()) else {
            return;
        };
        let (name, wanted) = (name.to_owned(), wanted.to_owned());
        if name == wanted {
            return;
        }
        let maps = self.attributes.iter_mut();
        for map in maps.filter(|it| it.domain == Domain::Corner) {
            if map.name == name {
                map.name.clone_from(&wanted);
            } else if map.name == wanted {
                map.name.clone_from(&name);
            }
        }
    }

    /// Adds the materials of another mesh that are missing, and makes the faces of both use this
    /// list. They keep the material that they are drawn with. Faces without any get the first
    /// one.
    ///
    /// # Arguments
    ///
    /// * `other` - The mesh that comes after this one.
    fn share_materials(&mut self, other: &mut Self) {
        if self.materials.is_empty() && other.materials.is_empty() {
            return;
        }
        self.use_materials(|material| material);
        if self.materials.is_empty() {
            self.materials.push(String::new());
        }
        let places = other.materials.iter().map(|name| {
            let known = self.materials.iter().position(|known| known == name);
            known.unwrap_or_else(|| {
                self.materials.push(name.clone());
                self.materials.len() - 1
            })
        });
        let places: Vec<_> = places.collect();
        other.use_materials(|material| places.get(material).copied().unwrap_or(0));
    }

    /// Gives another material to each face.
    ///
    /// # Arguments
    ///
    /// * `place` - Where the material that a face is drawn with is now, in the list.
    fn use_materials(&mut self, place: impl Fn(usize) -> usize) {
        let faces = 0..self.count(Domain::Face) as u32;
        let used = faces.map(|face| place(self.face_material(face)) as i32);
        let used: Vec<_> = used.collect();
        let values = self.values_mut::<i32>(Domain::Face, names::MATERIAL);
        values.copy_from_slice(&used);
    }
}

/// The attributes of two meshes, one after the other.
///
/// # Arguments
///
/// * `first` - The first mesh.
/// * `second` - The mesh whose elements come after.
fn joined_attributes(first: &EditMesh, second: &EditMesh) -> Vec<Attribute> {
    let find = |mesh: &EditMesh, wanted: &Attribute| {
        let mut attributes = mesh.attributes.iter();
        let found = attributes.find(|it| (it.domain, &it.name) == (wanted.domain, &wanted.name));
        found.map(|it| it.values.clone())
    };
    let missing = second.attributes.iter();
    let missing = missing.filter(|attribute| find(first, attribute).is_none());
    let attributes = first.attributes.iter().chain(missing).map(|attribute| {
        let parts = [first, second].map(|mesh| {
            let count = mesh.count(attribute.domain);
            (find(mesh, attribute), count)
        });
        Attribute {
            name: attribute.name.clone(),
            domain: attribute.domain,
            values: Arc::new(attribute.values.joined(parts)),
        }
    });
    attributes.collect()
}

/// The groups of two meshes, with the vertices of the second one after the others.
///
/// # Arguments
///
/// * `first` - The first mesh.
/// * `second` - The mesh whose vertices come after.
fn joined_weights(first: &EditMesh, second: &EditMesh) -> Weights {
    let mut groups = first.weights.groups.clone();
    let places = second.weights.groups.iter().map(|name| {
        let known = groups.iter().position(|known| known == name);
        known.unwrap_or_else(|| {
            groups.push(name.clone());
            groups.len() - 1
        })
    });
    let places: Vec<_> = places.collect();
    let of = |mesh: &EditMesh, places: Option<&[usize]>| -> Vec<Vec<Weight>> {
        let vertices = 0..mesh.count(Domain::Vertex) as u32;
        let vertices = vertices.map(|vertex| {
            let weights = mesh.weights.of(vertex).iter().map(|weight| Weight {
                group: places.map_or(weight.group, |places| places[weight.group as usize] as u32),
                value: weight.value,
            });
            let mut weights: Vec<_> = weights.collect();
            weights.sort_by_key(|weight| weight.group);
            weights
        });
        vertices.collect()
    };
    let mut vertices = of(first, None);
    vertices.extend(of(second, Some(&places)));
    if vertices.iter().all(Vec::is_empty) {
        vertices.clear();
    }
    Weights { groups, vertices }
}
