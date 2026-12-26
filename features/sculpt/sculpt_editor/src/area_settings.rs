use crate::brush_panel::switch;
use editor_api::egui::Ui;
use editor_api::ui_kit::{Property, segments, tr};
use engine_api::Extensions;
use sculpt_editor_types::{AreaShape, AreaTool, area_tools};
use std::collections::HashMap;

/// What the user chose for the tools that work on a part of the view.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AreaSettings {
    /// Id of the tool that they hold. `None` while they hold a brush.
    pub tool: Option<String>,
    /// What they draw, if the tool can use it.
    pub shape: AreaShape,
    pub is_outside: bool,
    pub is_front_only: bool,
    pub is_limited: bool,
    /// What the user chose for the options of each tool, by id and by number.
    options: HashMap<&'static str, Vec<usize>>,
}

impl AreaSettings {
    /// The tool that the user holds. `None` for a brush.
    ///
    /// # Arguments
    ///
    /// * `extensions` - What the plugins provide.
    pub fn held(&self, extensions: &Extensions) -> Option<AreaTool> {
        let id = self.tool.as_ref()?;
        area_tools(extensions).into_iter().find(|it| it.id == id)
    }

    /// Lets the user change how a tool works.
    ///
    /// # Arguments
    ///
    /// * `ui` - What draws it.
    /// * `tool` - The tool.
    pub fn fields(&mut self, ui: &mut Ui, tool: &AreaTool) {
        match tool.shape(self.shape) {
            AreaShape::Line => {
                self.is_limited ^= switch(ui, tr("Only along the line"), self.is_limited);
            }
            AreaShape::Box | AreaShape::Lasso | AreaShape::Polygon => {
                let label = tr("Take");
                let current = usize::from(self.is_outside);
                let names = ["Inside", "Outside"].map(tr);
                let field = |ui: &mut Ui| segments(ui, label, current, &names);
                if let Some(chosen) = Property::new(label).show(ui, field).0 {
                    self.is_outside = chosen == 1;
                }
            }
        }
        if !tool.is_volume {
            self.is_front_only ^= switch(ui, tr("Front only"), self.is_front_only);
        }
        let chosen = self.options.entry(tool.id).or_default();
        chosen.resize(tool.options.len(), 0);
        for (index, option) in tool.options.iter().enumerate() {
            if !(option.is_used)(chosen) {
                continue;
            }
            let chosen = &mut chosen[index];
            let label = tr(option.label);
            let names: Vec<_> = option.choices.iter().map(|it| tr(it)).collect();
            let field = |ui: &mut Ui| segments(ui, label, *chosen, &names);
            if let Some(new) = Property::new(label).show(ui, field).0 {
                *chosen = new;
            }
        }
    }

    /// What the user chose for each option of a tool, by number.
    ///
    /// # Arguments
    ///
    /// * `tool` - The tool.
    pub fn options(&self, tool: &AreaTool) -> &[usize] {
        self.options.get(tool.id).map_or(&[], Vec::as_slice)
    }
}
