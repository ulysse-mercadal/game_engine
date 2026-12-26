use crate::Changed;
use crate::holds::Hold;
use crate::surface::{Detail, DetailSurface, middle};
use edit_mesh_types::Mix;
use glam::Vec3;

/// The least that a triangle can look the same way as before, as the cosine of an angle.
const SAME_WAY: f32 = 0.3;

/// What an edge becomes.
#[derive(Clone, Copy, Debug)]
struct Merge {
    /// The vertex that is left.
    kept: u32,
    gone: u32,
    /// Whether it goes to the middle of the edge, or stays where it is.
    is_middle: bool,
}

impl DetailSurface {
    /// Merges the ends of the edges that are too short, the shortest one first.
    ///
    /// # Arguments
    ///
    /// * `triangles` - Where to look.
    /// * `detail` - How long the edges have to be.
    /// * `shortest` - The shortest edge that is not merged.
    /// * `is_in` - Whether to work on a triangle.
    pub(crate) fn merge_short(
        &mut self,
        triangles: &[u32],
        detail: &Detail,
        shortest: f32,
        is_in: &impl Fn(&Self, u32) -> bool,
    ) -> Changed {
        let mut changed = Changed::default();
        for ends in self.short(triangles, shortest, is_in) {
            if self.length_squared(ends) >= shortest * shortest {
                continue;
            }
            let sides = self.along(ends);
            let merge = self.merge_of(ends, &sides, is_in);
            if let Some(merge) = merge.filter(|it| self.can_merge(*it, &sides, detail)) {
                self.merge(merge, &sides);
                changed.edges += 1;
                changed.triangles.extend(sides);
                let near = self.neighbors(merge.kept).into_iter();
                changed
                    .triangles
                    .extend(near.flat_map(|vertex| self.around(vertex)));
            }
        }
        changed
    }

    /// The edges that are too short, the shortest one first.
    ///
    /// # Arguments
    ///
    /// * `triangles` - Where to look.
    /// * `shortest` - The shortest edge that is not merged.
    /// * `is_in` - Whether to work on a triangle.
    fn short(
        &self,
        triangles: &[u32],
        shortest: f32,
        is_in: &impl Fn(&Self, u32) -> bool,
    ) -> Vec<[u32; 2]> {
        let shortest = shortest * shortest;
        let known = triangles.iter().filter_map(|triangle| {
            let [a, b, c] = self.vertices(*triangle)?;
            let edges = [[a, b], [b, c], [c, a]].map(|ends| (self.length_squared(ends), ends));
            let is_short = edges.iter().any(|(length, _)| *length < shortest);
            (is_short && is_in(self, *triangle)).then_some(edges)
        });
        let short = known.flatten().filter(|(length, _)| *length < shortest);
        let mut short: Vec<_> = short
            .map(|(length, [a, b])| (length, [a.min(b), a.max(b)]))
            .collect();
        short.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        short.dedup();
        short.into_iter().map(|(_, ends)| ends).collect()
    }

    /// What an edge becomes, for the lines and the other triangles that have to stay not to move. `None` if both ends have
    /// to stay.
    ///
    /// # Arguments
    ///
    /// * `ends` - The ends of the edge.
    /// * `sides` - The triangles on both sides of it.
    /// * `is_in` - Whether to work on a triangle.
    fn merge_of(
        &self,
        ends: [u32; 2],
        sides: &[u32],
        is_in: &impl Fn(&Self, u32) -> bool,
    ) -> Option<Merge> {
        if !(1..=2).contains(&sides.len()) {
            return None;
        }
        let [one, other] = ends;
        let is_line = self.is_line(ends, sides);
        let hold = |end: u32| match self.around(end).iter().all(|it| is_in(self, *it)) {
            true => self.hold(end),
            false => Hold::Point,
        };
        let (kept, gone, is_middle) = match ends.map(hold) {
            [Hold::Free, Hold::Free] => (one, other, true),
            [Hold::Line, Hold::Line] if is_line => (one, other, true),
            [_, Hold::Free] => (one, other, false),
            [Hold::Free, _] => (other, one, false),
            [Hold::Point, Hold::Line] if is_line => (one, other, false),
            [Hold::Line, Hold::Point] if is_line => (other, one, false),
            _ => return None,
        };
        Some(Merge {
            kept,
            gone,
            is_middle,
        })
    }

    /// Where the vertex goes that is left of an edge.
    ///
    /// # Arguments
    ///
    /// * `merge` - What the edge becomes.
    fn goal(&self, merge: Merge) -> Vec3 {
        let [kept, gone] = [merge.kept, merge.gone].map(|end| self.place(end));
        match merge.is_middle {
            true => kept.midpoint(gone),
            false => kept,
        }
    }

    /// Whether the surface stays whole, without a fold or an edge that is too long, once an edge is a single vertex.
    ///
    /// # Arguments
    ///
    /// * `merge` - What the edge becomes.
    /// * `sides` - The triangles on both sides of it.
    /// * `detail` - How long the edges have to be.
    fn can_merge(&self, merge: Merge, sides: &[u32], detail: &Detail) -> bool {
        let ends = [merge.kept, merge.gone];
        let place = self.goal(merge);
        let [near, far] = ends.map(|end| self.neighbors(end));
        let shared = near.iter().filter(|it| far.contains(it));
        let shared: Vec<_> = shared.copied().collect();
        if shared.len() != sides.len() || !shared.iter().all(|it| self.can_lose_one(*it)) {
            return false;
        }
        let around = near.iter().chain(&far).filter(|it| !ends.contains(it));
        let longest = detail.longest * detail.longest;
        let mut lengths = around.map(|it| self.place(*it).distance_squared(place));
        if lengths.any(|length| length > longest) {
            return false;
        }
        let moved = ends.into_iter().flat_map(|end| self.around(end));
        let mut moved = moved.filter(|triangle| !sides.contains(triangle));
        moved.all(|triangle| self.keeps_way(*triangle, ends, place))
    }

    /// Whether there is still a surface around a vertex without one of its triangles.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    fn can_lose_one(&self, vertex: u32) -> bool {
        let count = self.around(vertex).len();
        let is_open = || {
            let mut neighbors = self.neighbors(vertex).into_iter();
            neighbors.any(|other| self.along([vertex, other]).len() == 1)
        };
        count > 3 || (count > 1 && is_open())
    }

    /// Whether a triangle still looks the same way once some of its vertices moved.
    ///
    /// # Arguments
    ///
    /// * `triangle` - The triangle.
    /// * `moved` - The vertices that move.
    /// * `place` - Where they go.
    fn keeps_way(&self, triangle: u32, moved: [u32; 2], place: Vec3) -> bool {
        let Some(vertices) = self.vertices(triangle) else {
            return false;
        };
        let way = |[a, b, c]: [Vec3; 3]| (b - a).cross(c - a).normalize_or_zero();
        let before = way(vertices.map(|vertex| self.place(vertex)));
        let after = way(vertices.map(|vertex| match moved.contains(&vertex) {
            true => place,
            false => self.place(vertex),
        }));
        after != Vec3::ZERO && (before == Vec3::ZERO || before.dot(after) > SAME_WAY)
    }

    /// Makes a single vertex of an edge.
    ///
    /// # Arguments
    ///
    /// * `merge` - What the edge becomes.
    /// * `sides` - The triangles on both sides of it. They are gone.
    fn merge(&mut self, merge: Merge, sides: &[u32]) {
        let Merge { kept, gone, .. } = merge;
        let corners = self.corners_after(merge, sides);
        self.marks.merge(kept, gone, &self.neighbors(gone));
        self.places[kept as usize] = self.goal(merge);
        if merge.is_middle {
            self.from[kept as usize] = middle(self.from(kept), self.from(gone));
        }
        for side in sides {
            self.remove(*side);
        }
        for triangle in std::mem::take(&mut self.around[gone as usize]) {
            if let Some(it) = &mut self.triangles[triangle as usize] {
                let kept = |vertex| if vertex == gone { kept } else { vertex };
                it.vertices = it.vertices.map(kept);
            }
            self.around[kept as usize].push(triangle);
        }
        for (triangle, from) in corners {
            self.set_corner_from(triangle, kept, from);
        }
    }

    /// What the corners at an edge are made from once it is a single vertex: what the triangles beside the edge have there,
    /// on the same side of a cut in the image. Those that do not change are left out.
    ///
    /// # Arguments
    ///
    /// * `merge` - What the edge becomes.
    /// * `sides` - The triangles on both sides of it.
    fn corners_after(&self, merge: Merge, sides: &[u32]) -> Vec<(u32, Mix)> {
        let ends = match merge.is_middle {
            true => &[merge.gone, merge.kept][..],
            false => &[merge.gone],
        };
        let goal = |side: u32| {
            let kept = self.corner_from(side, merge.kept)?;
            let gone = self.corner_from(side, merge.gone)?;
            Some(match merge.is_middle {
                true => middle(kept, gone),
                false => kept.clone(),
            })
        };
        let corners = ends.iter().flat_map(|end| {
            let around = self.around(*end).iter().copied();
            let left = around.filter(|triangle| !sides.contains(triangle));
            left.filter_map(|triangle| {
                let gap = |side: &u32| self.uv_gap([triangle, *side], *end);
                let side = sides.iter().min_by(|a, b| gap(a).total_cmp(&gap(b)))?;
                Some((triangle, goal(*side)?))
            })
        });
        corners.collect()
    }

    /// Changes what a corner is made from.
    ///
    /// # Arguments
    ///
    /// * `triangle` - The triangle.
    /// * `vertex` - The vertex of the corner.
    /// * `from` - The corners of the mesh.
    fn set_corner_from(&mut self, triangle: u32, vertex: u32, from: Mix) {
        self.mark(triangle);
        if let Some(it) = &mut self.triangles[triangle as usize]
            && let Some(place) = it.vertices.iter().position(|it| *it == vertex)
        {
            it.from[place] = from;
        }
    }

    /// Removes a triangle.
    ///
    /// # Arguments
    ///
    /// * `triangle` - The triangle.
    fn remove(&mut self, triangle: u32) {
        self.mark(triangle);
        let Some(old) = self.triangles[triangle as usize].take() else {
            return;
        };
        for vertex in old.vertices {
            self.around[vertex as usize].retain(|it| *it != triangle);
        }
        self.free.push(triangle);
    }
}
