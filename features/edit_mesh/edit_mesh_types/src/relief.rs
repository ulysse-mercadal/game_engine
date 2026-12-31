use crate::{AttributeValue, Domain, EditMeshError, Mix, Values, names};
use glam::Vec3;
use std::sync::Arc;

/// Details over the faces of a mesh, that move with them. Each level cuts the faces of the one before in four.
///
/// Every corner of the mesh has a square of points: the first one is on the vertex of the corner, those of the first row go
/// towards the next corner, and the last one is in the middle of the face. Corners do not depend on each other, so a mesh
/// keeps the details of the faces that a tool leaves as they are.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Relief {
    /// How far each point is from where the level before puts it, for each level.
    levels: Vec<Arc<Vec<Vec3>>>,
    /// What was painted on the last level.
    painted: Vec<Painted>,
}

/// Named values for the points of the last level, or for the small faces between them.
#[derive(Clone, Debug, PartialEq)]
struct Painted {
    name: String,
    /// Vertices or faces.
    domain: Domain,
    values: Arc<Values>,
}

/// Where the square of a corner comes from, when a mesh is made from another one.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Taken {
    /// The corner of the other mesh. `None` for a flat square.
    pub corner: Option<u32>,
    /// Whether its face has its corners in the other order.
    pub is_turned: bool,
    /// Whether the outside of the face is on the other side of the surface.
    pub is_inside_out: bool,
}

impl Relief {
    /// The most levels that a mesh can have. More would have too many points for a single corner.
    pub const MOST_LEVELS: u32 = 12;

    /// Flat details, with nothing painted.
    ///
    /// # Arguments
    ///
    /// * `corners` - How many corners the mesh has.
    /// * `levels` - How many levels there are.
    pub fn flat(corners: usize, levels: u32) -> Self {
        let offsets = |level| Arc::new(vec![Vec3::ZERO; corners * Self::points(level)]);
        Self {
            levels: (1..=levels).map(offsets).collect(),
            painted: Vec::new(),
        }
    }

    /// How many points a side of the square of a corner has.
    ///
    /// # Arguments
    ///
    /// * `level` - The level, from 1.
    pub fn side(level: u32) -> usize {
        (1 << (level - 1)) + 1
    }

    /// How many points the square of a corner has.
    ///
    /// # Arguments
    ///
    /// * `level` - The level, from 1.
    pub fn points(level: u32) -> usize {
        Self::side(level).pow(2)
    }

    /// How many small faces the square of a corner has.
    ///
    /// # Arguments
    ///
    /// * `level` - The level, from 1.
    pub fn cells(level: u32) -> usize {
        (Self::side(level) - 1).pow(2)
    }

    /// How many levels there are.
    pub fn level_count(&self) -> u32 {
        self.levels.len() as u32
    }

    /// How far each point of a level is from where the level before puts it, one corner after the other. The numbers are
    /// along the middle of the first point of its two sides, along the surface across that, and out of it.
    ///
    /// # Arguments
    ///
    /// * `level` - The level, from 1.
    ///
    /// # Panics
    ///
    /// Panics if it is not there.
    pub fn offsets(&self, level: u32) -> &[Vec3] {
        &self.levels[level as usize - 1]
    }

    /// Changes the offsets of a level.
    ///
    /// # Arguments
    ///
    /// * `level` - The level, from 1.
    /// * `offsets` - The new ones, as many as before.
    ///
    /// # Panics
    ///
    /// Panics if the level is not there, or if there is another number of them.
    pub fn set_offsets(&mut self, level: u32, offsets: Vec<Vec3>) {
        let old = &mut self.levels[level as usize - 1];
        assert_eq!(old.len(), offsets.len(), "each point has an offset");
        *old = Arc::new(offsets);
    }

    /// Adds a level after the others, before anything is painted.
    ///
    /// # Arguments
    ///
    /// * `offsets` - The ones of its points, for each corner.
    pub(crate) fn add_level(&mut self, offsets: Vec<Vec3>) {
        self.levels.push(Arc::new(offsets));
    }

    /// Adds flat levels after the others, or removes the last ones. What was painted is forgotten if the last level is
    /// another one.
    ///
    /// # Arguments
    ///
    /// * `levels` - How many levels there are then.
    /// * `corners` - How many corners the mesh has.
    pub fn set_level_count(&mut self, levels: u32, corners: usize) {
        if levels == self.level_count() {
            return;
        }
        self.painted.clear();
        let mut flat = Self::flat(corners, levels);
        flat.levels
            .iter_mut()
            .zip(&self.levels)
            .for_each(|(new, old)| *new = old.clone());
        self.levels = flat.levels;
    }

    /// The same details with flat levels after the others. What is painted goes to the last one.
    ///
    /// # Arguments
    ///
    /// * `levels` - How many levels there are then, at least as many as now.
    /// * `corners` - How many corners the mesh has.
    fn deepened(&self, levels: u32, corners: usize) -> Self {
        let mut deep = self.clone();
        deep.set_level_count(levels, corners);
        let painted = self.painted.iter();
        let painted = painted.map(|it| it.stretched([self.level_count(), levels]));
        deep.painted = painted.collect();
        deep
    }

    /// Paints the last level with the values of the first one, if nothing has this name yet.
    ///
    /// # Arguments
    ///
    /// * `domain` - Vertices for the points, or faces for what is between them.
    /// * `name` - The name of the values.
    /// * `values` - One for each point, or for each face, of the first level.
    pub(crate) fn paint_missing(&mut self, domain: Domain, name: &str, values: Values) {
        let painted = Painted {
            name: name.to_owned(),
            domain,
            values: Arc::new(values),
        };
        if !self.painted.iter().any(|it| it.is_like(&painted)) {
            let painted = painted.stretched([1, self.level_count()]);
            self.painted.push(painted);
        }
    }

    /// What was painted on the last level with a name, one corner after the other. `None` if there is nothing.
    ///
    /// # Arguments
    ///
    /// * `domain` - Vertices for the points, or faces for what is between them.
    /// * `name` - The name.
    pub fn painted<T: AttributeValue>(&self, domain: Domain, name: &str) -> Option<&[T]> {
        let mut all = self.painted.iter();
        let found = all.find(|it| it.domain == domain && it.name == name)?;
        T::read(&found.values)
    }

    /// Paints the last level. Nothing happens without any level.
    ///
    /// # Arguments
    ///
    /// * `domain` - Vertices for the points, or faces for what is between them.
    /// * `name` - The name of the values.
    /// * `values` - One for each. `None` to take them off.
    ///
    /// # Panics
    ///
    /// Panics if there is another number of them.
    pub fn paint<T: AttributeValue>(&mut self, domain: Domain, name: &str, values: Option<Vec<T>>) {
        self.painted
            .retain(|it| it.domain != domain || it.name != name);
        let Some((values, last)) = values.zip(self.levels.last()) else {
            return;
        };
        let corners = last.len() / Self::points(self.level_count());
        let count = corners * self.painted_count(domain);
        assert_eq!(values.len(), count, "each one has a value");
        self.painted.push(Painted {
            name: name.to_owned(),
            domain,
            values: Arc::new(T::store(values)),
        });
    }

    /// How many values each corner has in what is painted.
    ///
    /// # Arguments
    ///
    /// * `domain` - What has the values.
    fn painted_count(&self, domain: Domain) -> usize {
        match domain {
            Domain::Face => Self::cells(self.level_count()),
            _ => Self::points(self.level_count()),
        }
    }

    /// Makes the details larger with the mesh.
    ///
    /// # Arguments
    ///
    /// * `scale` - By how much. Below zero in a mirror.
    pub(crate) fn scale(&mut self, scale: f32) {
        let sides = Vec3::new(1.0, 1.0, scale.signum()) * scale.abs();
        if sides == Vec3::ONE {
            return;
        }
        for offsets in &mut self.levels {
            let offsets = Arc::make_mut(offsets).iter_mut();
            offsets.for_each(|offset| *offset *= sides);
        }
    }

    /// The details of a mesh that is made from another one.
    ///
    /// # Arguments
    ///
    /// * `corners` - Where those of each corner come from.
    pub(crate) fn taken(&self, corners: &[Taken]) -> Self {
        let levels = (1..).zip(&self.levels).map(|(level, offsets)| {
            let sides = corners.iter().flat_map(|taken| {
                let out = if taken.is_inside_out { -1.0 } else { 1.0 };
                let across = if taken.is_turned { -1.0 } else { 1.0 };
                let sides = Vec3::new(1.0, across, out);
                std::iter::repeat_n(sides, Self::points(level))
            });
            let places = places(corners, Self::side(level)).zip(sides);
            let offsets = places.map(|(place, sides)| match place {
                Some(place) => offsets[place] * sides,
                None => Vec3::ZERO,
            });
            Arc::new(offsets.collect())
        });
        let painted = self.painted.iter().map(|painted| {
            let side = self.painted_count(painted.domain).isqrt();
            let places: Vec<_> = places(corners, side).collect();
            Painted {
                values: Arc::new(painted.values.picked(&places)),
                ..painted.clone()
            }
        });
        Self {
            painted: painted.collect(),
            levels: levels.collect(),
        }
    }

    /// The details of two meshes, one after the other. Those with fewer levels are flat after their last one.
    ///
    /// # Arguments
    ///
    /// * `meshes` - The details of each mesh, with how many corners it has.
    pub(crate) fn joined(meshes: [(Option<&Self>, usize); 2]) -> Option<Self> {
        let count = |relief: Option<&Self>| relief.map_or(0, Self::level_count);
        let levels = meshes.iter().map(|(relief, _)| count(*relief)).max()?;
        if levels == 0 {
            return None;
        }
        let [first, second] = meshes.map(|(relief, corners)| {
            let deep = relief.map(|relief| relief.deepened(levels, corners));
            (deep.unwrap_or_else(|| Self::flat(corners, levels)), corners)
        });
        let mut joined = first.0;
        for (offsets, others) in joined.levels.iter_mut().zip(&second.0.levels) {
            Arc::make_mut(offsets).extend_from_slice(others);
        }
        let mut painted: Vec<Painted> = Vec::new();
        let both = joined.painted.iter().chain(&second.0.painted);
        for wanted in both {
            if painted.iter().any(|it| it.is_like(wanted)) {
                continue;
            }
            let parts = [(&joined.painted, first.1), (&second.0.painted, second.1)];
            let parts = parts.map(|(all, corners)| {
                let found = all.iter().find(|it| it.is_like(wanted));
                let count = corners * joined.painted_count(wanted.domain);
                (found.map(|it| it.values.clone()), count)
            });
            painted.push(Painted {
                values: Arc::new(wanted.values.joined(parts)),
                ..wanted.clone()
            });
        }
        joined.painted = painted;
        Some(joined)
    }

    /// The same without what is painted [for tools](names::FOR_TOOLS).
    pub(crate) fn without_tools(&self) -> Self {
        let mut seen = self.clone();
        seen.painted
            .retain(|it| !it.name.starts_with(names::FOR_TOOLS));
        seen
    }

    /// Whether it is for a mesh with this number of corners.
    ///
    /// # Arguments
    ///
    /// * `corners` - How many there are.
    pub(crate) fn fits(&self, corners: usize) -> bool {
        let mut levels = (1..).zip(&self.levels);
        levels.all(|(level, offsets)| offsets.len() == corners * Self::points(level))
            && (!self.levels.is_empty() || self.painted.is_empty())
    }

    /// How much memory it takes besides what it shares with other ones.
    ///
    /// # Arguments
    ///
    /// * `other` - The other ones.
    pub(crate) fn bytes_apart(&self, other: Option<&Self>) -> usize {
        let is_known = |offsets: &&Arc<Vec<Vec3>>| {
            other.is_some_and(|other| other.levels.iter().any(|it| Arc::ptr_eq(it, offsets)))
        };
        let levels = self.levels.iter().filter(|offsets| !is_known(offsets));
        let is_known = |painted: &&Painted| {
            let mut others = other.iter().flat_map(|other| &other.painted);
            others.any(|it| Arc::ptr_eq(&it.values, &painted.values))
        };
        let painted = self.painted.iter().filter(|painted| !is_known(painted));
        levels
            .map(|offsets| size_of_val(offsets.as_slice()))
            .sum::<usize>()
            + painted.map(|it| it.values.bytes()).sum::<usize>()
    }

    /// What is painted: the name, what has the values, and the values.
    pub(crate) fn all_painted(&self) -> impl Iterator<Item = (&str, Domain, &Values)> {
        let painted = self.painted.iter();
        painted.map(|it| (it.name.as_str(), it.domain, &*it.values))
    }

    /// Paints values of any type, once their number is known to be right.
    ///
    /// # Arguments
    ///
    /// * `name` - The name of the values.
    /// * `domain` - What has them.
    /// * `count` - How many corners the mesh has.
    /// * `read` - Gives the values, from how many there have to be.
    ///
    /// # Errors
    ///
    /// Fails if `read` does.
    pub(crate) fn read_painted(
        &mut self,
        name: String,
        domain: Domain,
        count: usize,
        read: impl FnOnce(usize) -> Result<Values, EditMeshError>,
    ) -> Result<(), EditMeshError> {
        let values = read(count.saturating_mul(self.painted_count(domain)))?;
        self.painted.push(Painted {
            name,
            domain,
            values: Arc::new(values),
        });
        Ok(())
    }
}

impl Painted {
    /// Whether another one is called the same, for the same kind of elements.
    ///
    /// # Arguments
    ///
    /// * `other` - The other one.
    fn is_like(&self, other: &Self) -> bool {
        self.domain == other.domain && self.name == other.name
    }

    /// The same on a finer level. The points between the others get what is between their values, and the small faces get the
    /// value of the one that they are in.
    ///
    /// # Arguments
    ///
    /// * `levels` - The level now, then the finer one.
    fn stretched(&self, levels: [u32; 2]) -> Self {
        if levels[0] == levels[1] {
            return self.clone();
        }
        let sides = levels.map(Relief::side);
        let values = match self.domain {
            Domain::Face => {
                let sides = sides.map(|side| side - 1);
                self.values.picked(&finer_cells(self.values.len(), sides))
            }
            _ => self.values.mixed(&finer_points(self.values.len(), sides)),
        };
        Self {
            values: Arc::new(values),
            ..self.clone()
        }
    }
}

/// The small face that each one of finer squares is in.
///
/// # Arguments
///
/// * `count` - How many there are in all the squares.
/// * `sides` - How many there are along a side now, then in the finer squares.
fn finer_cells(count: usize, sides: [usize; 2]) -> Vec<Option<usize>> {
    let [side, fine_side] = sides;
    let steps = fine_side / side;
    let squares = (0..count).step_by(side * side).flat_map(|first| {
        (0..fine_side * fine_side).map(move |index| {
            let (row, column) = (index / fine_side, index % fine_side);
            Some(first + row / steps * side + column / steps)
        })
    });
    squares.collect()
}

/// The points that each one of finer squares is between.
///
/// # Arguments
///
/// * `count` - How many there are in all the squares.
/// * `sides` - How many there are along a side now, then in the finer squares.
fn finer_points(count: usize, sides: [usize; 2]) -> Vec<Mix> {
    let [side, fine_side] = sides;
    let steps = (fine_side - 1) / (side - 1);
    let around = |index: usize| {
        let part = (index % steps) as f32 / steps as f32;
        let ends = [(index / steps, 1.0 - part), (index / steps + 1, part)];
        ends.into_iter().filter(|(_, part)| *part > 0.0)
    };
    let squares = (0..count).step_by(side * side).flat_map(|first| {
        (0..fine_side * fine_side).map(move |index| {
            let rows = around(index / fine_side);
            let parts = rows.flat_map(|(row, down)| {
                let columns = around(index % fine_side);
                columns.map(move |(column, right)| (first + row * side + column, down * right))
            });
            Mix::weighted(parts.map(|(point, part)| (point as u32, part)))
        })
    });
    squares.collect()
}

/// Where each value of some squares comes from. `None` for those of flat squares.
///
/// # Arguments
///
/// * `corners` - Where each square comes from.
/// * `side` - How many values a side of a square has.
fn places(corners: &[Taken], side: usize) -> impl Iterator<Item = Option<usize>> + '_ {
    corners.iter().flat_map(move |taken| {
        let first = taken.corner.map(|corner| corner as usize * side * side);
        let is_turned = taken.is_turned;
        (0..side * side).map(move |index| {
            let (row, column) = (index / side, index % side);
            let inside = match is_turned {
                true => column * side + row,
                false => index,
            };
            Some(first? + inside)
        })
    })
}
