use crate::lattice::{Frame, flat, jump, nearest_turns};
use crate::level::Hold;
use crate::lines::Lines;
use glam::{IVec2, Vec3};
use std::cmp::{Ordering, Reverse};
use std::collections::{BinaryHeap, HashMap};

/// An edge is turned if it is longer than this many times the other diagonal.
const TOO_LONG: f32 = 1.05;

/// Two parts of the surface stay apart if they do not look the same way at least this much, as the cosine of an angle.
const SAME_SIDE: f32 = 0.3;

/// Two parts of a line stay apart if they turn more than this, as the cosine of an angle.
const SAME_WAY: f32 = 0.5;

/// More times than this change nothing anymore.
const MOST_TIMES: usize = 8;

/// A corner of the squares.
#[derive(Clone, Copy, Debug)]
pub struct Corner {
    pub frame: Frame,
    /// The middle of the vertices of the surface that went there.
    seat: Vec3,
    /// How many vertices of the surface went there.
    count: f32,
    hold: Hold,
}

/// Triangles between the corners of the squares. It has the same holes and the same parts as the surface that it is made
/// from.
pub struct Net {
    corners: Vec<Corner>,
    /// The triangles around each corner. None for one that was merged in another one.
    around: Vec<Vec<u32>>,
    triangles: Vec<Option<[u32; 3]>>,
    /// The line of the surface that some edges are a part of, from their ends, the lowest one first.
    lines: HashMap<[u32; 2], u32>,
    /// The side of a square.
    size: f32,
}

/// An edge that is merged after those that are shorter.
#[derive(Clone, Copy, Debug)]
struct Waiting {
    /// How long it was on the surface, as a square.
    length: f32,
    ends: [u32; 2],
}

impl Ord for Waiting {
    fn cmp(&self, other: &Self) -> Ordering {
        let length = self.length.total_cmp(&other.length);
        length.then(self.ends.cmp(&other.ends))
    }
}

impl PartialOrd for Waiting {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Waiting {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for Waiting {}

/// What an edge becomes.
struct Merge {
    kept: u32,
    gone: u32,
    corner: Corner,
}

impl Net {
    /// One that is still as fine as the surface.
    ///
    /// # Arguments
    ///
    /// * `frames` - The squares around each vertex of the surface.
    /// * `seats` - Where each one is.
    /// * `lines` - What stays in place.
    /// * `triangles` - The surface.
    /// * `size` - The side of a square.
    pub fn new(
        frames: Vec<Frame>,
        seats: &[Vec3],
        lines: &Lines,
        triangles: &[[u32; 3]],
        size: f32,
    ) -> Self {
        let mut around = vec![Vec::new(); frames.len()];
        for (index, triangle) in (0..).zip(triangles) {
            for corner in triangle {
                around[*corner as usize].push(index);
            }
        }
        let corners = frames.into_iter().zip(seats).zip(&lines.holds);
        let corners = corners.map(|((frame, seat), hold)| Corner {
            frame,
            seat: *seat,
            count: 1.0,
            hold: *hold,
        });
        Self {
            corners: corners.collect(),
            around,
            triangles: triangles.iter().copied().map(Some).collect(),
            lines: lines.line_of.clone(),
            size,
        }
    }

    /// Makes the triangles as large as halves of squares.
    pub fn grow(&mut self) {
        for _ in 0..MOST_TIMES {
            let count = self.merge_all() + self.turn_all();
            if count == 0 {
                break;
            }
        }
    }

    /// Where a corner is, close to the surface.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner.
    pub fn place(&self, corner: u32) -> Vec3 {
        self.corners[corner as usize].seat
    }

    /// The triangles that are left.
    pub fn triangles(&self) -> impl Iterator<Item = (u32, [u32; 3])> + '_ {
        let all = (0..).zip(&self.triangles);
        all.filter_map(|(index, triangle)| Some((index, (*triangle)?)))
    }

    /// Every edge once, with its lowest end first.
    pub fn edges(&self) -> Vec<[u32; 2]> {
        let edges = self
            .triangles()
            .flat_map(|(_, [a, b, c])| [[a, b], [b, c], [c, a]]);
        let mut edges: Vec<_> = edges.map(in_order).collect();
        edges.sort_unstable();
        edges.dedup();
        edges
    }

    /// The triangles beside an edge.
    ///
    /// # Arguments
    ///
    /// * `ends` - The ends of the edge.
    pub fn along(&self, ends: [u32; 2]) -> Vec<u32> {
        let around = self.around[ends[0] as usize].iter().copied();
        let has_other = |it: &u32| self.corners_of(*it).contains(&ends[1]);
        around.filter(has_other).collect()
    }

    /// The corner of a triangle that is not on one of its edges. `None` if the triangle does not have the edge.
    ///
    /// # Arguments
    ///
    /// * `triangle` - The triangle.
    /// * `ends` - The ends of the edge.
    pub fn apex(&self, triangle: u32, ends: [u32; 2]) -> Option<u32> {
        let corners = self.corners_of(triangle);
        corners.into_iter().find(|corner| !ends.contains(corner))
    }

    /// The ends of an edge in the order that a triangle goes through them.
    ///
    /// # Arguments
    ///
    /// * `triangle` - The triangle.
    /// * `ends` - The ends of the edge.
    pub fn turned(&self, triangle: u32, ends: [u32; 2]) -> [u32; 2] {
        let [one, other] = ends;
        let [a, b, c] = self.corners_of(triangle);
        match [[a, b], [b, c], [c, a]].contains(&ends) {
            true => ends,
            false => [other, one],
        }
    }

    /// The line of the surface that an edge is a part of. `None` if it does not have to stay.
    ///
    /// # Arguments
    ///
    /// * `ends` - The ends of the edge.
    pub fn line(&self, ends: [u32; 2]) -> Option<u32> {
        self.lines.get(&in_order(ends)).copied()
    }

    /// The corners of a triangle. None of them is one if it is gone.
    ///
    /// # Arguments
    ///
    /// * `triangle` - The triangle.
    fn corners_of(&self, triangle: u32) -> [u32; 3] {
        self.triangles[triangle as usize].unwrap_or([u32::MAX; 3])
    }

    /// The corners that an edge links to one.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner.
    fn neighbors(&self, corner: u32) -> Vec<u32> {
        let around = self.around[corner as usize].iter();
        let all = around.flat_map(|triangle| self.corners_of(*triangle));
        let mut all: Vec<_> = all.filter(|other| *other != corner).collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    /// How long an edge is between the corners of the squares.
    ///
    /// # Arguments
    ///
    /// * `ends` - The ends of the edge.
    fn length(&self, ends: [u32; 2]) -> f32 {
        let [one, other] = ends.map(|end| self.corners[end as usize].frame.place);
        one.distance(other)
    }

    /// Merges the corners that are at the same place of the squares, the closest ones first. Returns how many are gone.
    fn merge_all(&mut self) -> usize {
        let is_same = |ends: &[u32; 2]| {
            let frames = ends.map(|end| &self.corners[end as usize].frame);
            jump(frames, self.size) == IVec2::ZERO
        };
        let same = self.edges().into_iter().filter(is_same);
        let mut waiting: BinaryHeap<_> = same.map(|ends| self.waiting(ends)).collect();
        let mut goals: Vec<_> = (0..self.corners.len() as u32).collect();
        let mut later = Vec::new();
        let mut total = 0;
        let mut before = 0;
        loop {
            while let Some(Reverse(next)) = waiting.pop() {
                let ends = next.ends.map(|end| goal(&mut goals, end));
                if ends[0] == ends[1] {
                    continue;
                }
                let now = self.waiting(ends);
                if now.0.length > next.length {
                    waiting.push(now);
                    continue;
                }
                let Some(merge) = self.merge_of(ends) else {
                    later.push(ends);
                    continue;
                };
                goals[merge.gone as usize] = merge.kept;
                self.merge(&merge);
                total += 1;
            }
            if total == before {
                return total;
            }
            before = total;
            waiting.extend(later.drain(..).map(|ends| self.waiting(ends)));
        }
    }

    /// An edge that waits to be merged after the shorter ones.
    ///
    /// # Arguments
    ///
    /// * `ends` - The ends of the edge.
    fn waiting(&self, ends: [u32; 2]) -> Reverse<Waiting> {
        let [one, other] = ends.map(|end| self.corners[end as usize].seat);
        Reverse(Waiting {
            length: one.distance_squared(other),
            ends,
        })
    }

    /// What an edge becomes once its ends are the same corner. `None` if the surface would not stay whole, or a line would
    /// move.
    ///
    /// # Arguments
    ///
    /// * `ends` - The ends of the edge.
    fn merge_of(&self, ends: [u32; 2]) -> Option<Merge> {
        let sides = self.along(ends);
        let [near, far] = ends.map(|end| self.neighbors(end));
        let shared: Vec<_> = near.iter().filter(|it| far.contains(it)).collect();
        let is_border = sides.len() == 1;
        let keeps_surface = (1..=2).contains(&sides.len())
            && shared.len() == sides.len()
            && shared.iter().all(|corner| self.can_lose_one(**corner))
            && !shared
                .iter()
                .any(|corner| self.is_between_lines(**corner, ends))
            && (is_border || !ends.iter().all(|end| self.is_open(*end)));
        if !keeps_surface {
            return None;
        }
        let [one, other] = ends.map(|end| &self.corners[end as usize]);
        if one.frame.normal.dot(other.frame.normal) < SAME_SIDE {
            return None;
        }
        let (kept, gone, corner) = match [one.hold, other.hold] {
            [Hold::Free, Hold::Free] => (ends[0], ends[1], mean([one, other])),
            [Hold::Point, Hold::Point] => return None,
            [_, Hold::Free] => (ends[0], ends[1], *one),
            [Hold::Free, _] => (ends[1], ends[0], *other),
            _ if self.line(ends).is_none() => return None,
            [Hold::Line(way), Hold::Line(next)] => match way.dot(next).abs() < SAME_WAY {
                true => return None,
                false => (ends[0], ends[1], mean([one, other])),
            },
            [Hold::Point, _] => (ends[0], ends[1], *one),
            [_, Hold::Point] => (ends[1], ends[0], *other),
        };
        Some(Merge { kept, gone, corner })
    }

    /// Whether a corner has a line to both ends of an edge.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner.
    /// * `ends` - The ends of the edge.
    fn is_between_lines(&self, corner: u32, ends: [u32; 2]) -> bool {
        ends.iter().all(|end| self.line([corner, *end]).is_some())
    }

    /// Makes a single corner of an edge.
    ///
    /// # Arguments
    ///
    /// * `merge` - What it becomes.
    fn merge(&mut self, merge: &Merge) {
        let Merge { kept, gone, corner } = *merge;
        self.corners[kept as usize] = corner;
        for other in self.neighbors(gone) {
            let line = self.lines.remove(&in_order([gone, other]));
            if let Some(line) = line.filter(|_| other != kept) {
                self.lines.insert(in_order([kept, other]), line);
            }
        }
        for side in self.along([kept, gone]) {
            self.remove(side);
        }
        for triangle in std::mem::take(&mut self.around[gone as usize]) {
            let corners = self.corners_of(triangle);
            let corners = corners.map(|corner| if corner == gone { kept } else { corner });
            self.triangles[triangle as usize] = Some(corners);
            self.around[kept as usize].push(triangle);
        }
    }

    /// Whether a corner is on the border of the surface.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner.
    fn is_open(&self, corner: u32) -> bool {
        let mut neighbors = self.neighbors(corner).into_iter();
        neighbors.any(|other| self.along([corner, other]).len() == 1)
    }

    /// Whether there is still a surface around a corner without one of its triangles.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner.
    fn can_lose_one(&self, corner: u32) -> bool {
        let count = self.around[corner as usize].len();
        count > 3 || (count > 1 && self.is_open(corner))
    }

    /// Removes a triangle.
    ///
    /// # Arguments
    ///
    /// * `triangle` - The triangle.
    fn remove(&mut self, triangle: u32) {
        for corner in self.triangles[triangle as usize]
            .take()
            .into_iter()
            .flatten()
        {
            self.around[corner as usize].retain(|it| *it != triangle);
        }
    }

    /// Makes the edges that are too long go through the other two corners beside them. Returns how many did.
    fn turn_all(&mut self) -> usize {
        let mut count = 0;
        let mut waiting = self.edges();
        let most = waiting.len() * MOST_TIMES;
        for _ in 0..most {
            let Some(ends) = waiting.pop() else {
                break;
            };
            if let Some(around) = self.turn(ends) {
                waiting.extend(around);
                count += 1;
            }
        }
        count
    }

    /// Makes an edge go through the other two corners beside it if it gets shorter. Returns the edges around it, or `None`
    /// if it stays.
    ///
    /// # Arguments
    ///
    /// * `ends` - The ends of the edge.
    fn turn(&mut self, ends: [u32; 2]) -> Option<[[u32; 2]; 4]> {
        let [one, other] = self.along(ends)[..] else {
            return None;
        };
        let [from, to] = self.turned(one, ends);
        let [left, right] = [self.apex(one, ends)?, self.apex(other, ends)?];
        let has_room = ends.iter().all(|end| self.around[*end as usize].len() > 3);
        let is_new = left != right && self.along([left, right]).is_empty();
        let is_shorter = self.length(ends) > self.length([left, right]) * TOO_LONG;
        if !has_room || !is_new || !is_shorter || self.line(ends).is_some() {
            return None;
        }
        let new = [[from, right, left], [right, to, left]];
        let way = |corners: [u32; 3]| {
            let [a, b, c] = corners.map(|corner| self.corners[corner as usize].frame.place);
            (b - a).cross(c - a)
        };
        let before = way([from, to, left]) + way([to, from, right]);
        if new.iter().any(|it| way(*it).dot(before) <= 0.0) {
            return None;
        }
        for (triangle, corners) in [one, other].into_iter().zip(new) {
            self.remove(triangle);
            self.triangles[triangle as usize] = Some(corners);
            for corner in corners {
                self.around[corner as usize].push(triangle);
            }
        }
        Some([[from, right], [right, to], [to, left], [left, from]].map(in_order))
    }
}

/// The corner that stands for two of them.
///
/// # Arguments
///
/// * `corners` - The two. The first one says what holds it.
fn mean(corners: [&Corner; 2]) -> Corner {
    let counts = corners.map(|corner| corner.count);
    let count = counts[0] + counts[1];
    let blend = |values: [Vec3; 2]| (values[0] * counts[0] + values[1] * counts[1]) / count;
    let frames = corners.map(|corner| corner.frame);
    let normals = frames.map(|frame| frame.normal);
    let normal = blend(normals).try_normalize().unwrap_or(normals[0]);
    let ways = nearest_turns(frames.map(|frame| frame.way), normals);
    Corner {
        frame: Frame {
            place: blend(frames.map(|frame| frame.place)),
            normal,
            way: flat(blend(ways), normal),
        },
        seat: blend(corners.map(|corner| corner.seat)),
        count,
        hold: match corners.map(|corner| corner.hold) {
            [Hold::Line(one), Hold::Line(other)] => {
                Hold::Line((one + other * one.dot(other).signum()).normalize_or_zero())
            }
            [hold, _] => hold,
        },
    }
}

/// The corner that another one was merged in, or itself.
///
/// # Arguments
///
/// * `goals` - Where each corner went. The next ones are found faster.
/// * `corner` - The corner.
fn goal(goals: &mut [u32], mut corner: u32) -> u32 {
    while goals[corner as usize] != corner {
        let next = goals[goals[corner as usize] as usize];
        goals[corner as usize] = next;
        corner = next;
    }
    corner
}

/// The ends of an edge, the lowest one first.
///
/// # Arguments
///
/// * `ends` - The ends.
pub fn in_order(ends: [u32; 2]) -> [u32; 2] {
    [ends[0].min(ends[1]), ends[0].max(ends[1])]
}
