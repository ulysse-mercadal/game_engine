//! The colors that the user paints with.

use crate::hand::{Hand, starts};
use crate::settings::SculptSettings;
use crate::size::BrushSize;
use editor_api::egui::{Key, Modifiers, Pos2, Ui};
use engine_api::ResourceMap;
use glam::{Vec3, Vec4};
use scene_editor_types::ToolKey;
use scene_types::{color_of, light_of};

const SWAP: ToolKey = ToolKey::new(Modifiers::NONE, Key::X, "Swap the two colors");
const TAKE: ToolKey = ToolKey::new(Modifiers::SHIFT, Key::X, "Take the color under the mouse");

/// The keys that change the colors.
pub const KEYS: [ToolKey; 2] = [SWAP, TAKE];

/// A color of an action, as it is written for a screen.
///
/// # Arguments
///
/// * `color` - Its red, its green and its blue, from 0 to 1.
pub fn on_screen(color: Vec3) -> [u8; 3] {
    (color * 255.0).to_array().map(|level| level.round() as u8)
}

/// The same color, for an action.
///
/// # Arguments
///
/// * `color` - As it is written for a screen.
pub fn of_screen(color: [u8; 3]) -> Vec3 {
    Vec3::from(color.map(f32::from)) / 255.0
}

/// What an action covers a mesh with.
///
/// # Arguments
///
/// * `color` - What it asks for, as red, green and blue on a screen. `None` for the first color that the user chose.
/// * `session` - Knows what they chose.
pub fn cover(color: Option<Vec3>, session: &ResourceMap) -> Vec4 {
    let settings = session.get::<SculptSettings>();
    let chosen = || settings.map_or_else(|| SculptSettings::default().colors[0], |it| it.colors[0]);
    light_of(color.map_or_else(chosen, on_screen)).extend(1.0)
}

impl Hand<'_, '_> {
    /// Swaps the colors, or takes the one under the mouse, if the user just pressed the key for it.
    ///
    /// # Arguments
    ///
    /// * `ui` - What has the keyboard.
    /// * `pointer` - Where the mouse is.
    pub fn color_keys(&mut self, ui: &Ui, pointer: Pos2) {
        if starts(ui, SWAP.shortcut) {
            self.settings.colors.reverse();
        }
        if starts(ui, TAKE.shortcut)
            && let Some(color) = self.color_under(pointer)
        {
            self.settings.colors[0] = color;
        }
    }

    /// The color of the face under the mouse at its closest vertex, as it is written for a screen. `None` if there is no
    /// surface, or if it is not painted there.
    ///
    /// # Arguments
    ///
    /// * `pointer` - Where the mouse is.
    fn color_under(&mut self, pointer: Pos2) -> Option<[u8; 3]> {
        let cursor = self.cursor(pointer, &BrushSize::default())?;
        let center = self.target.space.to_mesh.transform_point3(cursor.center);
        let surface = &self.sculptor.clay()?.surface;
        let far = |vertex: &u32| surface.position(*vertex).distance_squared(center);
        let face = surface.mesh().face(cursor.face);
        let corners = face.indices().zip(face.vertices());
        let closest = corners.min_by(|(_, a), (_, b)| far(a).total_cmp(&far(b)));
        let (corner, vertex) = closest?;
        let color = surface.mesh().paint()?.at(corner, vertex);
        (color.w > 0.0).then(|| color_of(color.truncate() / color.w))
    }
}
