use crate::fields::{self, Field, Options};
use crate::summary::main_values;
use editor_api::PanelContext;
use editor_api::egui::Ui;
use engine_api::ecs::Value;
use inspector_editor_types::{About, ValueChange, ValueEditor};
use scene_editor_types::ToolSettings;

/// The same controls as those of the components, for other panels.
pub struct ValueFields;

impl ValueEditor for ValueFields {
    fn edit(
        &self,
        ui: &mut Ui,
        ctx: &mut PanelContext,
        value: &mut Value,
        About { component, look }: About,
    ) -> Option<ValueChange> {
        let default = (component.default_value)().ok();
        let info = Some((component.type_info)());
        let id = ui.scope_id().with(("inspector.value", component.id));
        let options = Options::read(ui, ctx, id, look, value);
        let same = Value::Null;
        let edit = fields::edit(ui, value, info, default.as_ref(), look, &same, &options);
        let links_scale = options.links_scale.get();
        ctx.session.get_or_default::<ToolSettings>().links_scale = links_scale;
        edit.map(|edit| ValueChange {
            gesture: edit.gesture,
        })
    }
    fn summary(
        &self,
        ui: &Ui,
        ctx: &mut PanelContext,
        value: &Value,
        About { component, look }: About,
    ) -> String {
        let id = ui.scope_id().with(("inspector.value", component.id));
        let options = Options::read(ui, ctx, id, look, value);
        let look = look.filter(|look| !look.main.is_empty());
        let text = look.map(|look| {
            let info = Some((component.type_info)());
            main_values(
                value,
                Field::whole(info, None, &Value::Null, &options),
                look,
            )
        });
        text.unwrap_or_default()
    }
}
