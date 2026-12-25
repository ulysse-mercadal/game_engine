use egui::epaint::text::{FontTweak, VariationCoords};
use egui::{Context, FontData, FontDefinitions, FontFamily, FontId};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Font of everything that is not a number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Typeface {
    #[default]
    Figtree,
    Inter,
}

const NUMBERS: &[u8] = include_bytes!("../fonts/JetBrainsMono.ttf");
const SEMIBOLD: &str = "semibold";
const BOLD: &str = "bold";

impl Typeface {
    pub const ALL: [Self; 2] = [Self::Figtree, Self::Inter];

    /// The name of the typeface, for the user.
    pub fn name(self) -> &'static str {
        match self {
            Self::Figtree => "Figtree",
            Self::Inter => "Inter",
        }
    }

    fn file(self) -> &'static [u8] {
        match self {
            Self::Figtree => include_bytes!("../fonts/Figtree.ttf"),
            Self::Inter => include_bytes!("../fonts/Inter.ttf"),
        }
    }

    /// Uses the typeface in a window, from the next frame.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    pub fn install(self, ctx: &Context) {
        ctx.set_fonts(self.definitions());
    }

    /// The files of the fonts. Those of egui stay behind, for the characters that these
    /// do not have.
    fn definitions(self) -> FontDefinitions {
        let mut fonts = FontDefinitions::default();
        let fallback = fonts.families[&FontFamily::Proportional].clone();
        for (weight, family) in [
            (400.0, FontFamily::Proportional),
            (600.0, FontFamily::Name(SEMIBOLD.into())),
            (700.0, FontFamily::Name(BOLD.into())),
        ] {
            let name = format!("{}-{weight}", self.name());
            fonts
                .font_data
                .insert(name.clone(), weighted(self.file(), weight));
            let names = [name].into_iter().chain(fallback.iter().cloned());
            fonts.families.insert(family, names.collect());
        }
        let name = "JetBrains Mono".to_owned();
        fonts
            .font_data
            .insert(name.clone(), weighted(NUMBERS, 400.0));
        let numbers = fonts.families.entry(FontFamily::Monospace).or_default();
        numbers.insert(0, name);
        fonts
    }
}

/// A font with one of its weights. Each file holds every weight.
///
/// # Arguments
///
/// * `file` - The file of the font.
/// * `weight` - The weight, such as 400 for a normal text.
fn weighted(file: &'static [u8], weight: f32) -> Arc<FontData> {
    let tweak = FontTweak {
        coords: VariationCoords::new([(b"wght", weight)]),
        ..FontTweak::default()
    };
    Arc::new(FontData::from_static(file).tweak(tweak))
}

/// The font of titles and buttons.
///
/// # Arguments
///
/// * `size` - The size, in points.
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD.into()))
}

/// The font of what must stand out the most.
///
/// # Arguments
///
/// * `size` - The size, in points.
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}
