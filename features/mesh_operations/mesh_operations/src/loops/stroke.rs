use super::chain::Chain;
use super::curve::Curve;
use super::{moved, points, selected_lines};
use crate::common::DrawnLine;
use bevy_reflect::Reflect;
use edit_mesh_types::EditMesh;
use engine_api::ecs::Component;
use glam::{Vec2, Vec3};
use modeling_types::{Operation, OperationError};
use std::f32::consts::TAU;

/// Puts each selected line of edges on the closest one of some drawn lines, such as notes.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.follow_lines")]
pub struct FollowLines {
    /// The lines to follow, in the mesh.
    pub lines: Vec<DrawnLine>,
    /// Where vertices go on a line.
    pub spread: LineSpread,
    /// How far vertices go towards their new place, from 0 to 1.
    pub strength: f32,
}

impl Default for FollowLines {
    fn default() -> Self {
        Self {
            lines: Vec::new(),
            spread: LineSpread::default(),
            strength: 1.0,
        }
    }
}

/// Where vertices go on the line that they follow.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineSpread {
    /// From its start to its end, each one at the same share of the line as before.
    #[default]
    AsBefore,
    /// From its start to its end, with the same distance between them.
    Even,
    /// To the closest point of the line.
    Closest,
}

impl Operation for FollowLines {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let drawn = self.lines.iter().map(|line| &line.points);
        let drawn: Vec<_> = drawn.filter(|points| points.len() > 1).collect();
        if drawn.is_empty() {
            return Err(OperationError::new("there is no line to follow"));
        }
        if !drawn
            .iter()
            .all(|points| points.iter().all(|it| it.is_finite()))
        {
            return Err(OperationError::new("a setting is not a number"));
        }
        let places = selected_lines(mesh)?.into_iter().flat_map(|line| {
            let places = self.places(&drawn, &line, &points(mesh, &line.vertices));
            line.vertices.into_iter().zip(places)
        });
        moved(mesh, places, self.strength)
    }
}

impl FollowLines {
    /// Where the vertices of a line of edges go, on the drawn line that is the closest to them.
    ///
    /// # Arguments
    ///
    /// * `drawn` - The points of the drawn lines, at least one line.
    /// * `line` - The line of edges.
    /// * `old` - Where its vertices are.
    fn places(&self, drawn: &[&Vec<Vec3>], line: &Chain, old: &[Vec3]) -> Vec<Vec3> {
        let curves = drawn
            .iter()
            .map(|points| Curve::new(points.to_vec(), line.is_closed, false));
        let near = |curve: &Curve| -> Vec<Vec3> {
            let near = old.iter().map(|point| curve.at(curve.closest(*point)));
            near.collect()
        };
        let closest = curves.map(|curve| (near(&curve), curve));
        let closest = closest.min_by(|(a, _), (b, _)| gap(old, a).total_cmp(&gap(old, b)));
        let Some((near, curve)) = closest else {
            return old.to_vec();
        };
        if self.spread == LineSpread::Closest {
            return near;
        }
        let shares = self.shares(line, old);
        let ways = [1.0, -1.0].map(|way| spread(&curve, old, &shares, way));
        let [forward, backward] = ways;
        match gap(old, &forward) <= gap(old, &backward) {
            true => forward,
            false => backward,
        }
    }

    /// How far along a line each vertex goes, from 0 to 1.
    ///
    /// # Arguments
    ///
    /// * `line` - The line of edges.
    /// * `old` - Where its vertices are.
    fn shares(&self, line: &Chain, old: &[Vec3]) -> Vec<f32> {
        let before = Curve::new(old.to_vec(), line.is_closed, false);
        match self.spread {
            LineSpread::AsBefore if before.length() > 0.0 => {
                (0..old.len()).map(|index| before.share_of(index)).collect()
            }
            _ => super::smooth::even(old.len(), line.is_closed),
        }
    }
}

/// How far points are from others, in total.
///
/// # Arguments
///
/// * `from` - The points.
/// * `to` - As many others.
fn gap(from: &[Vec3], to: &[Vec3]) -> f32 {
    let gaps = from.iter().zip(to);
    gaps.map(|(from, to)| from.distance(*to)).sum()
}

/// Points along a line. A closed one starts where they are the closest to the old ones on average.
///
/// # Arguments
///
/// * `curve` - The line.
/// * `old` - Where the points were.
/// * `shares` - How far along the line each point goes, from 0 to 1.
/// * `way` - 1 to follow the line, and -1 to go back from its end.
fn spread(curve: &Curve, old: &[Vec3], shares: &[f32], way: f32) -> Vec<Vec3> {
    let length = curve.length();
    let start = match curve.is_closed() {
        true => {
            let turns = old.iter().zip(shares).map(|(place, share)| {
                let turn = curve.closest(*place) / length - share * way;
                Vec2::from_angle(turn * TAU)
            });
            let turn = turns.sum::<Vec2>().to_angle() / TAU;
            if turn.is_finite() { turn } else { 0.0 }
        }
        false => f32::from(way < 0.0),
    };
    let places = shares.iter();
    let places = places.map(|share| curve.at((start + share * way) * length));
    places.collect()
}
