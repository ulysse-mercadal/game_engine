use editor_api::egui::{Color32, Painter, Pos2, Stroke};

/// Draws a brush: a circle for its size, and one for its strength. Each one is dark
/// and light, to be seen on any color.
///
/// # Arguments
///
/// * `painter` - what draws it
/// * `center` - where the mouse is
/// * `radius` - in points
/// * `strength` - from 0 to 1
pub fn draw_circles(painter: &Painter, center: Pos2, radius: f32, strength: f32) {
    let dark = Stroke::new(2.5, Color32::from_black_alpha(110));
    let light = Stroke::new(1.2, Color32::from_white_alpha(230));
    painter.circle_stroke(center, radius, dark);
    painter.circle_stroke(center, radius, light);
    if strength < 1.0 {
        let faint = Stroke::new(1.0, Color32::from_white_alpha(120));
        painter.circle_stroke(center, radius * strength, faint);
    }
}
