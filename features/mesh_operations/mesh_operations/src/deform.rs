//! Moves vertices from where they are around a point.

use crate::other_side::Symmetry;
use crate::transform::{Spread, moved};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology};
use engine_api::ecs::Component;
use glam::{Mat3, Vec2, Vec3};
use mesh_tools_types::{Selection, random, thickness_directions};
use modeling_types::{Gesture, Limit, Operation, OperationError};
use std::f32::consts::TAU;

/// The largest angle of a shear, in radians. The shape would have no end at a right angle.
const MOST_ANGLE: f32 = 1.55;

/// Slides what is selected as a pile of paper: more and more along a direction, the farther it is on
/// the other one.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.shear")]
pub struct Shear {
    /// How far lines lean, in radians.
    pub angle: f32,
    /// Slides up more and more to the right, instead of to the right more and more up.
    pub is_vertical: bool,
    /// The point that does not move, in the mesh. The middle of the selection without it.
    pub center: Option<Vec3>,
    /// The axes to look along: to the right, up and towards the user. Their lengths are those of a
    /// meter of the world in the mesh.
    pub view: Mat3,
    /// What else moves around the selection.
    pub spread: Spread,
    /// Changes the other side of the mesh too.
    pub symmetry: Symmetry,
}

impl Default for Shear {
    fn default() -> Self {
        Self {
            angle: 0.0,
            is_vertical: false,
            center: None,
            view: Mat3::IDENTITY,
            spread: Spread::default(),
            symmetry: Symmetry::default(),
        }
    }
}

impl Shear {
    /// The way to slide along, and what gives how high a place is when both are multiplied. The mesh
    /// can be stretched by its object: both are for lengths that the user sees.
    fn ways(&self) -> [Vec3; 2] {
        let [right, up] = [self.view.x_axis, self.view.y_axis];
        if self.is_vertical {
            [up, self.seen().x_axis]
        } else {
            [right, self.seen().y_axis]
        }
    }

    /// What gives how far places are along the axes of the view, as the user sees them.
    fn seen(&self) -> Mat3 {
        let seen = self.view.inverse().transpose();
        if seen.is_finite() { seen } else { self.view }
    }
}

impl Operation for Shear {
    fn follow(&self, mesh: &EditMesh, gesture: &Gesture) -> Self {
        let is_vertical = match gesture.limit {
            Some(Limit::Axis(axis)) => {
                let seen = self.seen();
                axis.dot(seen.y_axis).abs() > axis.dot(seen.x_axis).abs()
            }
            _ => self.is_vertical,
        };
        let next = Self {
            is_vertical,
            center: Some(gesture.center),
            spread: self.spread.follow(gesture),
            ..self.clone()
        };
        let [_, across] = next.ways();
        let seen = self.seen();
        let along = if is_vertical {
            seen.y_axis
        } else {
            seen.x_axis
        };
        let selection = Selection::of(mesh);
        let far = selection.elements(Domain::Vertex);
        let far = far.map(|it| (mesh.position(it) - gesture.center).dot(across).abs());
        let far = far.fold(0.0, f32::max);
        let angle = f32::atan2(gesture.moved.dot(along), far);
        Self {
            angle: gesture.typed.map_or(angle, f32::to_radians),
            ..next
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let [along, across] = self.ways();
        let lean = self.angle.clamp(-MOST_ANGLE, MOST_ANGLE).tan();
        let center = center(mesh, self.center);
        moved(mesh, (self.spread, self.symmetry), |_, place| {
            place + along * lean * (place - center).dot(across)
        })
    }
}

/// Brings what is selected closer to a ball that has the same size.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.to_sphere")]
pub struct ToSphere {
    /// How far to go, from 0 to 1.
    pub strength: f32,
    /// The center of the ball, in the mesh. The middle of the selection without it.
    pub center: Option<Vec3>,
    /// What else moves around the selection.
    pub spread: Spread,
    /// Changes the other side of the mesh too.
    pub symmetry: Symmetry,
}

impl Default for ToSphere {
    fn default() -> Self {
        Self {
            strength: 1.0,
            center: None,
            spread: Spread::default(),
            symmetry: Symmetry::default(),
        }
    }
}

impl ToSphere {
    /// The mean distance from the center to what is selected.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `center` - The center.
    fn radius(mesh: &EditMesh, center: Vec3) -> f32 {
        let selection = Selection::of(mesh);
        let vertices = selection.elements(Domain::Vertex);
        let (sum, count) = vertices.fold((0.0, 0.0), |(sum, count), vertex| {
            (sum + mesh.position(vertex).distance(center), count + 1.0)
        });
        sum / f32::max(count, 1.0)
    }
}

impl Operation for ToSphere {
    fn follow(&self, mesh: &EditMesh, gesture: &Gesture) -> Self {
        let radius = Self::radius(mesh, gesture.center).max(f32::MIN_POSITIVE);
        let strength = gesture.typed.unwrap_or(gesture.away / radius);
        Self {
            strength: strength.clamp(0.0, 1.0),
            center: Some(gesture.center),
            spread: self.spread.follow(gesture),
            symmetry: self.symmetry,
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let center = center(mesh, self.center);
        let radius = Self::radius(mesh, center);
        let strength = self.strength.clamp(0.0, 1.0);
        moved(mesh, (self.spread, self.symmetry), |_, place| {
            let on_ball = (place - center).try_normalize();
            on_ball.map_or(place, |way| place.lerp(center + way * radius, strength))
        })
    }
}

/// Moves each selected vertex by the same distance, away from a point.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "mesh.push_pull")]
pub struct PushPull {
    /// How far they go, in meters. Below 0, they come closer.
    pub distance: f32,
    /// The point, in the mesh. The middle of the selection without it.
    pub center: Option<Vec3>,
    /// What else moves around the selection.
    pub spread: Spread,
    /// Changes the other side of the mesh too.
    pub symmetry: Symmetry,
}

impl Operation for PushPull {
    fn follow(&self, _: &EditMesh, gesture: &Gesture) -> Self {
        Self {
            distance: gesture.typed.unwrap_or(gesture.away),
            center: Some(gesture.center),
            spread: self.spread.follow(gesture),
            symmetry: self.symmetry,
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let center = center(mesh, self.center);
        moved(mesh, (self.spread, self.symmetry), |_, place| {
            place + (place - center).normalize_or_zero() * self.distance
        })
    }
}

/// Moves each selected vertex at random, always the same way for the same seed.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.randomize")]
pub struct Randomize {
    /// How far they can go, in meters.
    pub distance: f32,
    /// From 0, where some go far and others stay, to 1, where they all go as far.
    pub evenness: f32,
    /// From 0, where they go in any direction, to 1, where they go where the surface looks.
    pub along_normals: f32,
    /// Another one gives other directions.
    pub seed: u32,
}

impl Default for Randomize {
    fn default() -> Self {
        Self {
            distance: 0.1,
            evenness: 0.0,
            along_normals: 0.0,
            seed: 0,
        }
    }
}

impl Randomize {
    /// Where a vertex goes.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    /// * `normal` - Where the surface looks there.
    fn way(&self, vertex: u32, normal: Vec3) -> Vec3 {
        let number = |index: u32| {
            let bits = random(vertex, self.seed.wrapping_mul(3).wrapping_add(index));
            (bits >> 40) as f32 / (1_u32 << 24) as f32
        };
        let height = number(0) * 2.0 - 1.0;
        let side = Vec2::from_angle(number(1) * TAU) * (1.0 - height * height).max(0.0).sqrt();
        let any = Vec3::new(side.x, side.y, height);
        let way = any.lerp(normal, self.along_normals.clamp(0.0, 1.0));
        let evenness = self.evenness.clamp(0.0, 1.0);
        way * self.distance * (number(2) * (1.0 - evenness) + evenness)
    }
}

impl Operation for Randomize {
    fn follow(&self, _: &EditMesh, gesture: &Gesture) -> Self {
        Self {
            distance: gesture.size(),
            seed: self.seed.saturating_add_signed(gesture.scrolled),
            ..self.clone()
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let normals = thickness_directions(mesh, &Topology::new(mesh), |_| true);
        moved(mesh, Default::default(), |vertex, place| {
            let normal = normals[vertex as usize].normalize_or_zero();
            place + self.way(vertex, normal)
        })
    }
}

/// The point to work around.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `chosen` - The one of the settings. The middle of the selection without it.
fn center(mesh: &EditMesh, chosen: Option<Vec3>) -> Vec3 {
    chosen.unwrap_or_else(|| Selection::of(mesh).center(mesh))
}
