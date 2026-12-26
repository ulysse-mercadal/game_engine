use crate::Changed;
use crate::surface::{Detail, DetailSurface, MOST_TRIANGLES, Triangle, middle};
use std::collections::BinaryHeap;

/// An edge to cut: the square of its length, as bits that are in the same order, then its ends.
type Long = (u32, [u32; 2]);

impl DetailSurface {
    /// Cuts the edges that are too long, the longest one first, and those that are made of them.
    ///
    /// # Arguments
    ///
    /// * `triangles` - Where to look.
    /// * `detail` - How long the edges have to be.
    /// * `is_in` - Whether to work on a triangle.
    pub(crate) fn cut_long(
        &mut self,
        triangles: &[u32],
        detail: &Detail,
        is_in: &impl Fn(&Self, u32) -> bool,
    ) -> Changed {
        let mut changed = Changed::default();
        let mut queue = BinaryHeap::new();
        self.queue_long(triangles, detail, is_in, &mut queue);
        while let Some((_, ends)) = queue.pop() {
            if self.triangle_count() >= MOST_TRIANGLES {
                break;
            }
            let sides = self.along(ends);
            if sides.is_empty() || !self.has_middle(ends) {
                continue;
            }
            let new = self.cut(ends, &sides);
            changed.edges += 1;
            changed.triangles.extend(self.around(new));
            let around = self.around(new).to_vec();
            self.queue_long(&around, detail, is_in, &mut queue);
        }
        changed
    }

    /// Adds the edges of some triangles that are too long.
    ///
    /// # Arguments
    ///
    /// * `triangles` - The triangles.
    /// * `detail` - How long the edges have to be.
    /// * `is_in` - Whether to work on a triangle.
    /// * `queue` - Where to add them.
    fn queue_long(
        &self,
        triangles: &[u32],
        detail: &Detail,
        is_in: &impl Fn(&Self, u32) -> bool,
        queue: &mut BinaryHeap<Long>,
    ) {
        let longest = detail.longest * detail.longest;
        for triangle in triangles {
            let Some([a, b, c]) = self.vertices(*triangle) else {
                continue;
            };
            let edges = [[a, b], [b, c], [c, a]].map(|ends| (self.length_squared(ends), ends));
            let mut long = edges
                .into_iter()
                .filter(|(length, _)| *length > longest)
                .peekable();
            if long.peek().is_some() && is_in(self, *triangle) {
                queue.extend(long.map(|(length, [a, b])| (length.to_bits(), [a.min(b), a.max(b)])));
            }
        }
    }

    /// Whether there is a place between the ends of an edge. Not if they are as close as numbers can be.
    ///
    /// # Arguments
    ///
    /// * `ends` - The ends of the edge.
    fn has_middle(&self, ends: [u32; 2]) -> bool {
        let ends = ends.map(|end| self.place(end));
        !ends.contains(&ends[0].midpoint(ends[1]))
    }

    /// Cuts an edge in the middle, with the triangles on both sides. Returns the new vertex.
    ///
    /// # Arguments
    ///
    /// * `ends` - The ends of the edge.
    /// * `sides` - These triangles.
    fn cut(&mut self, ends: [u32; 2], sides: &[u32]) -> u32 {
        let [one, other] = ends;
        let new = self.places.len() as u32;
        self.places
            .push(self.place(one).midpoint(self.place(other)));
        self.from.push(middle(self.from(one), self.from(other)));
        self.around.push(Vec::new());
        self.marks.cut(ends, new);
        for side in sides {
            self.mark(*side);
            if let Some(half) = self.shorten(*side, ends, new) {
                self.add(half);
            }
        }
        new
    }

    /// Makes a triangle go to the middle of one of its edges. Returns the other half, that is not there yet.
    ///
    /// # Arguments
    ///
    /// * `side` - The triangle.
    /// * `ends` - The ends of the edge. The triangle leaves the last one.
    /// * `new` - The vertex in the middle.
    fn shorten(&mut self, side: u32, ends: [u32; 2], new: u32) -> Option<Triangle> {
        let triangle = self.triangles[side as usize].as_mut()?;
        let places = ends.map(|end| triangle.vertices.iter().position(|it| *it == end));
        let [Some(one), Some(other)] = places else {
            return None;
        };
        let corner = middle(&triangle.from[one], &triangle.from[other]);
        let mut half = triangle.clone();
        (half.vertices[one], half.from[one]) = (new, corner.clone());
        (triangle.vertices[other], triangle.from[other]) = (new, corner);
        self.around[ends[1] as usize].retain(|it| *it != side);
        self.around[new as usize].push(side);
        Some(half)
    }
}
