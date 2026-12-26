use engine_api::Extensions;
use engine_api::ecs::Resource;
use paint_editor_types::{Adjusted, Adjusting, FalloffShape, falloffs};
use sculpt_editor_types::{SculptBrushKind, sculpt_brushes};
use sculpt_types::{Reach, SculptBrush};
use std::collections::HashMap;

/// How many times a brush touches each place when it goes over it, for a distance of one time its width.
const PASSES_OF_A_BRUSH: f32 = 2.0;

/// What the user chose to sculpt with. It is in the session.
#[derive(Resource, Clone, Debug)]
#[resource(id = "sculpt.settings")]
pub struct SculptSettings {
    /// Id of the current brush. Empty for the first one.
    pub brush: String,
    /// The one of all the brushes, in points.
    pub radius: f32,
    /// What the user changed for each brush, by id.
    own: HashMap<String, BrushSettings>,
    /// The axes along which the other side is sculpted too.
    pub symmetry: [bool; 3],
    pub adjusting: Option<Adjusting>,
}

/// What the user can change for each brush.
#[derive(Clone, Debug, PartialEq)]
pub struct BrushSettings {
    /// From 0 to 1.
    pub strength: f32,
    /// See [`spacing`](sculpt_editor_types::SculptDefaults::spacing).
    pub spacing: f32,
    /// Id. Empty for the first one.
    pub falloff: String,
    /// Whether it does the opposite. Ctrl then does the usual effect.
    pub is_inverted: bool,
}

impl Default for SculptSettings {
    fn default() -> Self {
        Self {
            brush: String::new(),
            radius: 50.0,
            own: HashMap::new(),
            symmetry: [true, false, false],
            adjusting: None,
        }
    }
}

impl BrushSettings {
    /// What the user finds first.
    ///
    /// # Arguments
    ///
    /// * `kind` - The brush.
    pub fn new(kind: &SculptBrushKind) -> Self {
        Self {
            strength: kind.defaults.strength,
            spacing: kind.defaults.spacing,
            falloff: kind.defaults.falloff.to_owned(),
            is_inverted: false,
        }
    }

    /// How the brush gets weaker from its center. `None` if no plugin has a shape.
    ///
    /// # Arguments
    ///
    /// * `extensions` - What the plugins provide.
    pub fn falloff(&self, extensions: &Extensions) -> Option<FalloffShape> {
        let all = falloffs(extensions);
        let chosen = all.iter().find(|shape| shape.id == self.falloff);
        chosen.or(all.first()).copied()
    }

    /// What the user holds during a stroke.
    ///
    /// # Arguments
    ///
    /// * `kind` - The brush.
    /// * `extensions` - What the plugins provide.
    /// * `is_opposite` - Whether it does the opposite.
    /// * `symmetry` - See [`SculptSettings::symmetry`].
    pub fn held(
        &self,
        kind: &SculptBrushKind,
        extensions: &Extensions,
        is_opposite: bool,
        symmetry: [bool; 3],
    ) -> SculptBrush {
        let falloff = self.falloff(extensions);
        SculptBrush {
            effect: kind.effect,
            reach: kind.reach,
            passes: kind.passes,
            settles: kind.settles,
            falloff: falloff.map_or(|distance| 1.0 - distance, |shape| shape.falloff),
            strength: match is_opposite && kind.ways.is_some() {
                true => -self.strength,
                false => self.strength,
            },
            share: match kind.reach {
                Reach::Below => (self.spacing * PASSES_OF_A_BRUSH).min(1.0),
                Reach::Start => 1.0,
            },
            symmetry,
        }
    }
}

impl SculptSettings {
    /// The current brush, or `None` while no plugin has one.
    ///
    /// # Arguments
    ///
    /// * `extensions` - What the plugins provide.
    pub fn kind(&self, extensions: &Extensions) -> Option<SculptBrushKind> {
        let all = sculpt_brushes(extensions);
        let chosen = all.iter().find(|brush| brush.id == self.brush);
        chosen.or(all.first()).copied()
    }

    /// What the user chose for a brush.
    ///
    /// # Arguments
    ///
    /// * `kind` - The brush.
    pub fn of(&self, kind: &SculptBrushKind) -> BrushSettings {
        let own = self.own.get(kind.id).cloned();
        own.unwrap_or_else(|| BrushSettings::new(kind))
    }

    /// The same, to change it.
    ///
    /// # Arguments
    ///
    /// * `kind` - The brush.
    pub fn of_mut(&mut self, kind: &SculptBrushKind) -> &mut BrushSettings {
        let own = self.own.entry(kind.id.to_owned());
        own.or_insert_with(|| BrushSettings::new(kind))
    }

    /// A value that the mouse can change.
    ///
    /// # Arguments
    ///
    /// * `value` - Which one.
    /// * `kind` - The current brush.
    pub fn adjusted(&mut self, value: Adjusted, kind: &SculptBrushKind) -> &mut f32 {
        match value {
            Adjusted::Radius => &mut self.radius,
            Adjusted::Strength => &mut self.of_mut(kind).strength,
        }
    }
}
