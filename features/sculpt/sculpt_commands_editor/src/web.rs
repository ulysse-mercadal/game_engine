use glam::DVec3;
use mesh_tools_types::in_parallel;
use std::collections::BTreeMap;
use std::ops::Range;

/// Fewer points than this are faster to compute one after the other.
const FEW: usize = 4096;

/// A web with fewer points than this is not made coarser.
const COARSEST: usize = 50;

/// The part of the way that a point goes each time to where its springs want it. With more, some webs would never rest.
const PART: f64 = 0.6;

/// How many times the points move before and after the coarser web does.
const PASSES: usize = 2;

/// The same for the coarsest one.
const LAST_PASSES: usize = 60;

/// Points held together by springs, and by what is around them.
struct Web {
    /// Where the springs of each point start in the lists that follow, then where the last one ends.
    starts: Vec<usize>,
    others: Vec<usize>,
    strengths: Vec<f64>,
    /// How strong everything that holds each point is.
    sums: Vec<f64>,
}

/// A web, with coarser and coarser ones that move many of its points at once.
pub struct Webs {
    all: Vec<Web>,
    /// For each web but the last one, the point of the next one that takes each of its points along.
    parents: Vec<Vec<usize>>,
}

impl Web {
    /// The springs of a point.
    ///
    /// # Arguments
    ///
    /// * `point` - The point.
    fn springs(&self, point: usize) -> Range<usize> {
        self.starts[point]..self.starts[point + 1]
    }

    /// A web from the springs of each point.
    ///
    /// # Arguments
    ///
    /// * `springs` - Where those of each point go, and how strong they are.
    /// * `sums` - How strong everything that holds each point is.
    fn new<I: IntoIterator<Item = (usize, f64)>>(
        springs: impl Iterator<Item = I>,
        sums: Vec<f64>,
    ) -> Self {
        let mut web = Self {
            starts: vec![0],
            others: Vec::new(),
            strengths: Vec::new(),
            sums,
        };
        for springs in springs {
            for (other, strength) in springs {
                web.others.push(other);
                web.strengths.push(strength);
            }
            web.starts.push(web.others.len());
        }
        web
    }

    /// How hard each point is pulled.
    ///
    /// # Arguments
    ///
    /// * `places` - Where the points are.
    fn pull(&self, places: &[DVec3]) -> Vec<DVec3> {
        each(places.len(), |point| {
            let springs = self.springs(point);
            let pulls = springs.map(|it| places[self.others[it]] * self.strengths[it]);
            places[point] * self.sums[point] - pulls.sum::<DVec3>()
        })
    }

    /// Lets the points move a little to where they are pulled as hard as wanted.
    ///
    /// # Arguments
    ///
    /// * `places` - Where they are.
    /// * `wanted` - How hard to pull each one.
    fn relax(&self, places: &[DVec3], wanted: &[DVec3]) -> Vec<DVec3> {
        let pull = self.pull(places);
        each(places.len(), |point| {
            places[point] + (wanted[point] - pull[point]) * (PART / self.sums[point])
        })
    }

    /// Puts each point with its neighbors. Gives the number of what each one is in, and how many there are.
    fn gathered(&self) -> (Vec<usize>, usize) {
        const NOTHING: usize = usize::MAX;
        let count = self.sums.len();
        let mut parents = vec![NOTHING; count];
        let mut next = 0;
        for point in 0..count {
            let near = &self.others[self.springs(point)];
            let is_free = |it: &usize| parents[*it] == NOTHING;
            if is_free(&point) && near.iter().all(is_free) {
                near.iter().for_each(|it| parents[*it] = next);
                parents[point] = next;
                next += 1;
            }
        }
        for point in 0..count {
            if parents[point] != NOTHING {
                continue;
            }
            let springs = self.springs(point);
            let known = springs.filter(|it| parents[self.others[*it]] != NOTHING);
            let strongest = known.max_by(|a, b| self.strengths[*a].total_cmp(&self.strengths[*b]));
            parents[point] = strongest.map_or(next, |it| parents[self.others[it]]);
            next += usize::from(strongest.is_none());
        }
        (parents, next)
    }

    /// The web between groups of points.
    ///
    /// # Arguments
    ///
    /// * `parents` - The group of each point.
    /// * `count` - How many groups there are.
    fn coarser(&self, parents: &[usize], count: usize) -> Self {
        let mut springs = vec![BTreeMap::new(); count];
        let mut sums = vec![0.0; count];
        for (point, parent) in parents.iter().enumerate() {
            sums[*parent] += self.sums[point];
            for spring in self.springs(point) {
                let other = parents[self.others[spring]];
                let strength = self.strengths[spring];
                if other == *parent {
                    sums[other] -= strength;
                } else {
                    *springs[*parent].entry(other).or_insert(0.0) += strength;
                }
            }
        }
        Self::new(springs.into_iter(), sums)
    }
}

impl Webs {
    /// Links points by springs that all have the same strength.
    ///
    /// # Arguments
    ///
    /// * `near` - What each point is linked to. What has a larger number than the last point does not move.
    pub fn new(near: &[Vec<usize>]) -> Self {
        let springs = near.iter().map(|others| {
            let points = others.iter().filter(|other| **other < near.len());
            points.map(|other| (*other, 1.0))
        });
        let sums = near.iter().map(|others| others.len() as f64).collect();
        let mut web = Web::new(springs, sums);
        let mut webs = Self {
            all: Vec::new(),
            parents: Vec::new(),
        };
        while web.sums.len() > COARSEST {
            let (parents, count) = web.gathered();
            if count == web.sums.len() {
                break;
            }
            let coarser = web.coarser(&parents, count);
            webs.all.push(std::mem::replace(&mut web, coarser));
            webs.parents.push(parents);
        }
        webs.all.push(web);
        webs
    }

    /// Where the points are about when they are pulled as hard as wanted.
    ///
    /// # Arguments
    ///
    /// * `wanted` - How hard to pull each one.
    pub fn rest(&self, wanted: &[DVec3]) -> Vec<DVec3> {
        self.rest_from(0, wanted)
    }

    /// The same for one of the webs, with the help of the coarser ones.
    ///
    /// # Arguments
    ///
    /// * `index` - Which web.
    /// * `wanted` - How hard to pull each of its points.
    fn rest_from(&self, index: usize, wanted: &[DVec3]) -> Vec<DVec3> {
        let web = &self.all[index];
        let relax = |places: Vec<DVec3>, passes: usize| {
            (0..passes).fold(places, |places, _| web.relax(&places, wanted))
        };
        let start = vec![DVec3::ZERO; wanted.len()];
        let Some(parents) = self.parents.get(index) else {
            return relax(start, LAST_PASSES);
        };
        let mut places = relax(start, PASSES);
        let pull = web.pull(&places);
        let mut left = vec![DVec3::ZERO; self.all[index + 1].sums.len()];
        for (point, parent) in parents.iter().enumerate() {
            left[*parent] += wanted[point] - pull[point];
        }
        let moves = self.rest_from(index + 1, &left);
        for (place, parent) in places.iter_mut().zip(parents) {
            *place += moves[*parent];
        }
        relax(places, PASSES)
    }
}

/// Computes something for each number, several at once if there are many.
///
/// # Arguments
///
/// * `count` - How many there are.
/// * `compute` - Gives it for one.
pub fn each(count: usize, compute: impl Fn(usize) -> DVec3 + Sync) -> Vec<DVec3> {
    match count < FEW {
        true => (0..count).map(compute).collect(),
        false => in_parallel(count, compute),
    }
}
