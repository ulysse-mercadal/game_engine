use engine_api::Extensions;
use engine_api::ecs::{Entity, Resource};
use paint_editor_types::{Adjusted, Adjusting, falloffs};
use paint_types::Falloff;
use rig_editor_types::{WeightBrushKind, weight_brushes};

/// What the user chose to paint weights with. It is in the session.
#[derive(Resource, Clone, Debug)]
#[resource(id = "rig.weight_settings")]
pub struct WeightSettings {
    /// Id of the current brush. Empty for the first one.
    pub brush: String,
    /// In points.
    pub radius: f32,
    /// From 0 to 1.
    pub strength: f32,
    /// What the brush gives, from 0 to 1.
    pub weight: f32,
    /// Id. Empty for the first one.
    pub falloff: String,
    pub builds_up: bool,
    /// Paints the other side of the mesh along.
    pub is_symmetric: bool,
    /// Leaves alone what the mesh hides.
    pub skips_hidden: bool,
    /// See [`keeps_sum`](rig_types::StrokeTarget::keeps_sum).
    pub keeps_sum: bool,
    pub adjusting: Option<Adjusting>,
    /// The last object that was painted, for when a bone is selected.
    pub object: Option<Entity>,
    /// The name of the last bone that was painted.
    pub bone: String,
}

impl Default for WeightSettings {
    fn default() -> Self {
        Self {
            brush: String::new(),
            radius: 50.0,
            strength: 1.0,
            weight: 1.0,
            falloff: String::new(),
            builds_up: false,
            is_symmetric: false,
            skips_hidden: true,
            keeps_sum: true,
            adjusting: None,
            object: None,
            bone: String::new(),
        }
    }
}

impl WeightSettings {
    /// The current brush, or `None` while no plugin has one.
    ///
    /// # Arguments
    ///
    /// * `extensions` - What the plugins provide.
    pub fn kind(&self, extensions: &Extensions) -> Option<WeightBrushKind> {
        let all = weight_brushes(extensions);
        let chosen = all.iter().find(|brush| brush.id == self.brush);
        chosen.or(all.first()).copied()
    }

    /// How the brush gets weaker from its center. In a straight line if no plugin has a shape.
    ///
    /// # Arguments
    ///
    /// * `extensions` - What the plugins provide.
    pub fn falloff(&self, extensions: &Extensions) -> Falloff {
        let all = falloffs(extensions);
        let chosen = all.iter().find(|shape| shape.id == self.falloff);
        chosen
            .or(all.first())
            .map_or(|distance| 1.0 - distance, |shape| shape.falloff)
    }

    /// A value that the mouse can change.
    ///
    /// # Arguments
    ///
    /// * `value` - Which one.
    pub fn adjusted(&mut self, value: Adjusted) -> &mut f32 {
        match value {
            Adjusted::Radius => &mut self.radius,
            Adjusted::Strength => &mut self.strength,
        }
    }
}
