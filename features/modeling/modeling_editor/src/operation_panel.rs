use crate::operations::{apply, descriptor, replace};
use editor_api::egui::{Id, RichText, ScrollArea, Ui};
use editor_api::ui_kit::{Icon, Theme, empty_state, semibold, tr};
use editor_api::{Panel, PanelContext};
use inspector_editor_types::{About, edit_value};
use modeling_editor_types::{KeptSettings, LastOperation};

/// The settings of what was just done to a mesh. Changing one does it again from the start.
pub struct OperationPanel;

impl Panel for OperationPanel {
    fn title(&self) -> &str {
        "Last operation"
    }

    fn icon(&self) -> Icon {
        Icon::Options
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        // It is put back at the end, so that the context can be used with it.
        let mut last = ctx.session.remove::<LastOperation>();
        settings(ui, ctx, last.as_mut());
        if let Some(last) = last {
            ctx.session.insert(last);
        }
    }
}

fn settings(ui: &mut Ui, ctx: &mut PanelContext, last: Option<&mut LastOperation>) {
    let last = last.filter(|it| it.is_current(ctx.world));
    let found = last.and_then(|last| Some((descriptor(ctx.world, last.look.id())?, last)));
    let Some((descriptor, last)) = found else {
        let help = tr("After an operation on a mesh, its settings are here.");
        return empty_state(ui, Icon::Options, tr("Nothing to adjust"), help);
    };
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        let title = RichText::new(tr(last.label)).font(semibold(12.0));
        ui.label(title.color(Theme::of(ui).text));
        ui.add_space(4.0);
        let about = About {
            component: &descriptor,
            look: Some(&last.look.settings),
        };
        let mut new = last.settings.clone();
        // Each operation has its own controls.
        let id = last.look.id();
        let change = ui.push_id(id, |ui| edit_value(ui, ctx, &mut new, about));
        let Some(change) = change.inner else {
            return;
        };
        let gesture = change.gesture.unwrap_or(Id::unique("last operation"));
        match apply(ctx.world, id, &new, &last.base) {
            Ok(result) => {
                let replace = replace(&last.path, result.clone());
                ctx.commands.drag(gesture, tr(last.label), replace);
                let kept = ctx.session.get_or_default::<KeptSettings>();
                kept.keep(&new, &last.look.kept);
                (last.settings, last.result) = (new, result);
            }
            Err(error) => {
                let level = editor_api::Level::Warning;
                ctx.messages.add(level, "modeling", error);
            }
        }
    });
}
