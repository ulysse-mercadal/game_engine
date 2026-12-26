use editor_api::egui::Pos2;
use engine_api::ecs::Resource;
use glam::Vec3;

/// A distance, or an angle once the user bent it. Places are in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ruler {
    pub ends: [Vec3; 2],
    /// Where both sides of the angle meet. `None` for a straight ruler.
    pub bend: Option<Vec3>,
}

/// A part of a ruler that the user can move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Start,
    End,
    /// Bends the ruler.
    Middle,
}

/// The rulers of the user. They stay until they are removed, or the editor is closed.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
#[resource(id = "measure_tool.rulers")]
pub struct Rulers {
    pub all: Vec<Ruler>,
    /// The last one that the user touched.
    pub chosen: Option<usize>,
    /// What the user moves with the mouse.
    pub held: Option<HeldPart>,
}

/// A part of the chosen ruler that the user holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeldPart {
    pub part: Part,
    /// Where they pressed the mouse. `None` once they moved it.
    pub pressed: Option<Pos2>,
    /// The ruler as it was. `None` for a new one.
    pub before: Option<Ruler>,
}

impl Ruler {
    /// Where a part is.
    ///
    /// # Arguments
    ///
    /// * `part` - The part.
    pub fn place(&self, part: Part) -> Vec3 {
        let [start, end] = self.ends;
        match part {
            Part::Start => start,
            Part::End => end,
            Part::Middle => self.bend.unwrap_or_else(|| start.midpoint(end)),
        }
    }

    /// Moves a part.
    ///
    /// # Arguments
    ///
    /// * `part` - The part.
    /// * `place` - Where it goes.
    pub fn move_part(&mut self, part: Part, place: Vec3) {
        match part {
            Part::Start => self.ends[0] = place,
            Part::End => self.ends[1] = place,
            Part::Middle => self.bend = Some(place),
        }
    }

    /// Its points, from one end to the other.
    pub fn line(&self) -> Vec<Vec3> {
        let [start, end] = self.ends;
        [Some(start), self.bend, Some(end)]
            .into_iter()
            .flatten()
            .collect()
    }

    /// What the user reads on it: the angle in degrees, or else the length in meters.
    pub fn text(&self) -> String {
        let [start, end] = self.ends;
        match self.bend {
            Some(bend) => {
                let angle = (start - bend).angle_between(end - bend).to_degrees();
                format!("{angle:.1}°")
            }
            None => length(start.distance(end)),
        }
    }
}

/// A length, in the unit that is the easiest to read.
///
/// # Arguments
///
/// * `meters` - The length.
pub fn length(meters: f32) -> String {
    match meters {
        ..0.01 => format!("{:.2} mm", meters * 1000.0),
        ..1.0 => format!("{:.2} cm", meters * 100.0),
        ..1000.0 => format!("{meters:.3} m"),
        _ => format!("{:.3} km", meters / 1000.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ruler_tells_a_length_then_an_angle() {
        let mut ruler = Ruler {
            ends: [Vec3::X, Vec3::Z],
            bend: None,
        };
        assert_eq!(ruler.text(), "1.414 m");
        assert_eq!(ruler.place(Part::Middle), Vec3::new(0.5, 0.0, 0.5));
        ruler.move_part(Part::Middle, Vec3::ZERO);
        assert_eq!(ruler.text(), "90.0°");
        assert_eq!(ruler.line(), [Vec3::X, Vec3::ZERO, Vec3::Z]);
    }

    #[test]
    fn a_length_has_the_unit_that_fits() {
        let texts = [0.0015, 0.25, 2.5, 2500.0].map(length);
        assert_eq!(texts, ["1.50 mm", "25.00 cm", "2.500 m", "2.500 km"]);
    }
}
