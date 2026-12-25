use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use edit_mesh_types::{Domain, EditMesh, Topology, names};
use glam::Vec3;
use std::collections::HashMap;

/// How a face counts for the light on its corners.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum FaceWeight {
    /// Large faces count more.
    #[default]
    Area,
    /// Faces count more where their corner is open.
    Angle,
    /// Both at once.
    AreaAndAngle,
}

/// How much the user wants a face to count for the light.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[reflect(Default)]
pub enum FaceStrength {
    /// Only when there is nothing stronger around the vertex.
    Weak,
    #[default]
    Medium,
    /// The others do not count beside it.
    Strong,
}

impl FaceStrength {
    /// The one of a face.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `face` - The face.
    pub fn of(mesh: &EditMesh, face: u32) -> Self {
        match mesh.value::<i32>(Domain::Face, names::STRENGTH, face) {
            ..0 => Self::Weak,
            0 => Self::Medium,
            1.. => Self::Strong,
        }
    }

    /// The number that a mesh keeps for its faces, under [`names::STRENGTH`].
    pub fn number(self) -> i32 {
        match self {
            Self::Weak => -1,
            Self::Medium => 0,
            Self::Strong => 1,
        }
    }
}

/// How the direction that light sees is made from the faces around a vertex.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeightedNormals {
    pub by: FaceWeight,
    /// How much more a face counts than the one with the next lower number, beside this number. 1 only
    /// looks at the numbers, as does what is not above 0, and below 1 the lowest numbers count more.
    pub ratio: f32,
    /// Faces whose numbers are closer than this count the same.
    pub closer_than: f32,
    /// Light still stops at sharp edges and at flat faces.
    pub keeps_sharp: bool,
    /// Looks at the strength that the user gave to the faces.
    pub uses_strength: bool,
}

impl WeightedNormals {
    /// The direction at each corner of a mesh.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `topology` - The topology of `mesh`.
    pub fn of(&self, mesh: &EditMesh, topology: &Topology) -> Vec<Vec3> {
        let parts = match self.keeps_sharp {
            true => mesh.smooth_parts(topology),
            false => mesh.corner_vertices(),
        };
        let faces = 0..mesh.count(Domain::Face) as u32;
        let faces: Vec<_> = faces.map(|face| mesh.face_area_normal(face)).collect();
        let mut around: HashMap<u32, Vec<u32>> = HashMap::new();
        for (corner, part) in (0..).zip(&parts) {
            around.entry(*part).or_default().push(corner);
        }
        let normals = around.into_iter();
        let normals = normals.map(|(part, corners)| {
            let normal = self.mean(mesh, topology, &faces, corners);
            (part, normal)
        });
        let normals: HashMap<_, _> = normals.collect();
        parts.iter().map(|part| normals[part]).collect()
    }

    /// The direction for corners that share it.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `topology` - The topology of `mesh`.
    /// * `faces` - The direction of each face, with a length of twice its area.
    /// * `corners` - The corners.
    fn mean(
        &self,
        mesh: &EditMesh,
        topology: &Topology,
        faces: &[Vec3],
        corners: Vec<u32>,
    ) -> Vec3 {
        let strength = |corner: &u32| FaceStrength::of(mesh, topology.corner_face(*corner));
        let strongest = corners.iter().map(strength).max();
        let counts = |corner: &u32| !self.uses_strength || Some(strength(corner)) == strongest;
        let faces = corners.into_iter().filter(counts).map(|corner| {
            let normal = faces[topology.corner_face(corner) as usize];
            let area = normal.length() / 2.0;
            let angle = mesh.corner_angle(topology, corner);
            let number = match self.by {
                FaceWeight::Area => area,
                FaceWeight::Angle => angle,
                FaceWeight::AreaAndAngle => area * angle,
            };
            (number, normal.normalize_or_zero())
        });
        let mut faces: Vec<_> = faces.collect();
        let ratio = match self.ratio > 0.0 && self.ratio.is_finite() {
            true => self.ratio,
            false => 1.0,
        };
        faces.sort_by(|a, b| match ratio < 1.0 {
            true => a.0.total_cmp(&b.0),
            false => b.0.total_cmp(&a.0),
        });
        let mut level = faces.first().map_or(0.0, |(number, _)| *number);
        let (mut weight, mut sum) = (1.0, Vec3::ZERO);
        for (number, normal) in faces {
            if (level - number).abs() > self.closer_than {
                level = number;
                weight /= ratio.max(1.0 / ratio);
            }
            sum += normal * number * weight;
        }
        sum.normalize_or_zero()
    }
}
