/// Cuts a closed line each time it comes back to the same vertex, and returns the lines that have
/// room for a face: those with at least three vertices.
///
/// # Arguments
///
/// * `line` - The vertices of the line, each with what goes with it.
pub fn simple_loops<T>(line: impl IntoIterator<Item = (u32, T)>) -> Vec<Vec<(u32, T)>> {
    let mut found = Vec::new();
    let mut open: Vec<(u32, T)> = Vec::new();
    for (vertex, value) in line {
        if let Some(start) = open.iter().position(|(other, _)| *other == vertex) {
            found.push(open.split_off(start));
        }
        open.push((vertex, value));
    }
    found.push(open);
    found.retain(|line| line.len() > 2);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_cut_where_it_touches_itself() {
        let loops = |line: &[u32]| {
            let loops = simple_loops(line.iter().map(|vertex| (*vertex, ()))).into_iter();
            let loops = loops.map(|line| line.into_iter().map(|(vertex, ())| vertex).collect());
            loops.collect::<Vec<Vec<_>>>()
        };
        assert_eq!(loops(&[1, 2, 3]), [[1, 2, 3]]);
        assert_eq!(loops(&[1, 1, 2, 3]), [[1, 2, 3]]);
        assert_eq!(loops(&[0, 1, 0, 3, 4]), [[0, 3, 4]]);
        assert_eq!(loops(&[0, 1, 2, 3, 4, 2]), [[2, 3, 4], [0, 1, 2]]);
        assert!(loops(&[0, 1, 0]).is_empty());
    }
}
