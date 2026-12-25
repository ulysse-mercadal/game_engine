//! Large systems of equations where each unknown only depends on a few others.

/// Parts this small are not cut further.
const SMALL: usize = 24;
/// An unknown with this many links, times the square root of how many unknowns there are, is
/// linked to nearly everything.
const CROWDED: f64 = 4.0;

/// A symmetric matrix that was made ready to solve many systems. Its rows are in an order that
/// keeps most of the work away, and it is the product of a triangle, a diagonal and the same
/// triangle turned over.
pub struct System {
    /// The unknown of each row.
    order: Vec<u32>,
    /// Where each column of the triangle ends.
    ends: Vec<usize>,
    rows: Vec<u32>,
    values: Vec<f64>,
    /// What the diagonal is divided by. 0 for an unknown that nothing tells.
    inverses: Vec<f64>,
}

/// Rows of numbers, one after the other.
struct Rows {
    ends: Vec<usize>,
    columns: Vec<u32>,
    values: Vec<f64>,
}

impl Rows {
    /// Entries at the same place are added.
    ///
    /// # Arguments
    ///
    /// * `size` - How many rows there are.
    /// * `entries` - A row, a column and a value each.
    fn new(size: usize, entries: &[(u32, u32, f64)]) -> Self {
        let ends = ends(size, entries.iter().map(|(row, ..)| *row));
        let mut places: Vec<_> = (0..size).map(|row| range(&ends, row).start).collect();
        let mut sorted = vec![(0, 0.0); entries.len()];
        for (row, column, value) in entries {
            let place = &mut places[*row as usize];
            sorted[*place] = (*column, *value);
            *place += 1;
        }
        let mut rows = Self::with_capacity(size, entries.len());
        for row in 0..size {
            let start = rows.columns.len();
            let entries = &mut sorted[range(&ends, row)];
            entries.sort_unstable_by_key(|(column, _)| *column);
            for (column, value) in entries {
                if rows.columns[start..].last() == Some(column) {
                    *rows.values.last_mut().expect("it has as many") += *value;
                } else {
                    rows.columns.push(*column);
                    rows.values.push(*value);
                }
            }
            rows.ends.push(rows.columns.len());
        }
        rows
    }

    /// Rows that are still empty.
    ///
    /// # Arguments
    ///
    /// * `size` - How many rows there will be.
    /// * `count` - How many entries there will be.
    fn with_capacity(size: usize, count: usize) -> Self {
        Self {
            ends: Vec::with_capacity(size),
            columns: Vec::with_capacity(count),
            values: Vec::with_capacity(count),
        }
    }

    /// The same matrix, with its unknowns in another order.
    ///
    /// # Arguments
    ///
    /// * `order` - The old place of each unknown.
    /// * `places` - The new place of each unknown.
    fn reordered(&self, order: &[u32], places: &[u32]) -> Self {
        let mut rows = Self::with_capacity(order.len(), self.values.len());
        for old in order {
            for (column, value) in self.row(*old as usize) {
                rows.columns.push(places[column]);
                rows.values.push(value);
            }
            rows.ends.push(rows.columns.len());
        }
        rows
    }

    /// The columns of a row, with their values.
    ///
    /// # Arguments
    ///
    /// * `row` - Its number.
    fn row(&self, row: usize) -> impl Iterator<Item = (usize, f64)> + '_ {
        let range = range(&self.ends, row);
        let columns = self.columns[range.clone()].iter();
        let columns = columns.map(|column| *column as usize);
        columns.zip(self.values[range].iter().copied())
    }
}

/// Where each list ends, from the list of each item.
///
/// # Arguments
///
/// * `count` - How many lists there are.
/// * `lists` - The list of each item.
fn ends(count: usize, lists: impl Iterator<Item = u32>) -> Vec<usize> {
    let mut ends = vec![0; count];
    lists.for_each(|list| ends[list as usize] += 1);
    let mut end = 0;
    for count in &mut ends {
        end += *count;
        *count = end;
    }
    ends
}

/// Where a list is among the items.
///
/// # Arguments
///
/// * `ends` - Where each list ends.
/// * `list` - Its number.
fn range(ends: &[usize], list: usize) -> std::ops::Range<usize> {
    list.checked_sub(1).map_or(0, |before| ends[before])..ends[list]
}

impl System {
    /// Prepares a matrix, which must be positive.
    ///
    /// # Arguments
    ///
    /// * `size` - How many unknowns there are.
    /// * `entries` - A row, a column and a value each. Those at the same place are added.
    pub fn new(size: usize, entries: &[(u32, u32, f64)]) -> Self {
        let matrix = Rows::new(size, entries);
        let order = order(&matrix);
        let mut places = vec![0; size];
        for (place, unknown) in order.iter().enumerate() {
            places[*unknown as usize] = place as u32;
        }
        Self::factor(&matrix.reordered(&order, &places), order)
    }

    /// Computes the triangle row by row. A row only depends on the columns that are reached from
    /// its entries, going from each column to the first row under it.
    ///
    /// # Arguments
    ///
    /// * `matrix` - The matrix, with its unknowns in this order.
    /// * `order` - The old place of each unknown.
    fn factor(matrix: &Rows, order: Vec<u32>) -> Self {
        let size = order.len();
        let mut reach = Reach::new(size);
        let mut counted = Vec::new();
        for row in 0..size {
            counted.extend_from_slice(reach.of(matrix, row));
        }
        let ends = ends(size, counted.iter().copied());
        let mut system = Self {
            order,
            rows: vec![0; counted.len()],
            values: vec![0.0; counted.len()],
            inverses: vec![0.0; size],
            ends,
        };
        let mut filled: Vec<_> = (0..size)
            .map(|column| range(&system.ends, column).start)
            .collect();
        let mut current = vec![0.0; size];
        reach.restart();
        for row in 0..size {
            let mut diagonal = 0.0;
            for (column, value) in matrix.row(row).filter(|(column, _)| *column <= row) {
                match column == row {
                    true => diagonal = value,
                    false => current[column] = value,
                }
            }
            let whole = diagonal;
            for column in reach.of(matrix, row) {
                let column = *column as usize;
                let value = std::mem::take(&mut current[column]);
                let start = range(&system.ends, column).start;
                let end = filled[column];
                let above = system.rows[start..end]
                    .iter()
                    .zip(&system.values[start..end]);
                for (other, it) in above {
                    current[*other as usize] -= it * value;
                }
                let part = value * system.inverses[column];
                diagonal -= part * value;
                system.rows[end] = row as u32;
                system.values[end] = part;
                filled[column] += 1;
            }
            let is_known = diagonal > whole * 1e-13;
            system.inverses[row] = if is_known { 1.0 / diagonal } else { 0.0 };
        }
        system
    }

    /// Finds the unknowns that give `target`.
    ///
    /// # Arguments
    ///
    /// * `target` - What the matrix has to give, for each row.
    pub fn solve(&self, target: &[f64]) -> Vec<f64> {
        let sorted = self.order.iter().map(|unknown| target[*unknown as usize]);
        let mut sorted: Vec<_> = sorted.collect();
        for column in 0..sorted.len() {
            let value = sorted[column];
            for (row, it) in self.column(column) {
                sorted[row] -= it * value;
            }
        }
        for (value, inverse) in sorted.iter_mut().zip(&self.inverses) {
            *value *= inverse;
        }
        for column in (0..sorted.len()).rev() {
            let known: f64 = self.column(column).map(|(row, it)| it * sorted[row]).sum();
            sorted[column] -= known;
        }
        let mut found = vec![0.0; sorted.len()];
        for (unknown, value) in self.order.iter().zip(sorted) {
            found[*unknown as usize] = value;
        }
        found
    }

    /// The rows of a column of the triangle, with their values.
    ///
    /// # Arguments
    ///
    /// * `column` - Its number.
    fn column(&self, column: usize) -> impl Iterator<Item = (usize, f64)> + '_ {
        let range = range(&self.ends, column);
        let rows = self.rows[range.clone()].iter().map(|row| *row as usize);
        rows.zip(self.values[range].iter().copied())
    }
}

/// Finds which columns a row of the triangle has.
struct Reach {
    /// The first row under each column.
    parents: Vec<u32>,
    /// The last row that went through each column.
    seen: Vec<u32>,
    found: Vec<u32>,
    path: Vec<u32>,
}

impl Reach {
    /// Nothing is reached yet.
    ///
    /// # Arguments
    ///
    /// * `size` - How many unknowns there are.
    fn new(size: usize) -> Self {
        Self {
            parents: vec![u32::MAX; size],
            seen: vec![u32::MAX; size],
            found: Vec::new(),
            path: Vec::new(),
        }
    }

    fn restart(&mut self) {
        self.seen.fill(u32::MAX);
    }

    /// The columns that a row depends on. Each one comes before those that depend on it. Rows must
    /// be asked for in order.
    ///
    /// # Arguments
    ///
    /// * `matrix` - The matrix.
    /// * `row` - The number of the row.
    fn of(&mut self, matrix: &Rows, row: usize) -> &[u32] {
        self.found.clear();
        self.seen[row] = row as u32;
        for (start, _) in matrix.row(row).filter(|(column, _)| *column < row) {
            let mut column = start;
            while self.seen[column] != row as u32 {
                self.seen[column] = row as u32;
                self.path.push(column as u32);
                let parent = &mut self.parents[column];
                if *parent == u32::MAX {
                    *parent = row as u32;
                }
                column = *parent as usize;
            }
            self.found.extend(self.path.drain(..).rev());
        }
        self.found.reverse();
        &self.found
    }
}

/// An order of the unknowns where few of them depend on each other: the matrix is cut in two
/// parts by a thin line of unknowns, which come last, and each part is cut again. Those that are
/// linked to nearly everything, such as the tip of a cone, come after all the others.
///
/// # Arguments
///
/// * `matrix` - The matrix. Only what is linked matters, not the values.
fn order(matrix: &Rows) -> Vec<u32> {
    let size = matrix.ends.len();
    let mut cutter = Cutter {
        matrix,
        parts: vec![0; size],
        levels: vec![0; size],
        next: 1,
    };
    let mut order = Vec::with_capacity(size);
    let most = SMALL.max((CROWDED * (size as f64).sqrt()) as usize);
    let is_crowded = |unknown: &u32| range(&matrix.ends, *unknown as usize).len() > most;
    let (crowded, others): (Vec<_>, Vec<_>) = (0..size as u32).partition(is_crowded);
    crowded
        .iter()
        .for_each(|unknown| cutter.parts[*unknown as usize] = u32::MAX);
    order.extend(crowded);
    let mut waiting = vec![others];
    while let Some(part) = waiting.pop() {
        if part.len() <= SMALL {
            order.extend(part);
            continue;
        }
        let [line, one, other] = cutter.cut(part);
        order.extend(line);
        waiting.extend([one, other]);
    }
    order.reverse();
    order
}

struct Cutter<'a> {
    matrix: &'a Rows,
    /// Which part each unknown is in.
    parts: Vec<u32>,
    /// How far each unknown is from the start of a walk.
    levels: Vec<u32>,
    next: u32,
}

impl Cutter<'_> {
    /// Returns a line, then what is on each side of it.
    /// What is reached last from anywhere is at an end of the part, which makes a short line. A
    /// part in several pieces is cut between them.
    ///
    /// # Arguments
    ///
    /// * `part` - The unknowns to cut.
    fn cut(&mut self, part: Vec<u32>) -> [Vec<u32>; 3] {
        let reached = self.walk(part[0]);
        let reached = self.walk(reached[reached.len() - 1]);
        let number = self.parts[part[0] as usize];
        if reached.len() < part.len() {
            let is_left = |unknown: &u32| self.parts[*unknown as usize] != number;
            let left = part.into_iter().filter(is_left).collect();
            return [Vec::new(), self.split(reached), left];
        }
        let level = |unknown: &u32| self.levels[*unknown as usize];
        let middle = level(&reached[reached.len() / 2]);
        if level(&reached[reached.len() - 1]) < 2 {
            return [reached, Vec::new(), Vec::new()];
        }
        let end = reached.partition_point(|unknown| level(unknown) <= middle);
        let start = reached.partition_point(|unknown| level(unknown) < middle);
        let line = reached[start..end].to_vec();
        let [near, far] = [&reached[..start], &reached[end..]].map(<[u32]>::to_vec);
        self.split(line.clone());
        [line, self.split(near), self.split(far)]
    }

    /// Makes a new part.
    ///
    /// # Arguments
    ///
    /// * `unknowns` - What it is made of.
    fn split(&mut self, unknowns: Vec<u32>) -> Vec<u32> {
        for unknown in &unknowns {
            self.parts[*unknown as usize] = self.next;
        }
        self.next += 1;
        unknowns
    }

    /// The unknowns of a part that are linked to one of them, the closest first. They become
    /// another part.
    ///
    /// # Arguments
    ///
    /// * `start` - The unknown to start from.
    fn walk(&mut self, start: u32) -> Vec<u32> {
        let part = self.parts[start as usize];
        let next = self.next;
        self.next += 1;
        self.parts[start as usize] = next;
        self.levels[start as usize] = 0;
        let mut reached = vec![start];
        let mut done = 0;
        while let Some(from) = reached.get(done).map(|unknown| *unknown as usize) {
            for (other, _) in self.matrix.row(from) {
                if self.parts[other] == part {
                    self.parts[other] = next;
                    self.levels[other] = self.levels[from] + 1;
                    reached.push(other as u32);
                }
            }
            done += 1;
        }
        reached
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A net of ropes held at its border, with two unknowns that are not linked to the others, and
    /// one that nothing tells. Most of the triangle stays empty.
    #[test]
    fn it_finds_the_unknowns() {
        let side = 40;
        let place = |x: u32, y: u32| y * side + x;
        let mut entries = Vec::new();
        for y in 0..side {
            for x in 0..side {
                let here = place(x, y);
                entries.push((here, here, 4.1));
                let others = [
                    (x > 0, here.wrapping_sub(1)),
                    (x + 1 < side, here + 1),
                    (y > 0, here.wrapping_sub(side)),
                    (y + 1 < side, here + side),
                ];
                let others = others.into_iter().filter(|(is_there, _)| *is_there);
                entries.extend(others.map(|(_, other)| (here, other, -1.0)));
            }
        }
        let size = (side * side) as usize;
        entries.extend([
            (size as u32, size as u32, 2.0),
            (size as u32 + 1, size as u32 + 1, 4.0),
        ]);
        let expected: Vec<_> = (0..size + 3).map(|it| ((it * 7) % 13) as f64).collect();
        let mut target = vec![0.0; size + 3];
        for (row, column, value) in &entries {
            target[*row as usize] += value * expected[*column as usize];
        }
        let system = System::new(size + 3, &entries);
        let found = system.solve(&target);
        for (found, expected) in found.iter().zip(&expected).take(size + 2) {
            assert!((found - expected).abs() < 1e-9, "{found} {expected}");
        }
        assert_eq!(found[size + 2], 0.0);
        assert!(system.values.len() < size * 25, "{}", system.values.len());
    }
}
