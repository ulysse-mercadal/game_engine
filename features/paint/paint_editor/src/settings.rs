use editor_api::egui::Pos2;
use engine_api::Extensions;
use engine_api::ecs::Resource;
use glam::{Vec2, Vec3};
use paint_editor_types::{BlendMode, BrushKind, FalloffShape, blend_modes, brushes, falloffs};
use std::collections::HashMap;

/// What the user chose to paint with. It is in the session.
#[derive(Resource, Clone, Debug)]
#[resource(id = "paint.settings")]
pub struct PaintSettings {
    /// Id of the current brush. Empty for the first one.
    pub brush: String,
    /// The same for every brush, in points.
    pub radius: f32,
    /// By id of brush, once the user has seen it.
    brushes: HashMap<String, BrushValues>,
    /// The current color, and the one that comes with Ctrl.
    pub colors: [[u8; 3]; 2],
    /// The same for what is painted with levels of gray, from 0 to 1.
    pub levels: [f32; 2],
    /// How far from the color that is clicked a brush goes on filling, from 0 to 1.
    pub tolerance: f32,
    /// Paints the other side of the model along, for each of its axes.
    pub symmetry: [bool; 3],
    pub skips_hidden: bool,
    pub skips_back: bool,
    pub fades_sides: bool,
    /// Pixels painted around what the model shows.
    pub margin: u32,
    /// The slot of the material that is painted, and which one of its parts.
    pub slot: String,
    pub part: usize,
    /// Side of new images.
    pub size: u32,
    /// What the brushes that copy take.
    pub source: Option<Source>,
    pub adjusting: Option<Adjusting>,
}

/// What each brush remembers.
#[derive(Clone, Debug, PartialEq)]
pub struct BrushValues {
    pub strength: f32,
    pub spacing: f32,
    /// Ids. Empty for the first ones.
    pub blend: String,
    pub falloff: String,
    pub builds_up: bool,
}

/// A place that the user chose to copy.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    World(Vec3),
    /// In pixels from the top left.
    Image(Vec2),
}

/// The user moves the mouse to change a value, without holding a button.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Adjusting {
    pub value: Adjusted,
    pub start: Pos2,
    /// Value to go back to.
    pub old: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Adjusted {
    Radius,
    Strength,
}

pub const RADIUS: std::ops::RangeInclusive<f32> = 1.0..=500.0;

impl Default for PaintSettings {
    fn default() -> Self {
        Self {
            brush: String::new(),
            radius: 25.0,
            brushes: HashMap::new(),
            colors: [[0; 3], [255; 3]],
            levels: [0.0, 1.0],
            tolerance: 0.1,
            symmetry: [false; 3],
            skips_hidden: true,
            skips_back: true,
            fades_sides: true,
            margin: 8,
            slot: String::new(),
            part: 0,
            size: 1024,
            source: None,
            adjusting: None,
        }
    }
}

/// A brush with everything that plugins say about what the user chose for it.
#[derive(Clone)]
pub struct Held {
    pub kind: BrushKind,
    pub values: BrushValues,
    pub blend: BlendMode,
    pub falloff: FalloffShape,
}

impl PaintSettings {
    /// The current brush. `None` while no plugin has one.
    ///
    /// # Arguments
    ///
    /// * `extensions` - What the plugins bring to the editor.
    pub fn kind(&self, extensions: &Extensions) -> Option<BrushKind> {
        let all = brushes(extensions);
        let chosen = all.iter().find(|brush| brush.id == self.brush);
        chosen.or(all.first()).copied()
    }

    /// What a brush remembers, or how it starts.
    ///
    /// # Arguments
    ///
    /// * `kind` - The brush.
    pub fn values(&self, kind: &BrushKind) -> BrushValues {
        let known = self.brushes.get(kind.id).cloned();
        known.unwrap_or_else(|| BrushValues {
            strength: kind.defaults.strength,
            spacing: kind.defaults.spacing,
            blend: String::new(),
            falloff: String::new(),
            builds_up: false,
        })
    }

    /// The same, to change it.
    ///
    /// # Arguments
    ///
    /// * `kind` - The brush.
    pub fn values_mut(&mut self, kind: &BrushKind) -> &mut BrushValues {
        let values = self.values(kind);
        self.brushes.entry(kind.id.to_owned()).or_insert(values)
    }

    /// A brush with what it remembers. `None` if a plugin that it needs is gone.
    ///
    /// # Arguments
    ///
    /// * `kind` - The brush.
    /// * `extensions` - What the plugins bring to the editor.
    pub fn hold(&self, kind: BrushKind, extensions: &Extensions) -> Option<Held> {
        let values = self.values(&kind);
        let blends = blend_modes(extensions);
        let blend = blends.iter().find(|mode| mode.id == values.blend);
        let shapes = falloffs(extensions);
        let falloff = shapes.iter().find(|shape| shape.id == values.falloff);
        Some(Held {
            blend: *blend.filter(|_| kind.has_color).or(blends.first())?,
            falloff: *falloff.or(shapes.first())?,
            kind,
            values,
        })
    }
}
