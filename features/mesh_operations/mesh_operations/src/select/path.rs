//! Goes from one element to another, and on after it.

use super::pattern::is_kept;
use crate::common::{Elements, beside, middle, selected, with_found, with_selection};
use bevy_reflect::Reflect;
use edit_mesh_types::{EditMesh, Topology, names};
use engine_api::ecs::Component;
use mesh_tools_types::{Selection, active, next_in_loop, pick, picks};
use modeling_types::{Operation, OperationError};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

/// Selects the shortest way between two elements, from one neighbor to the next.
#[derive(Component, Reflect, Clone, Debug, PartialEq, Eq)]
#[component(id = "mesh.select_path")]
pub struct SelectPath {
    /// The kind of the elements.
    pub what: Elements,
    /// The number of the element to go to, from the last one that was picked. If none is given, the
    /// way goes between the two elements that are selected, or that were picked last.
    pub to: Option<u32>,
    /// Looks for the way with the fewest elements, instead of the shortest distance.
    pub by_steps: bool,
    /// Also goes across faces, and from one face to those that only share a vertex.
    pub diagonals: bool,
    /// Selects everything that is on one of the ways with the fewest elements.
    pub fills: bool,
    /// How many elements to leave out, again and again along the way. 0 for none.
    pub skipped: u32,
    /// How many elements to select before each gap.
    pub kept: u32,
    /// How many elements to move the gaps by.
    pub offset: i32,
}

impl Default for SelectPath {
    fn default() -> Self {
        Self {
            what: Elements::default(),
            to: None,
            by_steps: false,
            diagonals: false,
            fills: false,
            skipped: 0,
            kept: 1,
            offset: 0,
        }
    }
}

/// The way between elements of a mesh.
struct Ways<'a> {
    mesh: &'a EditMesh,
    topology: Topology,
    settings: &'a SelectPath,
}

impl Ways<'_> {
    /// The elements that come right after one.
    ///
    /// # Arguments
    ///
    /// * `element` - The element.
    fn after(&self, element: u32) -> Vec<u32> {
        let (mesh, what) = (self.mesh, self.settings.what);
        let mut around = beside(mesh, &self.topology, what, element);
        match what {
            _ if !self.settings.diagonals => {}
            Elements::Vertices => {
                for face in self.topology.vertex_faces(element) {
                    around.extend(mesh.face(face).vertices());
                }
            }
            Elements::Edges => {
                for face in self.topology.edge_faces(element) {
                    around.extend(mesh.face(face).edges());
                }
            }
            Elements::Faces => {
                for vertex in mesh.face(element).vertices() {
                    around.extend(self.topology.vertex_faces(vertex));
                }
            }
        }
        let hidden = mesh.values::<bool>(what.domain(), names::HIDDEN);
        around.retain(|it| *it != element && !hidden.is_some_and(|hidden| hidden[*it as usize]));
        around
    }

    /// How many steps there are from an element to each other one. `u32::MAX` for those that are
    /// not linked to it.
    ///
    /// # Arguments
    ///
    /// * `start` - The element.
    fn steps(&self, start: u32) -> Vec<u32> {
        let mut steps = vec![u32::MAX; self.mesh.count(self.settings.what.domain())];
        steps[start as usize] = 0;
        let mut waiting = VecDeque::from([start]);
        while let Some(element) = waiting.pop_front() {
            for next in self.after(element) {
                if steps[next as usize] == u32::MAX {
                    steps[next as usize] = steps[element as usize] + 1;
                    waiting.push_back(next);
                }
            }
        }
        steps
    }

    /// The elements of the shortest way, with both ends. `None` if they are not linked.
    ///
    /// # Arguments
    ///
    /// * `from` - The first one.
    /// * `to` - The last one.
    fn shortest(&self, from: u32, to: u32) -> Option<Vec<u32>> {
        let what = self.settings.what;
        let mut known = vec![(f32::INFINITY, from); self.mesh.count(what.domain())];
        known[from as usize].0 = 0.0;
        let mut waiting = BinaryHeap::from([(Reverse(0), from)]);
        while let Some((Reverse(length), element)) = waiting.pop() {
            if element == to {
                break;
            }
            let length = f32::from_bits(length);
            if length > known[element as usize].0 {
                continue;
            }
            let place = middle(self.mesh, what, element);
            for next in self.after(element) {
                let step = match self.settings.by_steps {
                    true => 1.0,
                    false => place.distance(middle(self.mesh, what, next)),
                };
                let length = length + step;
                if length < known[next as usize].0 {
                    known[next as usize] = (length, element);
                    waiting.push((Reverse(length.to_bits()), next));
                }
            }
        }
        if known[to as usize].0 == f32::INFINITY {
            return None;
        }
        let before = |element: &u32| (*element != from).then(|| known[*element as usize].1);
        let mut way: Vec<_> = std::iter::successors(Some(to), before).collect();
        way.reverse();
        Some(way)
    }
}

impl SelectPath {
    /// Both ends of the way. They are the same if there is only one.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    ///
    /// # Errors
    ///
    /// Fails if the user did not choose them.
    fn ends(&self, mesh: &EditMesh) -> Result<[u32; 2], OperationError> {
        let domain = self.what.domain();
        if let Some(to) = self.to {
            return match (to as usize) < mesh.count(domain) {
                true => Ok([active(mesh, domain).unwrap_or(to), to]),
                false => Err(OperationError::new("there is nothing there")),
            };
        }
        let selected: Vec<_> = Selection::of(mesh).elements(domain).take(3).collect();
        let picked = picks(mesh, domain);
        match (&selected[..], &picked[..]) {
            ([from, to], _) | (_, [.., from, to]) => Ok([*from, *to]),
            _ => Err(OperationError::new("two elements must be selected")),
        }
    }
}

impl Operation for SelectPath {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let [from, to] = self.ends(mesh)?;
        let ways = Ways {
            mesh,
            topology: Topology::new(mesh),
            settings: self,
        };
        let no_way = || OperationError::new("nothing links these elements");
        let mut found = vec![false; mesh.count(self.what.domain())];
        if self.fills {
            let [first, last] = [from, to].map(|end| ways.steps(end));
            let fewest = first[to as usize];
            if fewest == u32::MAX {
                return Err(no_way());
            }
            let steps = first.iter().zip(&last);
            for (is_found, (first, last)) in found.iter_mut().zip(steps) {
                *is_found = first.checked_add(*last) == Some(fewest)
                    && is_kept(*first, self.kept, self.skipped, self.offset);
            }
        } else {
            let way = ways.shortest(from, to).ok_or_else(no_way)?;
            for (step, element) in (0..).zip(way) {
                found[element as usize] = is_kept(step, self.kept, self.skipped, self.offset);
            }
        }
        found[to as usize] = true;
        let mut mesh = with_found(mesh, self.what, true, |it| found[it as usize]);
        pick(&mut mesh, self.what.domain(), &[to]);
        Ok(mesh)
    }
}

/// How far from each other the last two elements can be for [`SelectNext`], in steps.
const FARTHEST: usize = 64;

/// Goes on after the last two elements that were picked, one after the other: along the line of
/// edges, or across faces with four sides. If there is a gap between both, the same one follows.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.select_next")]
pub struct SelectNext {
    /// The kind of the elements.
    pub what: Elements,
}

/// Finds the elements that follow each other.
struct Lines<'a> {
    mesh: &'a EditMesh,
    topology: Topology,
}

impl Lines<'_> {
    /// The other end of an edge.
    ///
    /// # Arguments
    ///
    /// * `edge` - The edge.
    /// * `vertex` - One of its ends.
    fn other_end(&self, edge: u32, vertex: u32) -> u32 {
        let [a, b] = self.mesh.edges()[edge as usize];
        if a == vertex { b } else { a }
    }

    /// The edges of a line, each one with the end where the next one starts.
    ///
    /// # Arguments
    ///
    /// * `edge` - The first edge.
    /// * `vertex` - The end that the line goes to.
    fn along(&self, edge: u32, vertex: u32) -> impl Iterator<Item = (u32, u32)> + '_ {
        std::iter::successors(Some((edge, vertex)), |(edge, vertex)| {
            let next = next_in_loop(&self.topology, *edge, *vertex)?;
            Some((next, self.other_end(next, *vertex)))
        })
    }

    /// The opposite edge in the same face, if this one has four sides.
    ///
    /// # Arguments
    ///
    /// * `corner` - The edge as the face has it.
    fn across(&self, corner: u32) -> Option<u32> {
        let sides = self.mesh.face(self.topology.corner_face(corner)).len();
        let next = |corner| self.topology.next(corner);
        (sides == 4).then(|| next(next(corner)))
    }

    /// The same edge in the face on its other side, if there is only one.
    ///
    /// # Arguments
    ///
    /// * `corner` - The edge as the first face has it.
    fn beyond(&self, corner: u32) -> Option<u32> {
        match self.topology.edge_corners(self.mesh.corner_edge(corner)) {
            [a, b] => Some(if *a == corner { *b } else { *a }),
            _ => None,
        }
    }

    /// What follows an element, in each direction.
    ///
    /// # Arguments
    ///
    /// * `what` - The kind of the element.
    /// * `start` - The element. It is not in the lines.
    fn from(&self, what: Elements, start: u32) -> Vec<Vec<u32>> {
        let mesh = self.mesh;
        let longest = 2 * FARTHEST;
        match what {
            Elements::Vertices => {
                let edges = self.topology.vertex_edges(start).iter();
                let lines = edges.map(|edge| self.along(*edge, self.other_end(*edge, start)));
                let vertices = lines.map(|line| line.map(|(_, vertex)| vertex));
                vertices.map(|line| line.take(longest).collect()).collect()
            }
            Elements::Edges => {
                let ends = mesh.edges()[start as usize].into_iter();
                let lines = ends.map(|end| self.along(start, end).skip(1));
                let lines = lines.map(|line| line.take(longest).map(|(edge, _)| edge).collect());
                let rings = self.topology.edge_corners(start).iter().map(|corner| {
                    let first = self.across(*corner);
                    let next = |corner: &u32| self.across(self.beyond(*corner)?);
                    let ring = std::iter::successors(first, next).take(longest);
                    ring.map(|corner| mesh.corner_edge(corner)).collect()
                });
                lines.chain(rings).collect()
            }
            Elements::Faces => {
                let corners = mesh.face(start).indices();
                let lines = corners.map(|corner| {
                    let first = self.beyond(corner);
                    let next = |corner: &u32| self.beyond(self.across(*corner)?);
                    let line = std::iter::successors(first, next).take(longest);
                    line.map(|it| self.topology.corner_face(it)).collect()
                });
                lines.collect()
            }
        }
    }
}

impl Operation for SelectNext {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let domain = self.what.domain();
        let picked = picks(mesh, domain);
        let [.., before, last] = picked[..] else {
            let message = "two elements must be picked one after the other";
            return Err(OperationError::new(message));
        };
        let topology = Topology::new(mesh);
        let lines = Lines { mesh, topology }.from(self.what, before).into_iter();
        let next = lines.filter_map(|line| {
            let steps = line.iter().position(|it| *it == last)?;
            line.get(2 * steps + 1).map(|next| (steps, *next))
        });
        let hidden = mesh.values::<bool>(domain, names::HIDDEN);
        let is_shown = |it: u32| !hidden.is_some_and(|hidden| hidden[it as usize]);
        let next = next.filter(|(_, next)| is_shown(*next)).min();
        let (_, next) = next.ok_or_else(|| OperationError::new("nothing comes after them"))?;
        let mut mesh = with_found(mesh, self.what, true, |it| it == next);
        pick(&mut mesh, domain, &[next]);
        Ok(mesh)
    }
}

/// Leaves out the last element that was picked: the one before it becomes the last one.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.select_previous")]
pub struct SelectPrevious {
    /// The kind of the elements.
    pub what: Elements,
}

impl Operation for SelectPrevious {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let domain = self.what.domain();
        let old = selected(mesh)?;
        let last = active(mesh, domain);
        let last = last.ok_or_else(|| OperationError::new("no element was picked"))?;
        let is_left = |it: u32| it != last && old.list(domain)[it as usize];
        let selection = Selection::of_elements(mesh, domain, is_left);
        Ok(with_selection(mesh.clone(), &selection))
    }
}
