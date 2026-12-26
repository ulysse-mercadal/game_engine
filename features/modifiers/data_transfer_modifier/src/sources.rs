use crate::links::Links;
use crate::{DataTransfer, Mixing};
use edit_mesh_types::{AttributeValue, Domain, EditMesh, Mix, Topology, names};
use glam::{Vec2, Vec3};
use mesh_tools_types::group_weights;
use modeling_types::ModifierError;

/// Copies values from a mesh to another one.
pub struct Sources<'a> {
    settings: &'a DataTransfer,
    mesh: &'a EditMesh,
    other: &'a EditMesh,
    links: &'a Links<'a>,
    /// How far each vertex goes to its new values.
    amounts: Vec<f32>,
}

/// A value that can be copied.
trait Copied: AttributeValue + PartialEq {
    /// What a value becomes.
    ///
    /// # Arguments
    ///
    /// * `new` - The one of the other mesh.
    /// * `mixing` - What to do with both.
    /// * `amount` - How far to go, from 0 to 1.
    fn mixed(self, new: Self, mixing: Mixing, amount: f32) -> Self;
}

impl Copied for bool {
    fn mixed(self, new: Self, _: Mixing, amount: f32) -> Self {
        if amount >= 0.5 { new } else { self }
    }
}

macro_rules! copied {
    ($($type:ty),*) => {
        $(impl Copied for $type {
            fn mixed(self, new: Self, mixing: Mixing, amount: f32) -> Self {
                let end = match mixing {
                    Mixing::Replace => new,
                    Mixing::Add => self + new,
                    Mixing::Subtract => self - new,
                    Mixing::Multiply => self * new,
                };
                self * (1.0 - amount) + end * amount
            }
        })*
    };
}

copied!(f32, Vec2, Vec3);

impl<'a> Sources<'a> {
    /// Gets ready to copy.
    ///
    /// # Arguments
    ///
    /// * `settings` - What to copy, and how.
    /// * `mesh` - The mesh to change.
    /// * `other` - The one that has the values.
    /// * `links` - What finds the elements.
    pub fn new(
        settings: &'a DataTransfer,
        mesh: &'a EditMesh,
        other: &'a EditMesh,
        links: &'a Links<'a>,
    ) -> Self {
        let strength = settings.strength.clamp(0.0, 1.0);
        let amounts = group_weights(mesh, &settings.group).into_iter();
        Self {
            settings,
            mesh,
            other,
            links,
            amounts: amounts.map(|weight| weight * strength).collect(),
        }
    }

    /// The mesh with everything that was asked for.
    ///
    /// # Errors
    ///
    /// Fails if elements are found by their number, and the meshes do not have as many.
    pub fn copy(&self) -> Result<EditMesh, ModifierError> {
        let wanted = self.settings;
        let mut copied = self.mesh.clone();
        self.numbers(&mut copied, wanted.creases, Domain::Vertex, names::CREASE)?;
        self.numbers(&mut copied, wanted.creases, Domain::Edge, names::CREASE)?;
        self.numbers(
            &mut copied,
            wanted.bevel_weights,
            Domain::Edge,
            names::BEVEL_WEIGHT,
        )?;
        copied.keep_normals(|copied| -> Result<(), ModifierError> {
            self.choices(copied, wanted.smooth_faces, Domain::Face, names::SMOOTH)?;
            self.choices(copied, wanted.sharp_edges, Domain::Edge, names::SHARP)
        })?;
        self.choices(&mut copied, wanted.seams, Domain::Edge, names::SEAM)?;
        if wanted.uvs {
            self.uvs(&mut copied)?;
        }
        if wanted.normals {
            self.normals(&mut copied)?;
        }
        if wanted.weights {
            self.weights(&mut copied)?;
        }
        Ok(copied)
    }

    /// Copies an attribute with a number, from 0 to 1.
    ///
    /// # Arguments
    ///
    /// * `copied` - The mesh to change.
    /// * `is_wanted` - Whether to do it.
    /// * `domain` - What has the numbers.
    /// * `name` - The name of the attribute.
    fn numbers(
        &self,
        copied: &mut EditMesh,
        is_wanted: bool,
        domain: Domain,
        name: &str,
    ) -> Result<(), ModifierError> {
        if is_wanted {
            self.attribute::<f32>(copied, domain, name)?;
        }
        let numbers = copied.values::<f32>(domain, name);
        if is_wanted && numbers.is_some() {
            let numbers = copied.values_mut::<f32>(domain, name).iter_mut();
            numbers.for_each(|number| *number = number.clamp(0.0, 1.0));
        }
        Ok(())
    }

    /// Copies an attribute that is a yes or a no.
    ///
    /// # Arguments
    ///
    /// * `copied` - The mesh to change.
    /// * `is_wanted` - Whether to do it.
    /// * `domain` - What has it.
    /// * `name` - The name of the attribute.
    fn choices(
        &self,
        copied: &mut EditMesh,
        is_wanted: bool,
        domain: Domain,
        name: &str,
    ) -> Result<(), ModifierError> {
        match is_wanted {
            true => self.attribute::<bool>(copied, domain, name),
            false => Ok(()),
        }
    }

    /// Copies an attribute, if one of the meshes has it.
    ///
    /// # Arguments
    ///
    /// * `copied` - The mesh to change.
    /// * `domain` - What has it.
    /// * `name` - Its name.
    fn attribute<T: Copied>(
        &self,
        copied: &mut EditMesh,
        domain: Domain,
        name: &str,
    ) -> Result<(), ModifierError> {
        let values = self.other.values::<T>(domain, name);
        if values.is_none() && copied.values::<T>(domain, name).is_none() {
            return Ok(());
        }
        let links = self.links.of(domain)?;
        let amounts = self.amounts(domain);
        let elements = copied.values_mut::<T>(domain, name).iter_mut();
        for ((old, link), amount) in elements.zip(&links).zip(amounts) {
            if *link != Mix::nothing() {
                let new = values.map_or(T::default(), |values| T::mix(values, link));
                *old = old.mixed(new, self.settings.mixing, amount);
            }
        }
        Ok(())
    }

    /// How far each element goes to its new values: as far as its vertices.
    ///
    /// # Arguments
    ///
    /// * `domain` - The kind of elements.
    fn amounts(&self, domain: Domain) -> Vec<f32> {
        let of = |vertex: u32| self.amounts[vertex as usize];
        match domain {
            Domain::Vertex => self.amounts.clone(),
            Domain::Edge => {
                let edges = self.mesh.edges().iter();
                edges.map(|[a, b]| of(*a).midpoint(of(*b))).collect()
            }
            Domain::Face => {
                let faces = self.mesh.faces();
                let average =
                    |face: usize, sum: f32| if face == 0 { 0.0 } else { sum / face as f32 };
                faces
                    .map(|face| average(face.len(), face.vertices().map(of).sum()))
                    .collect()
            }
            Domain::Corner => self.mesh.corner_vertices().into_iter().map(of).collect(),
        }
    }

    /// Copies all the texture coordinates.
    ///
    /// # Arguments
    ///
    /// * `copied` - The mesh to change.
    fn uvs(&self, copied: &mut EditMesh) -> Result<(), ModifierError> {
        let mut maps = self.other.uv_maps();
        maps.try_for_each(|map| self.attribute::<Vec2>(copied, Domain::Corner, map))
    }

    /// Copies the directions that light sees.
    ///
    /// # Arguments
    ///
    /// * `copied` - The mesh to change.
    fn normals(&self, copied: &mut EditMesh) -> Result<(), ModifierError> {
        let links = self.links.of(Domain::Corner)?;
        let others = self.other.corner_normals(&Topology::new(self.other));
        let topology = Topology::new(copied);
        let old = copied.corner_normals(&topology).into_iter();
        let amounts = self.amounts(Domain::Corner);
        let normals = (0..).zip(old.zip(&links).zip(amounts));
        let normals = normals.filter(|(_, ((_, link), _))| **link != Mix::nothing());
        let normals = normals.map(|(corner, ((old, link), amount))| {
            let new = Vec3::mix(&others, link).normalize_or(old);
            let mixed = old.mixed(new, self.settings.mixing, amount);
            (corner, Some(mixed.normalize_or(old)))
        });
        copied.set_normals(&topology, normals);
        Ok(())
    }

    /// Copies all the groups of vertices.
    ///
    /// # Arguments
    ///
    /// * `copied` - The mesh to change.
    fn weights(&self, copied: &mut EditMesh) -> Result<(), ModifierError> {
        let links = self.links.of(Domain::Vertex)?;
        let others = self.other.weights();
        for (group, name) in (0..).zip(others.groups()) {
            let weights = copied.weights();
            let old = weights.group(name);
            let old = |vertex| old.and_then(|group| weights.find(vertex, group));
            let vertices = (0..).zip(links.iter().zip(&self.amounts));
            let values = vertices.map(|(vertex, (link, amount))| {
                let old = old(vertex);
                let is_in = link
                    .parts()
                    .any(|(other, _)| others.find(other, group).is_some());
                if *link == Mix::nothing() || *amount == 0.0 || !is_in && old.is_none() {
                    return old;
                }
                let new = link.sum(|other| others.value(other as u32, group));
                let start = old.unwrap_or(0.0);
                let mixed = start.mixed(new, self.settings.mixing, *amount);
                Some(mixed.clamp(0.0, 1.0))
            });
            let weights = weights.with_group(name, values.collect::<Vec<_>>());
            copied
                .set_weights(weights)
                .map_err(|error| ModifierError::new(error.to_string()))?;
        }
        Ok(())
    }
}
