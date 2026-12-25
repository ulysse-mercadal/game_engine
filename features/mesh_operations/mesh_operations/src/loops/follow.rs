use edit_mesh_types::EditMesh;
use glam::Vec3;

const MOST_STEPS: usize = 1000;
/// How much of the first error may stay.
const PRECISION: f64 = 1e-10;

/// How far vertices move when others pull them along the edges, as a net that is stretched: each one
/// moves as those around it, the closest ones more. Those that nothing pulls do not move.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `edges` - The edges that pull.
/// * `known` - How far each vertex moves, if it is known.
pub fn follow(mesh: &EditMesh, edges: &[u32], known: &[Option<Vec3>]) -> Vec<Vec3> {
    let net = Net::new(mesh, edges, known);
    let mut moves: Vec<_> = known.iter().map(|it| it.unwrap_or_default()).collect();
    let mut left: Vec<_> = net.pull(&moves).into_iter().map(|it| -it).collect();
    let mut way = net.eased(&left);
    let mut error = dot(&left, &way);
    let enough = error * PRECISION;
    for _ in 0..MOST_STEPS {
        if error <= enough {
            break;
        }
        let pull = net.pull(&way);
        let far = (error / dot(&way, &pull)) as f32;
        if !far.is_finite() {
            break;
        }
        add(&mut moves, &way, far);
        add(&mut left, &pull, -far);
        let eased = net.eased(&left);
        let next = dot(&left, &eased);
        let kept = (next / error) as f32;
        error = next;
        for (way, eased) in way.iter_mut().zip(eased) {
            *way = *way * kept + eased;
        }
    }
    moves
}

/// The edges between vertices, with how much each one pulls.
struct Net {
    links: Vec<([usize; 2], f32)>,
    /// How much everything pulls each vertex, or 0 if it does not move with the others.
    pulls: Vec<f32>,
}

impl Net {
    /// Links vertices.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `edges` - The edges that pull.
    /// * `known` - How far each vertex moves, if it is known.
    fn new(mesh: &EditMesh, edges: &[u32], known: &[Option<Vec3>]) -> Self {
        let ends = edges.iter().map(|edge| mesh.edges()[*edge as usize]);
        let length = |[a, b]: [u32; 2]| mesh.position(a).distance(mesh.position(b));
        let mean = ends.clone().map(length).sum::<f32>() / edges.len().max(1) as f32;
        let shortest = (mean * 1e-3).max(f32::MIN_POSITIVE);
        let links = ends.map(|ends| {
            let pull = mean / length(ends).max(shortest);
            (ends.map(|end| end as usize), pull)
        });
        let links: Vec<_> = links.collect();
        let mut pulls = vec![0.0; known.len()];
        for ([a, b], pull) in &links {
            pulls[*a] += pull;
            pulls[*b] += pull;
        }
        for (pull, known) in pulls.iter_mut().zip(known) {
            if known.is_some() {
                *pull = 0.0;
            }
        }
        Self { links, pulls }
    }

    /// How hard edges pull each vertex back. It is 0 for those that do not move with the others.
    ///
    /// # Arguments
    ///
    /// * `moves` - How far each vertex moved.
    fn pull(&self, moves: &[Vec3]) -> Vec<Vec3> {
        let mut back = vec![Vec3::ZERO; moves.len()];
        for ([a, b], pull) in &self.links {
            let force = (moves[*a] - moves[*b]) * *pull;
            back[*a] += force;
            back[*b] -= force;
        }
        for (back, pull) in back.iter_mut().zip(&self.pulls) {
            if *pull == 0.0 {
                *back = Vec3::ZERO;
            }
        }
        back
    }

    /// How far each vertex would move if those around it stayed.
    ///
    /// # Arguments
    ///
    /// * `forces` - How hard each one is pulled.
    fn eased(&self, forces: &[Vec3]) -> Vec<Vec3> {
        let moves = forces.iter().zip(&self.pulls);
        let moves = moves.map(|(force, pull)| match *pull > 0.0 {
            true => *force / *pull,
            false => Vec3::ZERO,
        });
        moves.collect()
    }
}

/// The sum of the products of vectors two by two.
///
/// # Arguments
///
/// * `a` - The first ones.
/// * `b` - The others.
fn dot(a: &[Vec3], b: &[Vec3]) -> f64 {
    let products = a.iter().zip(b).map(|(a, b)| f64::from(a.dot(*b)));
    products.sum()
}

/// Adds vectors to others.
///
/// # Arguments
///
/// * `to` - Those to change.
/// * `added` - Those to add.
/// * `times` - What to multiply them by.
fn add(to: &mut [Vec3], added: &[Vec3], times: f32) {
    for (to, added) in to.iter_mut().zip(added) {
        *to += *added * times;
    }
}
