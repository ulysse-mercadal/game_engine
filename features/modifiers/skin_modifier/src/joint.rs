use glam::{Quat, Vec3};
use mesh_tools_types::{Around, hull};

/// Limbs that are closer to each other than this, in radians, do not come out of the same shape.
const LEAST_ANGLE: f32 = 0.05;
/// Two limbs that turn less than this make a bend. The others make a branch.
const SHARPEST_BEND: f32 = 1.4;
/// How much of an edge the shapes at each end of it can take.
const MOST_OF_EDGE: f32 = 0.45;
/// How far the sides of a shape stay from the plane of another one.
const APART: f32 = 0.95;

/// An edge as one of its ends sees it.
#[derive(Clone, Copy)]
pub struct Limb {
    /// Away from the vertex, of length 1.
    pub along: Vec3,
    pub length: f32,
    /// Across the limb, of length 1: towards the middle of a side of its skin.
    pub side: Vec3,
}

/// Four corners around a limb, that turn left for who sees the limb come.
pub type Ring<T> = [T; 4];

/// The skin around a vertex.
#[derive(Default)]
pub struct Joint {
    /// The corners, from the vertex.
    pub places: Vec<Vec3>,
    /// For each limb, the corners where its skin starts.
    pub rings: Vec<Ring<u32>>,
    /// The faces that close it.
    pub faces: Vec<Vec<u32>>,
    pub is_branch: bool,
}

impl Joint {
    /// Makes the skin around a vertex.
    ///
    /// # Arguments
    ///
    /// * `limbs` - Those that start there.
    /// * `radius` - From a limb to its skin.
    pub fn new(limbs: &[Limb], radius: f32) -> Self {
        let mut joint = Self {
            rings: vec![[0; 4]; limbs.len()],
            ..Self::default()
        };
        let [together, alone] = apart(limbs);
        alone
            .iter()
            .for_each(|limb| joint.end(limbs, *limb, radius));
        match together[..] {
            [] => joint.dot(radius),
            [limb] => joint.end(limbs, limb, radius),
            [one, other] if turn(&limbs[one], &limbs[other]) > SHARPEST_BEND => {
                joint.bend(limbs, [one, other], radius);
            }
            _ => joint.branch(limbs, &together, radius),
        }
        joint
    }

    /// Adds corners, and returns their numbers.
    ///
    /// # Arguments
    ///
    /// * `places` - Where they are.
    fn add(&mut self, places: Ring<Vec3>) -> Ring<u32> {
        places.map(|place| {
            self.places.push(place);
            self.places.len() as u32 - 1
        })
    }

    /// Closes a ring on the side of the vertex.
    ///
    /// # Arguments
    ///
    /// * `ring` - The ring.
    fn close(&mut self, ring: Ring<u32>) {
        self.faces.push(ring.into_iter().rev().collect());
    }

    /// Makes a cube.
    ///
    /// # Arguments
    ///
    /// * `radius` - Half of its size.
    fn dot(&mut self, radius: f32) {
        let low = self.add(ring(Vec3::Y, Vec3::X, -radius, radius));
        let high = self.add(ring(Vec3::Y, Vec3::X, radius, radius));
        self.close(low);
        self.faces.push(high.to_vec());
        self.faces.extend(tube(low, reversed(high)).map(Vec::from));
    }

    /// Starts a limb that comes from nothing. The skin goes behind the vertex.
    ///
    /// # Arguments
    ///
    /// * `limbs` - Those of the vertex.
    /// * `limb` - The number of the limb.
    /// * `radius` - From the limb to its skin.
    fn end(&mut self, limbs: &[Limb], limb: usize, radius: f32) {
        let Limb { along, side, .. } = limbs[limb];
        let ring = self.add(ring(along, side, -radius, radius));
        self.close(ring);
        self.rings[limb] = ring;
    }

    /// Links two limbs with a single ring, that is in the plane between them.
    ///
    /// # Arguments
    ///
    /// * `limbs` - Those of the vertex.
    /// * `both` - The numbers of the two limbs.
    /// * `radius` - From the limbs to their skin.
    fn bend(&mut self, limbs: &[Limb], both: [usize; 2], radius: f32) {
        let [one, other] = both.map(|limb| limbs[limb]);
        let plane = (one.along - other.along).normalize();
        let places = ring(one.along, one.side, 0.0, radius);
        let slide = |place: Vec3| place - one.along * place.dot(plane) / one.along.dot(plane);
        let ring = self.add(places.map(slide));
        self.rings[both[0]] = ring;
        self.rings[both[1]] = reversed(ring);
    }

    /// Removes the corners that no face has.
    ///
    /// # Arguments
    ///
    /// * `first` - The first corner to look at. Those before stay.
    fn remove_loose(&mut self, first: usize) {
        for corner in (first..self.places.len()).rev() {
            let number = corner as u32;
            if self.faces.iter().flatten().any(|used| *used == number) {
                continue;
            }
            self.places.remove(corner);
            let after = self.faces.iter_mut().flatten();
            let after = after.filter(|used| **used > number);
            after.for_each(|used| *used -= 1);
        }
    }

    /// Links limbs with the smallest convex shape around their rings. The rings are far enough from the
    /// vertex, or small enough, to be sides of this shape.
    ///
    /// # Arguments
    ///
    /// * `limbs` - Those of the vertex.
    /// * `together` - The numbers of the limbs to link.
    /// * `radius` - From the limbs to their skin.
    fn branch(&mut self, limbs: &[Limb], together: &[usize], radius: f32) {
        self.is_branch = true;
        let narrowest = |limb: &usize| {
            let others = together.iter().filter(|other| *other != limb);
            let turns = others.map(|other| turn(&limbs[*limb], &limbs[*other]));
            APART * (turns.fold(f32::MAX, f32::min) / 2.0).min(1.57).tan() / 2_f32.sqrt()
        };
        let widths: Vec<_> = together.iter().map(narrowest).collect();
        let far = widths
            .iter()
            .map(|width| radius / width)
            .fold(radius, f32::max);
        let shortest = together.iter().map(|limb| limbs[*limb].length);
        let far = far.min(shortest.fold(f32::MAX, f32::min) * MOST_OF_EDGE);
        let first = self.places.len();
        for (limb, width) in together.iter().zip(&widths) {
            let Limb { along, side, .. } = limbs[*limb];
            self.rings[*limb] = self.add(ring(along, side, far, radius.min(far * width)));
        }
        let rings = first..self.places.len();
        let along: Vec<_> = together.iter().map(|limb| limbs[*limb].along).collect();
        self.places
            .extend(back(&along, radius.min(far / 2.0)).into_iter().flatten());
        let around = sides(&self.places[first..], rings.len());
        match around {
            Some(sides) => {
                let numbers = |side: [u32; 3]| side.map(|corner| corner + first as u32).to_vec();
                self.faces.extend(sides.into_iter().map(numbers));
                self.remove_loose(rings.end);
            }
            None => {
                self.places.truncate(rings.end);
                together
                    .iter()
                    .for_each(|limb| self.close(self.rings[*limb]));
            }
        }
    }
}

/// The faces between two rings that look at each other, with the closest corners together.
///
/// # Arguments
///
/// * `rings` - The corners of both.
/// * `place` - Where a corner is.
pub fn link(rings: [Ring<u32>; 2], place: impl Fn(u32) -> Vec3) -> [Ring<u32>; 4] {
    let [one, other] = rings;
    let length = |shift: &usize| {
        let pairs = (0..4).map(|corner| [one[corner], other[(shift + 4 - corner) % 4]]);
        let lengths = pairs
            .map(|pair| pair.map(&place))
            .map(|[a, b]| a.distance(b));
        lengths.sum::<f32>()
    };
    let shifts = (0..4).min_by(|a, b| length(a).total_cmp(&length(b)));
    let shift = shifts.unwrap_or_default();
    tube(
        one,
        [0, 1, 2, 3].map(|corner| other[(corner + shift + 1) % 4]),
    )
}

/// The faces between two rings that look at each other. The first corner of one is linked to the last one
/// of the other.
///
/// # Arguments
///
/// * `one` - The first ring.
/// * `other` - The other one.
fn tube(one: Ring<u32>, other: Ring<u32>) -> [Ring<u32>; 4] {
    [0, 1, 2, 3].map(|corner| {
        let next = (corner + 1) % 4;
        [one[corner], one[next], other[3 - next], other[3 - corner]]
    })
}

/// A ring for a limb that goes the other way.
///
/// # Arguments
///
/// * `ring` - The ring.
fn reversed(mut ring: Ring<u32>) -> Ring<u32> {
    ring.reverse();
    ring
}

/// The corners of a square around a limb.
///
/// # Arguments
///
/// * `along` - Where the limb goes, of length 1.
/// * `side` - Towards the middle of a side of the square, of length 1.
/// * `far` - How far the square is along the limb.
/// * `radius` - Half of the size of the square.
fn ring(along: Vec3, side: Vec3, far: f32, radius: f32) -> Ring<Vec3> {
    let up = along.cross(side);
    let corners = [side + up, up - side, -side - up, side - up];
    corners.map(|corner| along * far + corner * radius)
}

/// How much a limb turns from another one, in radians.
///
/// # Arguments
///
/// * `one` - A limb.
/// * `other` - The other one.
fn turn(one: &Limb, other: &Limb) -> f32 {
    one.along.angle_between(other.along)
}

/// The numbers of the limbs that can be linked, then of those that are too close to one of these.
///
/// # Arguments
///
/// * `limbs` - The limbs.
fn apart(limbs: &[Limb]) -> [Vec<usize>; 2] {
    let mut together: Vec<usize> = Vec::new();
    let mut alone = Vec::new();
    for (index, limb) in limbs.iter().enumerate() {
        let is_far = |other: &usize| turn(limb, &limbs[*other]) > LEAST_ANGLE;
        match together.iter().all(is_far) {
            true => together.push(index),
            false => alone.push(index),
        }
    }
    [together, alone]
}

/// Corners behind limbs that all go to the same side, for their vertex to be inside of the skin.
///
/// # Arguments
///
/// * `limbs` - Where each limb goes, of length 1.
/// * `radius` - From the vertex to the skin.
fn back(limbs: &[Vec3], radius: f32) -> Option<Ring<Vec3>> {
    /// Limbs that turn less than this to the same side leave the vertex inside.
    const SAME_SIDE: f32 = 0.1;
    let along = limbs.iter().sum::<Vec3>().try_normalize()?;
    let is_open = limbs.iter().all(|limb| limb.dot(along) > SAME_SIDE);
    is_open.then(|| ring(-along, across(along), radius, radius))
}

/// A direction across another one, the same whichever side of an axis it is on.
///
/// # Arguments
///
/// * `along` - A direction of length 1.
pub fn across(along: Vec3) -> Vec3 {
    let axes = [Vec3::Z, Vec3::X, Vec3::Y];
    let farthest = axes.into_iter().min_by(|a, b| {
        let [a, b] = [a, b].map(|axis| (axis.dot(along).abs() * 1e3).round());
        a.total_cmp(&b)
    });
    farthest.unwrap_or(Vec3::Z).reject_from(along).normalize()
}

/// The side of a limb that comes from another one, without a twist between them.
///
/// # Arguments
///
/// * `from` - Where the first limb goes, of length 1.
/// * `to` - Where the other one goes, of length 1.
/// * `side` - The side of the first limb.
pub fn carried(from: Vec3, to: Vec3, side: Vec3) -> Vec3 {
    let side = Quat::from_rotation_arc(from, to) * side;
    side.reject_from(to).normalize()
}

/// The triangles around points, without those of the rings. `None` if a ring is not a side of the shape.
///
/// # Arguments
///
/// * `places` - The points. The rings are first.
/// * `ringed` - How many of them are in rings.
fn sides(places: &[Vec3], ringed: usize) -> Option<Vec<[u32; 3]>> {
    let Around::Solid(sides) = hull(places) else {
        return None;
    };
    let ring = |corner: u32| corner as usize / 4;
    let is_ring = |side: &[u32; 3]| {
        let is_same = side.iter().all(|corner| ring(*corner) == ring(side[0]));
        is_same && (side[0] as usize) < ringed
    };
    let (rings, others): (Vec<_>, Vec<_>) = sides.into_iter().partition(is_ring);
    (rings.len() == ringed / 2).then_some(others)
}
