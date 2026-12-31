use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use engine_api::Assets;
use engine_api::ecs::Component;
use glam::{Affine3A, Mat3A, Vec3, Vec3A};
use scene_types::{Mesh, Vertex};

/// Bends the mesh of the entity along with bones. The mesh needs [`Influences`] with the same
/// name.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "skeleton.skin")]
pub struct Skin {
    /// Name of the [`Skeleton`]. An object with a [`Binding`] does not need one.
    pub skeleton: String,
}

/// The bones that the user attached the mesh of the entity to, as they were then. It takes the
/// place of the [`Skeleton`] of a file.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "skeleton.binding")]
pub struct Binding {
    pub bones: Vec<SkeletonBone>,
}

/// The bones that a mesh was made for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Skeleton {
    pub bones: Vec<SkeletonBone>,
}

engine_api::asset!(Skeleton, "skeleton.skeleton");

#[derive(Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Default)]
pub struct SkeletonBone {
    /// Of its [`Bone`](crate::Bone).
    pub name: String,
    /// From the mesh to the bone, when nothing is bent.
    pub from_mesh: Affine3A,
}

impl Skeleton {
    /// The bones that bend an object, in the order that its influences expect. `None` if they are
    /// not known.
    ///
    /// # Arguments
    ///
    /// * `assets` - Where the skeletons of the files are.
    /// * `skin` - The one of the object.
    /// * `binding` - The one of the object, if it has one.
    /// * `influences` - What the bones do to its mesh.
    pub fn of(
        assets: &Assets,
        skin: &Skin,
        binding: Option<&Binding>,
        influences: &Influences,
    ) -> Option<Self> {
        let bones = match binding {
            Some(binding) => &binding.bones,
            None => &assets.get::<Self>(&skin.skeleton)?.bones,
        };
        let Some(names) = &influences.names else {
            return Some(Self {
                bones: bones.clone(),
            });
        };
        let bones = names.iter().map(|name| {
            let known = bones.iter().find(|bone| bone.name == *name);
            known.cloned().unwrap_or_default()
        });
        Some(Self {
            bones: bones.collect(),
        })
    }

    /// How each bone moves the vertices, in the space of the mesh. `None` if the mesh
    /// is flat, since nothing can be placed in it.
    ///
    /// # Arguments
    ///
    /// * `mesh` - Where the mesh is in the world.
    /// * `places` - Where the bones are in the world, one for each bone of the skeleton and
    ///   in the same order. `None` for one that is missing, which leaves its vertices where
    ///   they are.
    pub fn moves(
        &self,
        mesh: &Affine3A,
        places: impl Iterator<Item = Option<Affine3A>>,
    ) -> Option<Vec<Affine3A>> {
        let to_mesh = mesh.inverse();
        let moves = self.bones.iter().zip(places).map(|(bone, place)| {
            place.map_or(Affine3A::IDENTITY, |place| to_mesh * place * bone.from_mesh)
        });
        let moves: Vec<_> = moves.collect();
        moves.iter().all(Affine3A::is_finite).then_some(moves)
    }
}

/// How much bones pull each vertex of the mesh that has the same name.
#[derive(Clone, Debug, PartialEq)]
pub struct Influences {
    all: Vec<Influence>,
    /// The bones that they are about. `None` for those of the [`Skeleton`], in the same order.
    names: Option<Vec<String>>,
}

engine_api::asset!(Influences, "skeleton.influences");

/// The four bones that pull a vertex the most, as positions in the [`Skeleton`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Influence {
    pub bones: [u32; 4],
    /// Their sum is 1, or 0 for a vertex that does not move.
    pub weights: [f32; 4],
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("the mesh has {vertices} vertices, but bones pull {influences}")]
pub struct InfluencesError {
    pub vertices: usize,
    pub influences: usize,
}

impl Influence {
    /// Keeps the four strongest bones. Their weights then add up to one, or stay at
    /// zero if there is no bone left.
    ///
    /// # Arguments
    ///
    /// * `all` - The bones with their weights. Those whose weight is not finite or not
    ///   above zero are left out.
    pub fn new(all: impl IntoIterator<Item = (u32, f32)>) -> Self {
        let is_useful = |(_, weight): &(u32, f32)| weight.is_finite() && *weight > 0.0;
        let mut all: Vec<_> = all.into_iter().filter(is_useful).collect();
        all.sort_by(|(_, a), (_, b)| b.total_cmp(a));
        all.truncate(4);
        let sum: f32 = all.iter().map(|(_, weight)| weight).sum();
        let mut influence = Self::default();
        for (slot, (bone, weight)) in all.into_iter().enumerate() {
            influence.bones[slot] = bone;
            influence.weights[slot] = weight / sum;
        }
        influence
    }

    /// The bones that pull, and how much.
    pub fn pulls(&self) -> impl Iterator<Item = (u32, f32)> + '_ {
        let pulls = self.bones.into_iter().zip(self.weights);
        pulls.filter(|(_, weight)| *weight > 0.0)
    }

    /// The move of a vertex that the bones pull. What nothing pulls stays where it is.
    ///
    /// # Arguments
    ///
    /// * `moves` - Those of the bones, in the space of the mesh.
    pub fn blend(&self, moves: &[Affine3A]) -> Affine3A {
        let mut matrix = Mat3A::ZERO;
        let mut translation = Vec3A::ZERO;
        let mut total = 0.0;
        for (bone, weight) in self.pulls() {
            if let Some(moved) = moves.get(bone as usize) {
                matrix += moved.matrix3 * weight;
                translation += moved.translation * weight;
                total += weight;
            }
        }
        matrix += Mat3A::IDENTITY * (1.0 - total);
        Affine3A {
            matrix3: matrix,
            translation,
        }
    }
}

impl Influences {
    /// What pulls the vertices of a mesh, by the position of the bones in the skeleton.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `influences` - What pulls each vertex.
    ///
    /// # Errors
    ///
    /// Fails if there is not one for each vertex.
    pub fn new(mesh: &Mesh, influences: Vec<Influence>) -> Result<Self, InfluencesError> {
        Self::check(mesh, influences, None)
    }

    /// The same for bones that are known by their name, whatever the skeleton is.
    ///
    /// # Arguments
    ///
    /// * `mesh` - What the bones pull.
    /// * `influences` - One for each vertex, with positions in `names`.
    /// * `names` - The bones.
    ///
    /// # Errors
    ///
    /// If there is not one influence for each vertex.
    pub fn of_names(
        mesh: &Mesh,
        influences: Vec<Influence>,
        names: Vec<String>,
    ) -> Result<Self, InfluencesError> {
        Self::check(mesh, influences, Some(names))
    }

    /// Checks that there is one for each vertex.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `all` - What pulls each vertex.
    /// * `names` - The names of the bones, if they are found by name.
    fn check(
        mesh: &Mesh,
        all: Vec<Influence>,
        names: Option<Vec<String>>,
    ) -> Result<Self, InfluencesError> {
        let influences = Self { all, names };
        match influences.fits(mesh) {
            true => Ok(influences),
            false => Err(InfluencesError {
                vertices: mesh.vertices().len(),
                influences: influences.all.len(),
            }),
        }
    }

    /// What pulls each vertex.
    pub fn all(&self) -> &[Influence] {
        &self.all
    }

    /// The bones that they are about, if they are not simply those of the [`Skeleton`].
    pub fn names(&self) -> Option<&[String]> {
        self.names.as_deref()
    }

    /// Whether it was made for this mesh, which may have been replaced since.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    pub fn fits(&self, mesh: &Mesh) -> bool {
        self.all.len() == mesh.vertices().len()
    }

    /// The lowest and highest corners around the vertices that each bone pulls, then around
    /// those that nothing pulls.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh that it was made for.
    /// * `bones` - How many bones there are.
    pub fn boxes(&self, mesh: &Mesh, bones: usize) -> Vec<Option<[Vec3; 2]>> {
        let mut boxes: Vec<Option<[Vec3; 2]>> = vec![None; bones + 1];
        for (influence, vertex) in self.all.iter().zip(mesh.vertices()) {
            let point = Vec3::from(vertex.position);
            let pulls = influence
                .pulls()
                .map(|(bone, _)| (bone as usize).min(bones));
            let still = influence.pulls().next().is_none().then_some(bones);
            for bone in pulls.chain(still) {
                let [low, high] = boxes[bone].get_or_insert([point, point]);
                *low = low.min(point);
                *high = high.max(point);
            }
        }
        boxes
    }

    /// The corners around the bent mesh. It can be a little larger. `None` if there is
    /// no vertex.
    ///
    /// # Arguments
    ///
    /// * `boxes` - What [`boxes`](Self::boxes) gave.
    /// * `moves` - How each bone moves the vertices.
    pub fn bounds(boxes: &[Option<[Vec3; 2]>], moves: &[Affine3A]) -> Option<[Vec3; 2]> {
        let corners = boxes.iter().enumerate().flat_map(|(bone, corners)| {
            let moved = moves.get(bone).copied().unwrap_or(Affine3A::IDENTITY);
            let corners = corners.iter().flat_map(|[low, high]| {
                (0..8).map(move |corner| {
                    let pick = |axis: usize| match corner >> axis & 1 {
                        0 => low[axis],
                        _ => high[axis],
                    };
                    Vec3::new(pick(0), pick(1), pick(2))
                })
            });
            corners.map(move |corner| moved.transform_point3(corner))
        });
        let corners = corners.map(|corner| [corner, corner]);
        corners.reduce(|[low, high], [corner, _]| [low.min(corner), high.max(corner)])
    }

    /// The mesh once bent, for who needs it without a graphics card. `None` if a
    /// triangle uses a vertex that has no influence, which can happen if the mesh was
    /// replaced by one with more vertices.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `moves` - How each bone moves the vertices.
    pub fn bend(&self, mesh: &Mesh, moves: &[Affine3A]) -> Option<Mesh> {
        let vertices = mesh.vertices().iter().zip(&self.all);
        let vertices = vertices.map(|(vertex, influence)| {
            let moved = influence.blend(moves);
            let normal = turn_normal(&moved.matrix3, Vec3::from(vertex.normal));
            Vertex {
                position: moved.transform_point3(vertex.position.into()).to_array(),
                normal: normal.to_array(),
                ..*vertex
            }
        });
        Mesh::new(vertices.collect(), mesh.indices().to_vec()).ok()
    }
}

/// The direction of a normal once its surface moved. It stays at a right angle even if
/// the matrix stretches.
///
/// # Arguments
///
/// * `matrix` - How the surface moves.
/// * `normal` - The normal.
fn turn_normal(matrix: &Mat3A, normal: Vec3) -> Vec3 {
    let [x, y, z] = [matrix.x_axis, matrix.y_axis, matrix.z_axis];
    let turned = y.cross(z) * normal.x + z.cross(x) * normal.y + x.cross(y) * normal.z;
    let side = if x.dot(y.cross(z)) < 0.0 { -1.0 } else { 1.0 };
    (Vec3::from(turned) * side).normalize_or_zero()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_strongest_bones_are_kept() {
        let influence = Influence::new((0..6).map(|bone| (bone, bone as f32)));
        assert_eq!(influence.bones, [5, 4, 3, 2]);
        assert!((influence.weights.iter().sum::<f32>() - 1.0).abs() < 1e-6);
        assert_eq!(
            Influence::new([(3, 0.0), (1, f32::NAN)]),
            Influence::default()
        );
    }

    /// The top follows the bone, and nothing pulls the bottom.
    #[test]
    fn vertices_follow_their_bones() {
        let mesh = Mesh::cuboid(Vec3::ONE);
        let influences = mesh
            .vertices()
            .iter()
            .map(|vertex| Influence::new([(0, vertex.position[1] + 0.5)]));
        let influences = Influences::new(&mesh, influences.collect()).unwrap();
        let moves = [Affine3A::from_translation(Vec3::X * 2.0)];
        let bent = influences.bend(&mesh, &moves).unwrap();
        let bounds = [Vec3::splat(-0.5), Vec3::new(2.5, 0.5, 0.5)];
        assert_eq!(bent.bounds(), Some(bounds));
        let boxes = influences.boxes(&mesh, 1);
        assert_eq!(Influences::bounds(&boxes, &moves), Some(bounds));
        assert!(Influences::new(&mesh, Vec::new()).is_err());
    }

    #[test]
    fn influences_can_name_their_bones() {
        let bone = |name: &str, x: f32| SkeletonBone {
            name: name.to_owned(),
            from_mesh: Affine3A::from_translation(Vec3::X * x),
        };
        let binding = Binding {
            bones: vec![bone("hip", 1.0), bone("leg", 2.0)],
        };
        let mesh = Mesh::cuboid(Vec3::ONE);
        let all = vec![Influence::default(); mesh.vertices().len()];
        let names = ["leg", "gone", "hip"].map(str::to_owned).to_vec();
        let named = Influences::of_names(&mesh, all.clone(), names).unwrap();
        let assets = Assets::default();
        let of = |influences: &Influences, binding: Option<&Binding>| {
            Skeleton::of(&assets, &Skin::default(), binding, influences)
        };
        let expected = vec![bone("leg", 2.0), SkeletonBone::default(), bone("hip", 1.0)];
        assert_eq!(of(&named, Some(&binding)).unwrap().bones, expected);
        let plain = Influences::new(&mesh, all).unwrap();
        assert_eq!(of(&plain, Some(&binding)).unwrap().bones, binding.bones);
        assert_eq!(of(&plain, None), None);
    }

    #[test]
    fn a_skeleton_at_rest_changes_nothing() {
        let bone = Affine3A::from_translation(Vec3::new(1.0, 2.0, 3.0));
        let mesh = Affine3A::from_scale(Vec3::splat(2.0));
        let skeleton = Skeleton {
            bones: vec![SkeletonBone {
                name: "bone".to_owned(),
                from_mesh: bone.inverse() * mesh,
            }],
        };
        let moves = skeleton.moves(&mesh, [Some(bone)].into_iter()).unwrap();
        assert!(moves[0].abs_diff_eq(Affine3A::IDENTITY, 1e-6));
        let flat = Affine3A::from_scale(Vec3::ZERO);
        assert_eq!(skeleton.moves(&flat, [Some(bone)].into_iter()), None);
    }
}
