use crate::area_settings::AreaSettings;
use crate::axes::AxesOf;
use crate::detail::DetailSettings;
use crate::filter_settings::{FilterSettings, Filtered};
use crate::guards::GuardInUse;
use crate::pivot::PivotSettings;
use crate::size::BrushSize;
use crate::spread_view::SpreadSettings;
use crate::target::Space;
use crate::texture::BrushTexture;
use crate::trail::{Method, TrailSettings};
use crate::transform_view::TransformTool;
use engine_api::Extensions;
use engine_api::ecs::Resource;
use paint_editor_types::{Adjusting, BlendMode, FalloffShape, blend_modes, falloffs};
use scene_types::light_of;
use sculpt_editor_types::{
    AreaTool, OwnUnit, SculptBrushKind, SculptFilterKind, SculptSpread, area_tools, sculpt_brushes,
};
use sculpt_types::{
    Cloth, ClothFeel, Footprint, Paint, PenUse, Reach, SculptBrush, SculptPlane, SculptSymmetry,
};
use std::collections::HashMap;
use std::iter::repeat;

/// How many times a brush touches each place when it goes over it, for a distance of one time its width.
const PASSES_OF_A_BRUSH: f32 = 2.0;

/// The spacing of a brush that does all of its effect each time that it touches the surface.
pub const ALL_AT_ONCE: f32 = 1.0 / PASSES_OF_A_BRUSH;

/// What the user chose to sculpt with. It is in the session.
#[derive(Resource, Clone, Debug)]
#[resource(id = "sculpt.settings")]
pub struct SculptSettings {
    /// Id of the current brush. Empty for the first one.
    pub brush: String,
    /// The one of all the brushes, if they share it.
    size: BrushSize,
    pub shares_size: bool,
    /// What the brushes paint with: the color that they lay, then the one that they lay while Ctrl is held. As they are written
    /// for a screen.
    pub colors: [[u8; 3]; 2],
    /// What the user changed for each brush, by id.
    own: HashMap<String, BrushSettings>,
    pub symmetry: SculptSymmetry,
    /// What all the brushes leave as it is.
    pub guards: Vec<GuardInUse>,
    /// How the brushes change the size of the faces.
    pub detail: DetailSettings,
    pub adjusting: Option<Adjusting>,
    pub held: Held,
    pub area: AreaSettings,
    filters: [FilterSettings; Filtered::ALL.len()],
    pub spread: SpreadSettings,
    /// What the filters and the handles work around.
    pub pivot: PivotSettings,
    /// Which way the handles go.
    pub transform_axes: AxesOf,
    /// The thickness of what is copied into another object, in meters.
    pub thickness: f32,
    /// How far from a color another one can be to count as the same, from 0 to 1.
    pub tolerance: f32,
}

/// What the user holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Held {
    #[default]
    Brush,
    /// A tool that works on a part of the view, by id.
    Area(String),
    /// The current filter of the shape, or of the colors.
    Filter(Filtered),
    /// What grows from the place where the user starts.
    Spread,
    /// Handles on what is free.
    Transform(TransformTool),
}

/// What the user can change for each brush.
#[derive(Clone, Debug, PartialEq)]
pub struct BrushSettings {
    /// Only for this brush, if they do not share it.
    size: BrushSize,
    /// From 0 to 1.
    pub strength: f32,
    /// See [`spacing`](sculpt_editor_types::SculptDefaults::spacing).
    pub spacing: f32,
    pub trail: TrailSettings,
    /// See [`builds_up`](SculptBrush::builds_up).
    pub builds_up: bool,
    pub pen: PenUse,
    /// How its color goes with what is below. Id. Empty for the first one.
    pub blend: String,
    /// Id. Empty for the first one.
    pub falloff: String,
    /// See [`hardness`](SculptBrush::hardness).
    pub hardness: f32,
    /// See [`smoothing`](SculptBrush::smoothing).
    pub smoothing: f32,
    /// Whether it touches all that is in the circle, however far it is, instead of what is in a ball.
    pub is_circle: bool,
    /// See [`is_front_only`](SculptBrush::is_front_only).
    pub is_front_only: bool,
    pub plane: SculptPlane,
    /// What the cloth is made of, for the brushes that move some.
    pub cloth: ClothFeel,
    pub texture: BrushTexture,
    /// What only this brush has, in the order and the units of [`SculptBrushKind::own`].
    pub own: Vec<f32>,
    /// Whether it does the opposite. Ctrl then does the usual effect.
    pub is_inverted: bool,
}

impl Default for SculptSettings {
    fn default() -> Self {
        Self {
            brush: String::new(),
            size: BrushSize::default(),
            shares_size: true,
            colors: [[205, 62, 52], [255; 3]],
            own: HashMap::new(),
            symmetry: SculptSymmetry {
                mirror: [true, false, false],
                ..SculptSymmetry::NONE
            },
            guards: Vec::new(),
            detail: DetailSettings::default(),
            adjusting: None,
            held: Held::default(),
            area: AreaSettings::default(),
            filters: Filtered::ALL.map(FilterSettings::new),
            spread: SpreadSettings::default(),
            pivot: PivotSettings::default(),
            transform_axes: AxesOf::World,
            thickness: 0.1,
            tolerance: 0.2,
        }
    }
}

/// The ways to mix a color with the one of the surface, in order.
///
/// # Arguments
///
/// * `extensions` - What the plugins provide.
pub fn color_modes(extensions: &Extensions) -> Vec<BlendMode> {
    let mut all = blend_modes(extensions);
    all.retain(|mode| mode.changes_color);
    all
}

impl BrushSettings {
    /// What the user finds first.
    ///
    /// # Arguments
    ///
    /// * `kind` - The brush.
    pub fn new(kind: &SculptBrushKind) -> Self {
        let defaults = &kind.defaults;
        Self {
            size: BrushSize::default(),
            strength: defaults.strength,
            spacing: defaults.spacing,
            trail: TrailSettings {
                method: match defaults.goes_on {
                    true => Method::Airbrush,
                    false => Method::default(),
                },
                ..TrailSettings::default()
            },
            builds_up: defaults.builds_up,
            pen: PenUse {
                strength: kind.reach == Reach::Below,
                ..PenUse::default()
            },
            blend: String::new(),
            falloff: defaults.falloff.to_owned(),
            hardness: defaults.hardness,
            smoothing: defaults.smoothing,
            is_circle: false,
            is_front_only: false,
            plane: defaults.plane,
            cloth: kind.cloth.map_or(ClothFeel::USUAL, |cloth| cloth.feel),
            texture: BrushTexture::default(),
            own: kind.own.iter().map(|setting| setting.start).collect(),
            is_inverted: defaults.is_inverted,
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

    /// How the color goes with what is below. `None` if no plugin has a way.
    ///
    /// # Arguments
    ///
    /// * `extensions` - What the plugins provide.
    pub fn blend(&self, extensions: &Extensions) -> Option<BlendMode> {
        let all = color_modes(extensions);
        let chosen = all.iter().find(|mode| mode.id == self.blend);
        chosen.or(all.first()).copied()
    }

    /// What the brush paints with.
    ///
    /// # Arguments
    ///
    /// * `extensions` - What the plugins provide.
    /// * `color` - The color, as it is written for a screen.
    pub fn paint(&self, extensions: &Extensions, color: [u8; 3]) -> Paint {
        let blend = self.blend(extensions);
        Paint {
            color: light_of(color),
            blend: blend.map_or(Paint::default().blend, |mode| mode.blend),
        }
    }

    /// Which of the two [colors](SculptSettings::colors) it lays.
    pub fn color_index(&self) -> usize {
        usize::from(self.is_inverted)
    }

    /// What the user holds during a stroke. It still needs what it [paints](Self::paint) with.
    ///
    /// # Arguments
    ///
    /// * `kind` - The brush.
    /// * `extensions` - What the plugins provide.
    /// * `space` - Where the mesh is.
    /// * `symmetry` - Where else it does the same, in meters.
    pub fn held(
        &self,
        kind: &SculptBrushKind,
        extensions: &Extensions,
        space: &Space,
        symmetry: SculptSymmetry,
    ) -> SculptBrush {
        let falloff = self.falloff(extensions);
        SculptBrush {
            effect: kind.effect,
            mark: kind.mark,
            reach: kind.reach,
            footprint: match kind.footprint {
                Footprint::Ball if self.is_circle => Footprint::Circle,
                footprint => footprint,
            },
            grip: kind.grip,
            cloth: kind.cloth.map(|cloth| Cloth {
                feel: self.cloth,
                ..cloth
            }),
            paint: Paint::default(),
            passes: kind.passes,
            reads_start: kind.reads_start,
            reads_groups: kind.reads_groups,
            slides: kind.slides,
            builds_up: self.builds_up || !kind.can_build_up,
            pen: self.pen,
            hardness: self.hardness,
            smoothing: match kind.grip {
                Some(_) => 0.0,
                None => self.smoothing,
            },
            is_front_only: self.is_front_only,
            plane: self.plane,
            own: self.own_values(kind, space),
            falloff: falloff.map_or(|distance| 1.0 - distance, |shape| shape.falloff),
            strength: match self.is_inverted && kind.ways.is_some() {
                true => -self.strength,
                false => self.strength,
            },
            share: match kind.reach {
                Reach::Below => (self.spacing * PASSES_OF_A_BRUSH).min(1.0),
                Reach::Along | Reach::Start => 1.0,
            },
            symmetry: space.symmetry(symmetry),
        }
    }

    /// The values of what only this brush has, as its effect reads them.
    ///
    /// # Arguments
    ///
    /// * `kind` - The brush.
    /// * `space` - Where the mesh is.
    fn own_values(&self, kind: &SculptBrushKind, space: &Space) -> [f32; 2] {
        let mut values = [0.0; 2];
        let given = self.own.iter().map(Some).chain(repeat(None));
        for ((value, setting), given) in values.iter_mut().zip(kind.own).zip(given) {
            let given = given.copied().unwrap_or(setting.start);
            *value = match setting.unit {
                OwnUnit::Share | OwnUnit::Choice(_) => given,
                OwnUnit::Length => space.length(given),
                OwnUnit::Angle => given.to_radians(),
            };
        }
        values
    }
}

impl SculptSettings {
    /// The tool that the user holds for a part of the view. `None` for something else.
    ///
    /// # Arguments
    ///
    /// * `extensions` - What the plugins provide.
    pub fn held_area(&self, extensions: &Extensions) -> Option<AreaTool> {
        let Held::Area(id) = &self.held else {
            return None;
        };
        area_tools(extensions).into_iter().find(|it| it.id == id)
    }

    /// The filter that the user holds. `None` for something else.
    ///
    /// # Arguments
    ///
    /// * `extensions` - What the plugins provide.
    pub fn held_filter(&self, extensions: &Extensions) -> Option<SculptFilterKind> {
        match self.held {
            Held::Filter(filtered) => self.filter(filtered).kind(extensions),
            Held::Brush | Held::Area(_) | Held::Spread | Held::Transform(_) => None,
        }
    }

    /// What grows from the place where the user starts, if they hold that tool.
    ///
    /// # Arguments
    ///
    /// * `extensions` - What the plugins provide.
    pub fn held_spread(&self, extensions: &Extensions) -> Option<SculptSpread> {
        let is_held = self.held == Held::Spread;
        is_held.then(|| self.spread.kind(extensions)).flatten()
    }

    /// What the user chose for the filters of a tool.
    ///
    /// # Arguments
    ///
    /// * `filtered` - What they change.
    pub fn filter(&self, filtered: Filtered) -> &FilterSettings {
        &self.filters[filtered as usize]
    }

    /// The same, to change it.
    ///
    /// # Arguments
    ///
    /// * `filtered` - What they change.
    pub fn filter_mut(&mut self, filtered: Filtered) -> &mut FilterSettings {
        &mut self.filters[filtered as usize]
    }

    /// Whether what the user holds can work around the pivot.
    pub fn may_use_pivot(&self) -> bool {
        matches!(
            self.held,
            Held::Filter(Filtered::Shape | Filtered::Cloth) | Held::Transform(_)
        )
    }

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

    /// The size of a brush.
    ///
    /// # Arguments
    ///
    /// * `kind` - The brush.
    pub fn size(&self, kind: &SculptBrushKind) -> BrushSize {
        if self.shares_size {
            self.size
        } else {
            self.of(kind).size
        }
    }

    /// The same, to change it.
    ///
    /// # Arguments
    ///
    /// * `kind` - The brush.
    pub fn size_mut(&mut self, kind: &SculptBrushKind) -> &mut BrushSize {
        if self.shares_size {
            &mut self.size
        } else {
            &mut self.of_mut(kind).size
        }
    }
}
