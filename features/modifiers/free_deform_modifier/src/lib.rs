//! Deforms a mesh from a few vertices, as if it were soft.

use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh};
use engine_api::ecs::Component;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use glam::{DVec3, Quat, Vec3, Vec4};
use mesh_tools_types::{Surface, in_parallel, local_turn};
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};

#[derive(Default)]
struct FreeDeformPlugin;

export_plugin!(FreeDeformPlugin);

impl LogicPlugin for FreeDeformPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("free_deform_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<FreeDeform>(registrar);
    }
}

/// Keeps the vertices of a group where the modifiers before put them, such as hooks, and moves the rest
/// so that the shape stays as close as possible to the one that the user edits.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.free_deform")]
pub struct FreeDeform {
    /// The group of the vertices that hold the others.
    pub anchors: String,
    /// How many times it looks for a better shape. Large turns need more.
    pub repeat: u32,
}

/// More steps than this do not change much.
const MOST_STEPS: u32 = 200;

/// The mesh that the user edits, to come close to it.
struct Shape<'a> {
    rest: &'a [Vec3],
    surface: Surface,
    /// Whether each vertex stays where it is.
    is_held: Vec<bool>,
}

impl Default for FreeDeform {
    fn default() -> Self {
        Self {
            anchors: String::new(),
            repeat: 5,
        }
    }
}

impl Modifier for FreeDeform {
    fn apply(&self, mesh: &EditMesh, places: &Places) -> Result<EditMesh, ModifierError> {
        let shape = Shape::new(mesh, places.rest(mesh)?, &self.anchors)?;
        let mut positions = mesh.positions().to_vec();
        let mut turns = shape.first_turns(&positions);
        for _ in 0..self.repeat.min(MOST_STEPS) {
            shape.follow(&turns, &mut positions);
            turns = shape.turns(&positions, |_| true);
        }
        let mut deformed = mesh.clone();
        deformed.positions_mut().copy_from_slice(&positions);
        Ok(deformed)
    }
}

impl<'a> Shape<'a> {
    /// Looks at the mesh that the user edits. Parts without an anchor stay as they are.
    ///
    /// # Arguments
    ///
    /// * `mesh` - What the modifiers before gave.
    /// * `rest` - Where the vertices are in the mesh that the user edits.
    /// * `anchors` - The group of the vertices that hold the others.
    ///
    /// # Errors
    ///
    /// Fails if there is no anchor.
    fn new(mesh: &EditMesh, rest: &'a [Vec3], anchors: &str) -> Result<Self, ModifierError> {
        let weights = mesh.weights();
        let group = weights.group(anchors);
        let group = group.ok_or_else(|| ModifierError::new("choose the group of the anchors"))?;
        let vertices = 0..mesh.count(Domain::Vertex) as u32;
        let is_anchor = vertices.map(|vertex| weights.value(vertex, group) > 0.0);
        let mut is_held: Vec<_> = is_anchor.collect();
        if !is_held.contains(&true) {
            return Err(ModifierError::new(
                "no vertex is in the group of the anchors",
            ));
        }
        let surface = Surface::new(mesh, rest);
        for part in surface.parts() {
            if !part.iter().any(|vertex| is_held[*vertex]) {
                part.into_iter().for_each(|vertex| is_held[vertex] = true);
            }
        }
        Ok(Self {
            rest,
            surface,
            is_held,
        })
    }

    /// How the surface turned before anything but the anchors moved. Those that touch each other tell
    /// it, and it changes slowly from there.
    ///
    /// # Arguments
    ///
    /// * `positions` - Where the vertices are.
    fn first_turns(&self, positions: &[Vec3]) -> Vec<Quat> {
        let is_known = |vertex: usize| {
            let mut around = self.surface.around(vertex).iter();
            self.is_held[vertex] && around.any(|(other, _)| self.is_held[*other as usize])
        };
        let known = self.turns(positions, |vertex| self.is_held[vertex]);
        let known = known.into_iter().enumerate().map(|(vertex, turn)| {
            let turn = if is_known(vertex) {
                turn
            } else {
                Quat::IDENTITY
            };
            turn.to_array().map(|it| f64::from(it * turn.w.signum()))
        });
        let known: Vec<_> = known.collect();
        let nothing = vec![0.0; positions.len()];
        let parts = [0, 1, 2, 3].map(|part| {
            let start = known.iter().map(|turn| turn[part]).collect();
            self.surface.solve(&nothing, &nothing, start, is_known)
        });
        let turns = 0..positions.len();
        turns
            .map(|vertex| {
                let turn = [0, 1, 2, 3].map(|part| parts[part][vertex] as f32);
                Quat::from_vec4(Vec4::from_array(turn).normalize_or(Vec4::W))
            })
            .collect()
    }

    /// How the surface around each vertex turned.
    ///
    /// # Arguments
    ///
    /// * `positions` - Where the vertices are now.
    /// * `counts` - Whether to look at a vertex to know how those around it turned.
    fn turns(&self, positions: &[Vec3], counts: impl Fn(usize) -> bool + Sync) -> Vec<Quat> {
        let turn = |vertex: usize| {
            let around = self.surface.around(vertex).iter();
            let around = around.filter(|(other, _)| counts(*other as usize));
            local_turn(around.map(|(other, link)| {
                let along = |places: &[Vec3]| places[*other as usize] - places[vertex];
                (along(self.rest), along(positions), *link as f32)
            }))
        };
        in_parallel(positions.len(), turn)
    }

    /// Moves the vertices so that each edge is as in the mesh that the user edits, once turned.
    ///
    /// # Arguments
    ///
    /// * `turns` - How the surface around each vertex turned.
    /// * `positions` - Where the vertices are, to change.
    fn follow(&self, turns: &[Quat], positions: &mut [Vec3]) {
        let sides = (0..positions.len()).map(|vertex| {
            let around = self.surface.around(vertex).iter();
            let sides = around.map(|(other, link)| {
                let other = *other as usize;
                let side = self.rest[vertex] - self.rest[other];
                let turned = turns[vertex] * side + turns[other] * side;
                turned.as_dvec3() * (link / 2.0)
            });
            sides.sum::<DVec3>()
        });
        let sides: Vec<_> = sides.collect();
        let pulls = vec![0.0; positions.len()];
        let axes = in_parallel(3, |axis| {
            let gained: Vec<_> = sides.iter().map(|side| side[axis]).collect();
            let start = positions.iter().map(|it| f64::from(it[axis])).collect();
            let is_held = |vertex: usize| self.is_held[vertex];
            self.surface.solve(&pulls, &gained, start, is_held)
        });
        for (vertex, position) in positions.iter_mut().enumerate() {
            *position = Vec3::from_array([0, 1, 2].map(|axis| axes[axis][vertex] as f32));
        }
    }
}
