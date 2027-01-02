//! Operations one after the other, in an order that nobody chose.

use edit_mesh_types::{Domain, EditMesh, Topology, Values};
use engine_api::Extensions;
use engine_api::host::Registration;
use glam::Vec3;
use mesh_testing::{ball, chance, cube, grid, mesh, select};
use modeling_types::{Gesture, Limit, OperationKind, Operations};

/// How many chains there are, each one from its own mesh.
const CHAINS: u64 = 4000;
/// How many operations a chain has at most.
const LONGEST: usize = 10;
/// How many vertices a mesh can have for the next operation to be quick.
const MOST_VERTICES: usize = 1000;
/// What the names of the operations that make a whole new mesh have. They take long, and have their own tests.
const SLOW: [&str; 2] = ["remesh", "even_detail"];

/// Numbers that look like chance, and that are the same each time.
struct Dice(u64);

impl Dice {
    /// A number below another one.
    ///
    /// # Arguments
    ///
    /// * `count` - The other one.
    fn below(&mut self, count: usize) -> usize {
        chance(&mut self.0, count)
    }

    /// A number between -1 and 1.
    fn part(&mut self) -> f32 {
        self.below(21) as f32 / 10.0 - 1.0
    }

    /// A point around the origin.
    fn point(&mut self) -> Vec3 {
        Vec3::new(self.part(), self.part(), self.part())
    }

    /// What the user does with the mouse.
    fn gesture(&mut self) -> Gesture {
        let axis = [Vec3::X, Vec3::NEG_Y, Vec3::Z][self.below(3)];
        let limits = [None, Some(Limit::Axis(axis)), Some(Limit::Plane(axis))];
        Gesture {
            center: self.point(),
            start: self.point(),
            moved: self.point(),
            away: self.part(),
            scale: 1.0 + self.part(),
            angle: 3.0 * self.part(),
            view: (self.point() + Vec3::splat(0.01)).normalize(),
            limit: limits[self.below(3)],
            scrolled: self.below(3) as i32 - 1,
            ..Gesture::default()
        }
    }

    /// The mesh with other things selected.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    fn selected(&mut self, mesh: EditMesh) -> EditMesh {
        let domain = [Domain::Vertex, Domain::Edge, Domain::Face][self.below(3)];
        let step = [1, 2, 3, 5][self.below(4)];
        let start = self.below(step) as u32;
        select(mesh, domain, |element| element % step as u32 == start)
    }
}

/// The meshes that chains start from: closed ones, open ones, and one with edges that have no face.
fn meshes() -> Vec<EditMesh> {
    let wire = [
        [0.0; 3],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 2.0, 1.0],
    ];
    let corner = [
        [0.0, 0.0],
        [3.0, 0.0],
        [3.0, 1.0],
        [1.0, 1.0],
        [1.0, 3.0],
        [0.0, 3.0],
    ];
    let corner = corner.map(|[x, y]| [x, y, 0.0]);
    vec![
        cube(),
        ball(4),
        grid(3),
        mesh(&wire, &[], &[[0, 1], [1, 2], [2, 3], [0, 3], [3, 4]]),
        mesh(&wire, &[&[0, 1, 2, 3]], &[[3, 4]]),
        mesh(&corner, &[&[0, 1, 2, 3, 4, 5]], &[]),
    ]
}

/// What is wrong with a mesh. `None` if it can be drawn, saved and changed again.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn mistake(mesh: &EditMesh) -> Option<&'static str> {
    let topology = Topology::new(mesh);
    let faces: Vec<Vec<u32>> = mesh.faces().map(|face| face.vertices().collect()).collect();
    let edges = (0..).zip(mesh.edges());
    let bare = edges.filter(|(edge, _)| topology.edge_corners(*edge).is_empty());
    let bare: Vec<_> = bare.map(|(_, ends)| *ends).collect();
    let again = EditMesh::new(mesh.positions().to_vec(), &faces, &bare);
    let edges = again.map(|again| again.count(Domain::Edge));
    let mut attributes = mesh.attributes().iter();
    let checks = [
        (
            mesh.positions().iter().all(|it| it.is_finite()),
            "a vertex is nowhere",
        ),
        (
            edges == Ok(mesh.count(Domain::Edge)),
            "the edges are not those of the faces",
        ),
        (
            attributes.all(|it| is_known(&it.values)),
            "a value is not a number",
        ),
    ];
    checks
        .into_iter()
        .find_map(|(is_right, what)| (!is_right).then_some(what))
}

/// Whether all the values of an attribute are numbers, if they should be.
///
/// # Arguments
///
/// * `values` - The values.
fn is_known(values: &Values) -> bool {
    match values {
        Values::Float(values) => values.iter().all(|it| it.is_finite()),
        Values::Vec2(values) => values.iter().all(|it| it.is_finite()),
        Values::Vec3(values) => values.iter().all(|it| it.is_finite()),
        Values::Vec4(values) => values.iter().all(|it| it.is_finite()),
        _ => true,
    }
}

/// Applies an operation as the user would, with the mouse or without. `None` if it cannot change this mesh.
///
/// # Arguments
///
/// * `kind` - The operation.
/// * `mesh` - The mesh.
/// * `dice` - What chooses how the mouse moves.
fn applied(kind: &dyn OperationKind, mesh: &EditMesh, dice: &mut Dice) -> Option<EditMesh> {
    let usual = (kind.descriptor().default_value)().unwrap();
    let settings = match dice.below(3) {
        0 => usual,
        _ => kind.follow(&usual, mesh, &dice.gesture()).unwrap(),
    };
    kind.apply(&settings, mesh).ok()
}

#[test]
fn operations_can_follow_each_other_in_any_order() {
    let mut extensions = Extensions::default();
    let registration = Registration::of(&*(mesh_operations::ENGINE_PLUGIN.create)());
    for provide in registration.extensions {
        provide(&mut extensions, "operations");
    }
    let is_quick = |id: &str| !SLOW.iter().any(|slow| id.contains(slow));
    let kinds = extensions.get::<Operations>();
    let kinds = kinds.filter(|kind| kind.call(|it| is_quick(it.descriptor().id)) == Some(true));
    let kinds: Vec<_> = kinds.collect();
    let meshes = meshes();
    for chain in 0..CHAINS {
        let mut dice = Dice(chain << 32);
        let mut mesh = meshes[dice.below(meshes.len())].clone();
        let mut story = Vec::new();
        while story.len() < LONGEST && mesh.count(Domain::Vertex) < MOST_VERTICES {
            mesh = dice.selected(mesh);
            let kind = &kinds[dice.below(kinds.len())];
            let (id, changed) = kind
                .call(|kind| (kind.descriptor().id, applied(kind, &mesh, &mut dice)))
                .expect("the operation does not panic");
            story.push(id);
            mesh = changed.unwrap_or(mesh);
            assert_eq!(mistake(&mesh), None, "chain {chain}: {story:?}");
        }
    }
}
