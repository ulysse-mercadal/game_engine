use crate::area::{Area, Outline};
use crate::outline_loops::{area, loops_of};
use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use edit_mesh_types::{Domain, EditMesh};
use glam::{Affine3A, Quat, Vec2, Vec3, Vec3A};
use mesh_volumes_types::{Volumes, combined};

/// The closest that a volume starts from the eye, as a part of how far it goes.
const NEAREST: f32 = 1e-3;

/// How much further than the mesh a volume goes, as a part of its depth.
const BEYOND: f32 = 0.01;

/// How much a surface has to face the user for an outline to be laid on it.
const LEAST_FACING: f32 = 0.05;

/// Where the user started to draw, on the surface.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq)]
#[reflect(Default)]
pub struct AreaStart {
    pub place: Vec3,
    /// Where the surface looks there.
    pub normal: Vec3,
    /// How far in front of it and behind it to go, for what is only done around it, in meters.
    pub reach: f32,
}

/// How an outline becomes a volume.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AreaForm {
    /// Without it, the start is in the middle of the mesh and faces the user.
    pub start: Option<AreaStart>,
    /// Whether it goes straight. Otherwise it gets wider with the distance, as what the user sees.
    pub is_straight: bool,
    /// Whether the outline is laid on the surface where the user started. It then goes straight along its normal.
    pub is_on_surface: bool,
    /// Whether it stops at the reach of the start. Otherwise it goes through the whole mesh.
    pub is_short: bool,
    /// Whether it is around all that the user sees, and not only what they drew.
    pub is_everywhere: bool,
}

/// Why an outline has no volume.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoVolume {
    /// There is nothing in it, or nothing to go through.
    Empty,
    /// The user sees the surface where it is laid from its side.
    FromItsSide,
}

/// An outline and a mesh as something sees them, toward -Z.
struct Seen {
    /// The points of the outline, or the ends of the line.
    points: Vec<Vec2>,
    /// The corners of a box around the mesh, and the same ones on the other sides of the symmetry.
    corners: Vec<Vec3>,
    /// How far the volume starts and ends.
    depths: [f32; 2],
    is_flat: bool,
    /// Goes back to what the user sees.
    to_eye: Affine3A,
}

/// The surface where the user started, as they see it.
struct Ground {
    place: Vec3,
    normal: Vec3,
    /// How far around it to go. `None` to go through the whole mesh.
    reach: Option<f32>,
}

impl Area {
    /// Closed volumes that have what is in the outline, one for each side of the symmetry.
    ///
    /// # Arguments
    ///
    /// * `mesh` - What they go through.
    /// * `form` - What they are like.
    ///
    /// # Errors
    ///
    /// Fails if they would have nothing, or if the outline cannot be laid on the surface.
    pub fn volumes(&self, mesh: &EditMesh, form: &AreaForm) -> Result<Vec<EditMesh>, NoVolume> {
        if mesh.count(Domain::Vertex) == 0 {
            return Err(NoVolume::Empty);
        }
        let (seen, ground) = self.seen(mesh, form);
        let seen = match form.is_on_surface {
            true => seen.laid(&ground).ok_or(NoVolume::FromItsSide)?,
            false if form.is_straight => seen.straight(-ground.place.z),
            false => seen,
        };
        let outline = match (&self.outline, form.is_everywhere) {
            (_, true) => seen.everywhere(),
            (Outline::Loop(_), _) => seen.points.clone(),
            (Outline::Line { is_limited, .. }, _) => seen.beside_line(*is_limited),
        };
        let volume = seen.volume(&outline).ok_or(NoVolume::Empty)?;
        let sides = self.sides.iter();
        Ok(sides
            .map(|side| volume.placed(side.to_mesh * seen.to_eye))
            .collect())
    }

    /// Where the outline and the mesh are for the user, and the surface where they started.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `form` - What is made from it.
    fn seen(&self, mesh: &EditMesh, form: &AreaForm) -> (Seen, Ground) {
        let far = Vec3::splat(f32::INFINITY);
        let places = mesh.positions().iter();
        let [low, high] = places.fold([far, -far], |[low, high], place| {
            [low.min(*place), high.max(*place)]
        });
        let corner = |index: usize| {
            let axis = |axis: usize| [low, high][index >> axis & 1][axis];
            Vec3::from([0, 1, 2].map(axis))
        };
        let sides = self.sides.iter();
        let corners = sides
            .flat_map(|side| (0..8).map(move |index| side.to_eye.transform_point3(corner(index))));
        let corners: Vec<_> = corners.collect();
        let first = self.sides.first();
        let to_eye = first.map_or(Affine3A::IDENTITY, |side| side.to_eye);
        let start = form.start.unwrap_or_else(|| AreaStart {
            place: (low + high) / 2.0,
            normal: to_eye.matrix3.transpose() * Vec3::Z,
            reach: 0.0,
        });
        let normal = to_eye.matrix3.inverse().transpose() * Vec3A::from(start.normal);
        let ground = Ground {
            place: to_eye.transform_point3(start.place),
            normal: Vec3::from(normal).normalize_or(Vec3::Z),
            reach: Some(start.reach).filter(|reach| form.is_short && *reach > 0.0),
        };
        let mut depths = depths(&corners, -ground.place.z, ground.reach);
        if !self.is_flat {
            depths[1] = depths[1].max(f32::MIN_POSITIVE);
            depths[0] = depths[0].max(depths[1] * NEAREST);
        }
        let seen = Seen {
            points: match &self.outline {
                Outline::Loop(points) => points.clone(),
                Outline::Line { ends, .. } => ends.to_vec(),
            },
            corners,
            depths,
            is_flat: self.is_flat,
            to_eye: Affine3A::IDENTITY,
        };
        (seen, ground)
    }
}

impl Seen {
    /// The same without perspective, with the outline as large as it is at a depth.
    ///
    /// # Arguments
    ///
    /// * `depth` - The depth.
    fn straight(mut self, depth: f32) -> Self {
        if !self.is_flat {
            let depth = depth.clamp(self.depths[0], self.depths[1]);
            self.points.iter_mut().for_each(|point| *point *= depth);
            self.is_flat = true;
        }
        self
    }

    /// The same for something that looks straight at a surface, with the outline on it. `None` if the user sees this
    /// surface from its side.
    ///
    /// # Arguments
    ///
    /// * `ground` - The surface.
    fn laid(self, ground: &Ground) -> Option<Self> {
        let ahead = match self.is_flat {
            true => Vec3::NEG_Z,
            false => ground.place,
        };
        let normal = ground.normal * -ground.normal.dot(ahead).signum();
        let turn = Affine3A::from_quat(Quat::from_rotation_arc(normal, Vec3::Z));
        let to_ground = turn * Affine3A::from_translation(-ground.place);
        let points = self.points.iter().map(|point| {
            let (origin, way) = match self.is_flat {
                true => (point.extend(0.0), Vec3::NEG_Z),
                false => (Vec3::ZERO, point.extend(-1.0).normalize()),
            };
            let facing = -way.dot(normal);
            let distance = (origin - ground.place).dot(normal) / facing;
            let is_seen = facing > LEAST_FACING && (self.is_flat || distance > 0.0);
            is_seen.then(|| {
                to_ground
                    .transform_point3(origin + way * distance)
                    .truncate()
            })
        });
        let points = points.collect::<Option<_>>()?;
        let corners = self.corners.iter();
        let corners: Vec<_> = corners
            .map(|corner| to_ground.transform_point3(*corner))
            .collect();
        Some(Self {
            points,
            depths: depths(&corners, 0.0, ground.reach),
            corners,
            is_flat: true,
            to_eye: to_ground.inverse(),
        })
    }

    /// A length that goes from the first point of the outline to beyond the mesh.
    fn far(&self) -> f32 {
        let start = self.points[0];
        let corners = self.corners.iter().map(|corner| match self.is_flat {
            true => corner.truncate(),
            false => corner.truncate() / (-corner.z).max(self.depths[0]),
        });
        let points = corners.chain(self.points.iter().copied());
        points
            .map(|point| point.distance(start))
            .fold(0.0, f32::max)
            * 2.0
    }

    /// The points around the whole mesh.
    fn everywhere(&self) -> Vec<Vec2> {
        let far = self.far();
        let ways = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
        ways.map(|way| self.points[0] + Vec2::from(way) * far)
            .to_vec()
    }

    /// The points around what is on the right of the line. They go further than the mesh.
    ///
    /// # Arguments
    ///
    /// * `is_limited` - Whether it stops at the ends of the line.
    fn beside_line(&self, is_limited: bool) -> Vec<Vec2> {
        let [start, end] = [self.points[0], self.points[1]];
        let way = (end - start).normalize_or(Vec2::X);
        let far = self.far();
        let [start, end] = match is_limited {
            true => [start, end],
            false => [start - way * far, end + way * far],
        };
        let right = -way.perp() * far;
        vec![start, end, end + right, start + right]
    }

    /// The volume behind an outline. `None` if it is empty.
    ///
    /// # Arguments
    ///
    /// * `outline` - Its points. What it goes around twice is not in the volume.
    fn volume(&self, outline: &[Vec2]) -> Option<EditMesh> {
        let mut volume: Option<EditMesh> = None;
        for part in loops_of(outline) {
            let own = self.prism(&part.points)?;
            volume = Some(match volume {
                None => own,
                Some(volume) => {
                    let both = volume.joined(&own, Affine3A::IDENTITY);
                    let count = volume.count(Domain::Face) as u32;
                    match part.depth % 2 {
                        0 => both,
                        _ => combined(&both, count, Volumes::Difference).ok()?,
                    }
                }
            });
        }
        volume
    }

    /// The volume behind a loop that does not cross itself. `None` if it has no face.
    ///
    /// # Arguments
    ///
    /// * `points` - The points of the loop.
    fn prism(&self, points: &[Vec2]) -> Option<EditMesh> {
        let count = points.len() as u32;
        let mut points = points.to_vec();
        if area(&points) < 0.0 {
            points.reverse();
        }
        let sides = (0..count).map(|corner| {
            let next = (corner + 1) % count;
            vec![corner, corner + count, next + count, next]
        });
        let front = (0..count).collect();
        let back = (count..2 * count).rev().collect();
        let faces: Vec<_> = sides.chain([front, back]).collect();
        let places = self.depths.into_iter().flat_map(|depth| {
            let width = if self.is_flat { 1.0 } else { depth };
            points
                .iter()
                .map(move |point| (*point * width).extend(-depth))
        });
        EditMesh::new(places.collect(), &faces, &[]).ok()
    }
}

/// How far a volume starts and ends.
///
/// # Arguments
///
/// * `corners` - Around the mesh.
/// * `middle` - Where the user started.
/// * `reach` - How far around it to go. `None` to go through the whole mesh.
fn depths(corners: &[Vec3], middle: f32, reach: Option<f32>) -> [f32; 2] {
    if let Some(reach) = reach {
        return [middle - reach, middle + reach];
    }
    let ends = [f32::INFINITY, f32::NEG_INFINITY];
    let depths = corners.iter().map(|corner| -corner.z);
    let [low, high] = depths.fold(ends, |[low, high], it| [low.min(it), high.max(it)]);
    let room = ((high - low) * BEYOND).max(f32::MIN_POSITIVE);
    [low - room, high + room]
}
