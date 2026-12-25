use crate::patchwork::Around;
use crate::slice::Lines;
use glam::Vec2;
use std::collections::HashMap;
use std::f32::consts::TAU;

/// Follows the sides of the parts of a face.
pub struct Tracer<'a, P> {
    /// The sides and the lines, in the direction that a part on their left follows them.
    sides: Vec<[u32; 2]>,
    /// The ones that start at each vertex.
    from: HashMap<u32, Vec<usize>>,
    place: P,
    lines: &'a Lines,
}

impl<'a, P: Fn(u32) -> Vec2> Tracer<'a, P> {
    /// Lists the sides of a face, and the lines in both directions.
    ///
    /// # Arguments
    ///
    /// * `around` - The corners of the face.
    /// * `lines` - The lines inside of it.
    /// * `place` - Gives where a vertex is seen.
    pub fn new(around: &Around, lines: &'a Lines, place: P) -> Self {
        let nexts = around.iter().cycle().skip(1);
        let sides = around.iter().zip(nexts).map(|(a, b)| [a.0, b.0]);
        let both = lines.edges().flat_map(|[a, b]| [[a, b], [b, a]]);
        let sides: Vec<_> = sides.chain(both).collect();
        let mut from: HashMap<_, Vec<_>> = HashMap::new();
        for (index, [start, _]) in sides.iter().enumerate() {
            from.entry(*start).or_default().push(index);
        }
        Self {
            sides,
            from,
            place,
            lines,
        }
    }

    /// The vertices around each part.
    pub fn parts(&self) -> Vec<Vec<u32>> {
        let mut parts = Vec::new();
        let mut is_used = vec![false; self.sides.len()];
        for first in 0..self.sides.len() {
            let mut part = Vec::new();
            let mut side = first;
            while !std::mem::replace(&mut is_used[side], true) {
                part.push(self.sides[side][0]);
                side = self.next(side);
            }
            parts.extend((!part.is_empty()).then_some(part));
        }
        parts
    }

    /// The side after another one around the same part: the first one on the right of the way back.
    ///
    /// # Arguments
    ///
    /// * `side` - The side.
    fn next(&self, side: usize) -> usize {
        let [start, end] = self.sides[side];
        let choices = &self.from[&end];
        if self.lines.others(end).is_empty() {
            return choices[0];
        }
        let center = (self.place)(end);
        let back = (self.place)(start) - center;
        let turn = |choice: &usize| {
            let other = self.sides[*choice][1];
            let turn = ((self.place)(other) - center)
                .angle_to(back)
                .rem_euclid(TAU);
            if other == start { TAU } else { turn }
        };
        let best = choices.iter().min_by(|a, b| turn(a).total_cmp(&turn(b)));
        best.copied().unwrap_or(choices[0])
    }
}
