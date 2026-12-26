//! Measures, in the unit that is the easiest to read.

/// A length.
///
/// # Arguments
///
/// * `meters` - The length.
pub fn readable_length(meters: f32) -> String {
    match meters {
        ..0.01 => format!("{:.2} mm", meters * 1e3),
        ..1.0 => format!("{:.2} cm", meters * 1e2),
        ..1000.0 => format!("{meters:.3} m"),
        _ => format!("{:.3} km", meters / 1e3),
    }
}

/// An area.
///
/// # Arguments
///
/// * `square_meters` - The area.
pub fn readable_area(square_meters: f32) -> String {
    match square_meters {
        ..1e-4 => format!("{:.2} mm²", square_meters * 1e6),
        ..1.0 => format!("{:.2} cm²", square_meters * 1e4),
        ..1e6 => format!("{square_meters:.3} m²"),
        _ => format!("{:.3} km²", square_meters / 1e6),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_have_few_digits() {
        let lengths = [0.002, 0.25, 2.5, 1500.0].map(readable_length);
        assert_eq!(lengths, ["2.00 mm", "25.00 cm", "2.500 m", "1.500 km"]);
        let areas = [0.000_05, 0.25, 2.5, 3e6].map(readable_area);
        assert_eq!(areas, ["50.00 mm²", "2500.00 cm²", "2.500 m²", "3.000 km²"]);
    }
}
