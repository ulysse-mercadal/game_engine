//! Finds which vertices, edges and faces are under the mouse.

use crate::state::Edited;
use edit_mesh_types::{Domain, EditMesh, names};
use editor_api::egui::{Pos2, Rect, Vec2};
use glam::{Affine3A, Vec3};
use mesh_tools_types::MeshRays;
use scene_editor_types::{Projection, Ray};
use std::ops::Range;
use std::sync::Arc;

/// How far from the mouse something can be, in points.
const REACH: f32 = 24.0;
/// What is this close to the surface is not behind it, as a part of the distance.
const ON_SURFACE: f32 = 1e-3;

/// A mesh, prepared to find what is under the mouse.
#[derive(Default)]
pub struct Cage(Option<(Arc<EditMesh>, MeshRays)>);

impl Cage {
    fn of(&mut self, mesh: &Arc<EditMesh>) -> &MeshRays {
        let known = match self.0.take() {
            // What is selected changes nothing.
            Some((known, rays)) if has_same_surface(&known, mesh) => (mesh.clone(), rays),
            _ => (mesh.clone(), MeshRays::new(mesh)),
        };
        &self.0.insert(known).1
    }
}

fn has_same_surface(one: &Arc<EditMesh>, other: &Arc<EditMesh>) -> bool {
    let hidden = |mesh: &EditMesh| {
        let hidden = mesh.values::<bool>(Domain::Face, names::HIDDEN);
        hidden.map(<[bool]>::to_vec)
    };
    Arc::ptr_eq(one, other) || one.looks_like(other) && hidden(one) == hidden(other)
}

/// Where the user looks for something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Zone {
    Box(Rect),
    Circle(Pos2, f32),
}

impl Zone {
    /// The smallest box around it.
    fn bounds(self) -> Rect {
        match self {
            Self::Box(area) => area,
            Self::Circle(center, radius) => {
                Rect::from_center_size(center, Vec2::splat(2.0 * radius))
            }
        }
    }

    fn contains(self, point: Pos2) -> bool {
        match self {
            Self::Box(area) => area.contains(point),
            Self::Circle(center, radius) => center.distance(point) <= radius,
        }
    }

    fn crosses(self, ends: [Pos2; 2]) -> bool {
        match self {
            Self::Box(area) => area.intersects_segment(ends),
            Self::Circle(center, radius) => {
                let along = closest(ends, center);
                ends[0].lerp(ends[1], along).distance(center) <= radius
            }
        }
    }
}

trait Crossed {
    fn intersects_segment(&self, ends: [Pos2; 2]) -> bool;
}

impl Crossed for Rect {
    fn intersects_segment(&self, [a, b]: [Pos2; 2]) -> bool {
        let (mut enter, mut leave) = (0.0_f32, 1.0_f32);
        for axis in 0..2 {
            let (start, moved) = (a[axis], b[axis] - a[axis]);
            if moved == 0.0 {
                if start < self.min[axis] || start > self.max[axis] {
                    return false;
                }
                continue;
            }
            let sides = [self.min[axis], self.max[axis]].map(|side| (side - start) / moved);
            enter = enter.max(sides[0].min(sides[1]));
            leave = leave.min(sides[0].max(sides[1]));
        }
        enter <= leave
    }
}

/// The mesh as the user sees it.
pub struct Picker<'a> {
    mesh: &'a EditMesh,
    rays: &'a MeshRays,
    projection: &'a Projection,
    place: Affine3A,
    to_mesh: Affine3A,
    sees_through: bool,
}

impl<'a> Picker<'a> {
    pub fn new(
        cage: &'a mut Cage,
        edited: &'a Edited,
        projection: &'a Projection,
        sees_through: bool,
    ) -> Self {
        Self {
            mesh: &edited.mesh,
            rays: cage.of(&edited.mesh),
            projection,
            place: edited.place,
            to_mesh: edited.place.inverse(),
            sees_through,
        }
    }

    /// The vertex, the edge or the face that the user means.
    pub fn at(&self, domain: Domain, pointer: Pos2) -> Option<u32> {
        match domain {
            Domain::Vertex => self.nearest(domain, |vertex| {
                let place = self.mesh.position(vertex);
                let point = self.on_screen(place)?;
                Some((point.distance(pointer), place))
            }),
            Domain::Edge => self.nearest(domain, |edge| {
                let ends = self.ends(edge);
                let [a, b] = self.line(ends)?;
                let along = closest([a, b], pointer);
                let distance = a.lerp(b, along).distance(pointer);
                Some((distance, self.on_line(ends, a.lerp(b, along))))
            }),
            Domain::Face | Domain::Corner if self.sees_through => {
                self.nearest(Domain::Face, |face| {
                    let place = self.mesh.face_center(face);
                    let point = self.on_screen(place)?;
                    Some((point.distance(pointer), place))
                })
            }
            Domain::Face | Domain::Corner => self.face_under(pointer),
        }
    }

    fn face_under(&self, pointer: Pos2) -> Option<u32> {
        let (ray, length) = self.ray(pointer);
        let start = ray.start * length;
        let hit = self
            .rays
            .hit(ray.origin, ray.direction, start..f32::INFINITY);
        hit.map(|hit| hit.face)
    }

    /// `distance` gives how far from the mouse an element is on the screen, with the place to
    /// look at.
    fn nearest(
        &self,
        domain: Domain,
        distance: impl Fn(u32) -> Option<(f32, Vec3)>,
    ) -> Option<u32> {
        let near = self.shown(domain).filter_map(|element| {
            let (distance, place) = distance(element)?;
            (distance <= REACH).then_some((distance, place, element))
        });
        let mut near: Vec<_> = near.collect();
        near.sort_by(|(a, ..), (b, ..)| a.total_cmp(b));
        let mut near = near.into_iter();
        let found = near.find(|(_, place, _)| self.is_seen(*place));
        found.map(|(.., element)| element)
    }

    /// Everything of this kind that is in a zone of the screen.
    pub fn inside(&self, domain: Domain, zone: Zone) -> Vec<u32> {
        let place = |element: u32| match domain {
            Domain::Vertex => self.mesh.position(element),
            Domain::Edge => {
                self.mesh.edges()[element as usize]
                    .map(|end| self.mesh.position(end))
                    .iter()
                    .sum::<Vec3>()
                    / 2.0
            }
            Domain::Face | Domain::Corner => self.mesh.face_center(element),
        };
        let mut found = match domain {
            Domain::Edge => self.edges_across(zone),
            _ => {
                let is_inside = |element: &u32| {
                    let point = self.on_screen(place(*element));
                    point.is_some_and(|point| zone.contains(point))
                };
                self.shown(domain).filter(is_inside).collect()
            }
        };
        found.retain(|element| self.is_seen(place(*element)));
        if domain == Domain::Edge && matches!(zone, Zone::Box(_)) {
            self.prefer_whole(&mut found, zone);
        }
        found
    }

    /// The edges that cross a zone, seen or not. Most are far from it, which only takes a look
    /// at their ends.
    ///
    /// # Arguments
    ///
    /// * `zone` - A part of the screen.
    fn edges_across(&self, zone: Zone) -> Vec<u32> {
        let around = zone.bounds();
        let ends = self.mesh.positions().iter();
        let ends: Vec<_> = ends.map(|place| self.on_screen(*place)).collect();
        let is_far = |edge: u32| {
            let [a, b] = self.mesh.edges()[edge as usize].map(|end| ends[end as usize]);
            let line = a.zip(b).map(|(a, b)| Rect::from_two_pos(a, b));
            line.is_some_and(|line| !line.intersects(around))
        };
        let near = self.shown(Domain::Edge).filter(|edge| !is_far(*edge));
        let crossing = near.filter(|edge| {
            let line = self.line(self.ends(*edge));
            line.is_some_and(|line| zone.crosses(line))
        });
        crossing.collect()
    }

    /// Edges that are only a part inside are for a box that has no whole one.
    fn prefer_whole(&self, edges: &mut Vec<u32>, zone: Zone) {
        let is_whole = |edge: &u32| {
            let mut ends = self.ends(*edge).into_iter();
            ends.all(|end| self.on_screen(end).is_some_and(|it| zone.contains(it)))
        };
        if edges.iter().any(is_whole) {
            edges.retain(is_whole);
        }
    }

    /// The elements that the user did not hide.
    fn shown(&self, domain: Domain) -> impl Iterator<Item = u32> + '_ {
        let hidden = self.mesh.values::<bool>(domain, names::HIDDEN);
        let all = 0..self.mesh.count(domain) as u32;
        all.filter(move |it| !hidden.is_some_and(|hidden| hidden[*it as usize]))
    }

    fn ends(&self, edge: u32) -> [Vec3; 2] {
        self.mesh.edges()[edge as usize].map(|end| self.mesh.position(end))
    }

    fn on_screen(&self, place: Vec3) -> Option<Pos2> {
        self.projection.point(self.place.transform_point3(place))
    }

    fn line(&self, ends: [Vec3; 2]) -> Option<[Pos2; 2]> {
        let ends = ends.map(|end| self.place.transform_point3(end));
        self.projection.line(ends)
    }

    /// The point of a line that is drawn there.
    fn on_line(&self, [a, b]: [Vec3; 2], point: Pos2) -> Vec3 {
        let (ray, _) = self.ray(point);
        // Where two lines are the closest.
        let (side, between) = (b - a, a - ray.origin);
        let across = side.dot(ray.direction);
        let room = side.length_squared() - across * across;
        if room <= 0.0 {
            return a;
        }
        let along = (across * between.dot(ray.direction) - side.dot(between)) / room;
        a.lerp(b, along.clamp(0.0, 1.0))
    }

    /// From the eye, in the mesh, with a direction of length 1. Also gives the length there of
    /// what is 1 in the world.
    fn ray(&self, point: Pos2) -> (Ray, f32) {
        let ray = self.projection.ray(point);
        let direction = self.to_mesh.transform_vector3(ray.direction);
        let length = direction.length();
        let ray = Ray {
            origin: self.to_mesh.transform_point3(ray.origin),
            direction: direction / length,
            start: ray.start,
        };
        (ray, length)
    }

    /// Whether nothing is in front of a place of the mesh.
    fn is_seen(&self, place: Vec3) -> bool {
        if self.sees_through {
            return true;
        }
        let Some(point) = self.on_screen(place) else {
            return false;
        };
        let (ray, length) = self.ray(point);
        let distance = (place - ray.origin).dot(ray.direction);
        let before: Range<f32> = ray.start * length..distance * (1.0 - ON_SURFACE);
        self.rays.hit(ray.origin, ray.direction, before).is_none()
    }
}

/// Where the closest point of a line is, from 0 to 1.
fn closest([a, b]: [Pos2; 2], point: Pos2) -> f32 {
    let side = b - a;
    let along = (point - a).dot(side) / side.length_sq().max(f32::MIN_POSITIVE);
    along.clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_api::egui::{pos2, vec2};
    use editor_api::{Lens, Viewpoint};
    use engine_api::ecs::World;
    use mesh_testing::cube;

    /// A cube of two meters, from the front. Its face is from 100 to 300, and the one behind it
    /// is a little smaller.
    fn check(sees_through: bool, look: impl FnOnce(&Picker)) {
        let eye = Viewpoint {
            place: Affine3A::from_translation(Vec3::Z * 11.0),
            lens: Lens::Perspective {
                field_of_view: 2.0 * 0.2_f32.atan(),
            },
            near: 0.1,
        };
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 400.0));
        let projection = Projection::new(&eye, area);
        let edited = Edited {
            object: World::new().spawn(()).unwrap(),
            path: String::new(),
            mesh: Arc::new(cube()),
            place: Affine3A::IDENTITY,
        };
        let mut cage = Cage::default();
        look(&Picker::new(&mut cage, &edited, &projection, sees_through));
    }

    #[test]
    fn what_is_close_to_the_mouse_is_found() {
        check(false, |picker| {
            let corner = picker.at(Domain::Vertex, pos2(296.0, 108.0)).unwrap();
            assert_eq!(picker.mesh.position(corner), Vec3::ONE);
            assert_eq!(picker.at(Domain::Vertex, pos2(200.0, 200.0)), None);
            let top = picker.at(Domain::Edge, pos2(180.0, 97.0)).unwrap();
            assert!(
                picker
                    .ends(top)
                    .iter()
                    .all(|end| end.y == 1.0 && end.z == 1.0)
            );
            let front = picker.at(Domain::Face, pos2(250.0, 250.0)).unwrap();
            assert_eq!(picker.mesh.face_normal(front), Vec3::Z);
            assert_eq!(picker.at(Domain::Face, pos2(350.0, 250.0)), None);
        });
    }

    #[test]
    fn what_is_behind_the_surface_is_only_found_through_it() {
        let zone = Zone::Box(Rect::from_min_max(pos2(0.0, 0.0), pos2(400.0, 400.0)));
        let counts = |sees_through| {
            let mut counts = Vec::new();
            check(sees_through, |picker| {
                let domains = [Domain::Vertex, Domain::Edge, Domain::Face];
                counts = domains.map(|it| picker.inside(it, zone).len()).to_vec();
            });
            counts
        };
        assert_eq!(counts(false), [4, 4, 1]);
        assert_eq!(counts(true), [8, 12, 6]);
    }

    #[test]
    fn a_box_takes_whole_edges_before_the_others() {
        check(false, |picker| {
            let around = |a, b| Zone::Box(Rect::from_min_max(a, b));
            let top = around(pos2(90.0, 90.0), pos2(310.0, 110.0));
            assert_eq!(picker.inside(Domain::Edge, top).len(), 1);
            let corner = around(pos2(290.0, 90.0), pos2(310.0, 110.0));
            assert_eq!(picker.inside(Domain::Edge, corner).len(), 2);
            let brush = Zone::Circle(pos2(300.0, 200.0), 10.0);
            assert_eq!(picker.inside(Domain::Edge, brush).len(), 1);
            assert_eq!(picker.inside(Domain::Vertex, brush).len(), 0);
        });
    }
}
