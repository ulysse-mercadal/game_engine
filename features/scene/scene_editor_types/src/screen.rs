use editor_api::egui::Pos2;

/// How far a point is from a line of the screen.
///
/// # Arguments
///
/// * `point` - The point.
/// * `line` - The ends of the line.
pub fn distance_to_line(point: Pos2, line: [Pos2; 2]) -> f32 {
    let [start, end] = line;
    let along = end - start;
    let share = (point - start).dot(along) / along.length_sq().max(f32::MIN_POSITIVE);
    point.distance(start + along * share.clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_api::egui::pos2;

    #[test]
    fn the_distance_stops_at_the_ends_of_a_line() {
        let line = [pos2(0.0, 0.0), pos2(10.0, 0.0)];
        assert_eq!(distance_to_line(pos2(5.0, 3.0), line), 3.0);
        assert_eq!(distance_to_line(pos2(13.0, 4.0), line), 5.0);
        assert_eq!(distance_to_line(pos2(3.0, 4.0), [line[0]; 2]), 5.0);
    }
}
