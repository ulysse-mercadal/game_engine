use glam::Vec3;
use sculpt_types::SculptSurface;
use std::collections::VecDeque;

/// The number of the vertices that nothing found yet.
const UNKNOWN: u32 = 0;

/// The number of those around the brush. The parts beyond have the next ones.
const NEAR: u32 = 1;

/// What moves together at the end of a body: what is around a brush, and all that is beyond it.
pub struct Limb {
    /// The vertices around the brush.
    pub near: Vec<u32>,
    /// All the others.
    pub beyond: Vec<u32>,
    /// The vertices around the brush that are beside the body.
    pub joint: Vec<u32>,
    is_held: Vec<bool>,
}

/// A part of the surface that grows from the border of what is around the brush.
struct Part {
    /// Its vertices whose neighbors are known.
    done: Vec<u32>,
    left: VecDeque<u32>,
    /// About how large it is so far.
    area: f32,
}

/// The parts of the surface that the brush does not touch, while they grow.
struct Parts<'a> {
    surface: &'a SculptSurface,
    /// `None` for those that are now in another one.
    all: Vec<Option<Part>>,
    /// The part that each one is now in, by number.
    now_in: Vec<usize>,
    /// The number of each vertex.
    numbers: Vec<u32>,
}

impl Limb {
    /// Finds the limb that a brush holds. The body is the largest part of what is beside it.
    ///
    /// # Arguments
    ///
    /// * `surface` - The surface.
    /// * `first` - The vertex below the brush.
    /// * `center` - Where the brush is.
    /// * `radius` - Its size.
    pub fn new(surface: &SculptSurface, first: u32, center: Vec3, radius: f32) -> Self {
        let mut numbers = vec![UNKNOWN; surface.mesh().positions().len()];
        let mut near = vec![first];
        let mut at = 0;
        numbers[first as usize] = NEAR;
        while let Some(vertex) = near.get(at).copied() {
            for next in surface.visible_neighbors(vertex) {
                let is_near = surface.position(next).distance(center) <= radius;
                if is_near && numbers[next as usize] == UNKNOWN {
                    numbers[next as usize] = NEAR;
                    near.push(next);
                }
            }
            at += 1;
        }
        let mut parts = Parts {
            surface,
            all: Vec::new(),
            now_in: Vec::new(),
            numbers,
        };
        parts.start(&near);
        let body = parts.grow();
        let mut is_held: Vec<_> = parts.numbers.iter().map(|number| *number == NEAR).collect();
        let others = parts.all.into_iter().enumerate();
        let others = others.filter(|(part, _)| Some(*part) != body);
        let mut beyond: Vec<_> = others
            .filter_map(|(_, part)| part)
            .flat_map(|part| part.done)
            .collect();
        for vertex in &beyond {
            is_held[*vertex as usize] = true;
        }
        near.sort_unstable();
        beyond.sort_unstable();
        let is_beside = |vertex: &u32| {
            let mut neighbors = surface.visible_neighbors(*vertex);
            neighbors.any(|next| !is_held[next as usize])
        };
        let joint = near.iter().copied().filter(is_beside).collect();
        Self {
            near,
            beyond,
            joint,
            is_held,
        }
    }

    /// Whether a vertex is in the limb.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    pub fn has(&self, vertex: u32) -> bool {
        self.is_held[vertex as usize]
    }
}

impl Parts<'_> {
    /// Makes a part of each vertex beside some others.
    ///
    /// # Arguments
    ///
    /// * `near` - These others.
    fn start(&mut self, near: &[u32]) {
        let surface = self.surface;
        for next in near.iter().flat_map(|it| surface.visible_neighbors(*it)) {
            if self.numbers[next as usize] != UNKNOWN {
                continue;
            }
            let part = self.all.len();
            self.numbers[next as usize] = part as u32 + NEAR + 1;
            self.now_in.push(part);
            self.all.push(Some(Part {
                done: Vec::new(),
                left: VecDeque::from([next]),
                area: 0.0,
            }));
        }
    }

    /// Lets the smallest part grow, until it is sure which one is the largest. That one is returned, and may not be whole.
    fn grow(&mut self) -> Option<usize> {
        let mut roots: Vec<_> = (0..self.all.len()).collect();
        loop {
            roots.retain(|part| self.all[*part].is_some());
            let area = |part: &usize| self.all[*part].as_ref().map_or(0.0, |it| it.area);
            let largest = roots.iter().copied();
            let largest = largest.max_by(|a, b| area(a).total_cmp(&area(b)).then(b.cmp(a)))?;
            let is_whole = |part: &usize| {
                let part = self.all[*part].as_ref();
                part.is_none_or(|part| part.left.is_empty())
            };
            let growing = roots.iter().copied().filter(|part| !is_whole(part));
            let growing: Vec<_> = growing.collect();
            let smallest = growing.iter().copied();
            let smallest = smallest.min_by(|a, b| area(a).total_cmp(&area(b)));
            let Some(smallest) = smallest.filter(|_| roots.len() > 1 && growing[..] != [largest])
            else {
                return Some(largest);
            };
            self.grow_one(smallest);
        }
    }

    /// Adds what is beside one vertex of a part. The parts that touch each other become one.
    ///
    /// # Arguments
    ///
    /// * `part` - The part.
    fn grow_one(&mut self, part: usize) {
        let surface = self.surface;
        let Some(vertex) = self.all[part].as_mut().and_then(|it| it.left.pop_front()) else {
            return;
        };
        let place = surface.position(vertex);
        let mut area = 0.0;
        let mut count = 0.0;
        for next in surface.visible_neighbors(vertex) {
            area += surface.position(next).distance_squared(place);
            count += 1.0;
            match self.numbers[next as usize] {
                NEAR => {}
                UNKNOWN => {
                    self.numbers[next as usize] = part as u32 + NEAR + 1;
                    if let Some(part) = &mut self.all[part] {
                        part.left.push_back(next);
                    }
                }
                number => self.join(part, self.root((number - NEAR - 1) as usize)),
            }
        }
        if let Some(part) = &mut self.all[part] {
            part.done.push(vertex);
            part.area += area / f32::max(count, 1.0);
        }
    }

    /// The part that another one is now in.
    ///
    /// # Arguments
    ///
    /// * `part` - The other one.
    fn root(&self, part: usize) -> usize {
        let next = |part: &usize| Some(self.now_in[*part]).filter(|next| next != part);
        std::iter::successors(Some(part), next)
            .last()
            .unwrap_or(part)
    }

    /// Puts a part in another one.
    ///
    /// # Arguments
    ///
    /// * `into` - The one that stays.
    /// * `other` - The one that goes in it.
    fn join(&mut self, into: usize, other: usize) {
        if into == other {
            return;
        }
        let Some(gone) = self.all[other].take() else {
            return;
        };
        self.now_in[other] = into;
        if let Some(part) = &mut self.all[into] {
            part.done.extend(gone.done);
            part.left.extend(gone.left);
            part.area += gone.area;
        }
    }
}
