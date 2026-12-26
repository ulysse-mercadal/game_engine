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
    pub const TRANSFORM: ToolSection = ToolSection::new("modeling.transform", "Arrange", 10);
    pub const BUILD: ToolSection = ToolSection::new("modeling.build", "Make faces", 20);
    pub const CUT: ToolSection = ToolSection::new("modeling.cut", "Cut", 30);
    pub const DEFORM: ToolSection = ToolSection::new("modeling.deform", "Reshape", 40);
    pub const MEASURE: ToolSection = ToolSection::new("modeling.measure", "Measure and note", 50);
}
