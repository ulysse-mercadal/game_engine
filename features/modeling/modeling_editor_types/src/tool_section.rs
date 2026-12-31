use editor_api::ui_kit::Icon;

/// Tools that are together in the panel of the tools, below a title.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToolSection {
    /// A stable name, prefixed by the plugin.
    pub id: &'static str,
    /// What the user reads, in English.
    pub label: &'static str,
    /// The one with the smallest number comes first.
    pub order: i32,
}

impl ToolSection {
    /// A section of the panel.
    ///
    /// # Arguments
    ///
    /// * `id` - A stable name, prefixed by the plugin.
    /// * `label` - What the user reads, in English.
    /// * `order` - Where it is. The one with the smallest number comes first.
    pub const fn new(id: &'static str, label: &'static str, order: i32) -> Self {
        Self { id, label, order }
    }
}

/// The usual sections. Plugins can have others.
pub mod sections {
    use super::ToolSection;

    pub const SELECT: ToolSection = ToolSection::new("modeling.select", "Select", 0);
    /// What moves, turns and resizes the selection.
    pub const TRANSFORM: ToolSection = ToolSection::new("modeling.transform", "Transform", 10);
    pub const BUILD: ToolSection = ToolSection::new("modeling.build", "Make faces", 20);
    pub const CUT: ToolSection = ToolSection::new("modeling.cut", "Cut", 30);
    pub const DEFORM: ToolSection = ToolSection::new("modeling.deform", "Reshape", 40);
    pub const MEASURE: ToolSection = ToolSection::new("modeling.measure", "Measure and note", 50);
}

/// Tools that do nearly the same, on a single line of the panel. The others show once the mouse is on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToolFamily {
    /// A stable name, prefixed by the plugin.
    pub id: &'static str,
    /// What the user reads, in English.
    pub label: &'static str,
    pub icon: Icon,
}

impl ToolFamily {
    /// A line of the panel.
    ///
    /// # Arguments
    ///
    /// * `id` - A stable name, prefixed by the plugin.
    /// * `label` - What the user reads, in English.
    /// * `icon` - Its icon, which no tool has.
    pub const fn new(id: &'static str, label: &'static str, icon: Icon) -> Self {
        Self { id, label, icon }
    }
}

/// The usual families. Plugins can have others.
pub mod families {
    use super::{Icon, ToolFamily};

    pub const SELECT: ToolFamily =
        ToolFamily::new("modeling.select", "Selection", Icon::FamilySelect);
    pub const SIZE: ToolFamily = ToolFamily::new("modeling.size", "Size", Icon::FamilySize);
    pub const EXTRUDE: ToolFamily =
        ToolFamily::new("modeling.extrude", "Extrusion", Icon::FamilyExtrude);
    pub const BEVEL: ToolFamily = ToolFamily::new("modeling.bevel", "Bevel", Icon::FamilyBevel);
    pub const LOOP: ToolFamily = ToolFamily::new("modeling.loop", "Loop", Icon::FamilyLoop);
    pub const CUT: ToolFamily = ToolFamily::new("modeling.cutting", "Cutting", Icon::FamilyCut);
    pub const RIP: ToolFamily = ToolFamily::new("modeling.rip", "Tear", Icon::FamilyRip);
    pub const SURFACE: ToolFamily =
        ToolFamily::new("modeling.surface", "Surface", Icon::FamilySurface);
    pub const SLIDE: ToolFamily = ToolFamily::new("modeling.slide", "Sliding", Icon::FamilySlide);
    pub const VOLUME: ToolFamily = ToolFamily::new("modeling.volume", "Volume", Icon::FamilyVolume);
    pub const FORM: ToolFamily = ToolFamily::new("modeling.form", "Form", Icon::FamilyForm);
    pub const NOTE: ToolFamily = ToolFamily::new("modeling.note", "Notes", Icon::FamilyNote);
}
