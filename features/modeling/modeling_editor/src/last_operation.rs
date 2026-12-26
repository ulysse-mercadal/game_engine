use crate::operations::{descriptor, replace};
use edit_mesh_types::EditMesh;
use editor_api::egui::{Id, RichText, ScrollArea, Ui};
use editor_api::ui_kit::{Block, Icon, Theme, caption, semibold, tr};
use editor_api::{ActionSettings, GameState, Level, Panel, PanelContext};
use engine_api::ecs::{ComponentDescriptor, Value};
use inspector_editor_types::{About, edit_value};
use modeling_editor_types::{
    ChangeLast, KeptSettings, LastOperation, Operate, ReadyOperation, RunningOperation,
};
use std::sync::Arc;

/// The settings of what was just done to a mesh. Changing one does it again from the start, in the
/// background. While the mouse is held, the result is only shown.
#[derive(Default)]
pub struct LastOperationBlock {
    /// What the user chose, until it is done.
    wanted: Option<Value>,
    running: Option<RunningOperation>,
    /// What was done with other settings, until the user releases the mouse.
    shown: Option<(Value, Arc<EditMesh>)>,
    /// What the last operation gave, to forget the rest once there is another one.
    result: Option<Arc<EditMesh>>,
}

/// The same alone, for the workspaces without tools that the user holds.
#[derive(Default)]
pub struct OperationPanel(LastOperationBlock);

impl Panel for OperationPanel {
    fn title(&self) -> &str {
        "Last operation"
    }

    fn icon(&self) -> Icon {
        Icon::Undo
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| self.0.ui(ui, ctx));
    }
}

impl LastOperationBlock {
    /// Shows it, and follows what the user changes.
    ///
    /// # Arguments
    ///
    /// * `ui` - The panel.
    /// * `ctx` - What the editor gives to the panel.
    pub fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let last = ctx.session.remove::<LastOperation>();
        self.follow_last(last.as_ref());
        let found = last.as_ref().filter(|last| self.is_current(ctx, last));
        let found = found.and_then(|last| Some((descriptor(ctx.world, last.look.id())?, last)));
        let Some((descriptor, last)) = found else {
            *self = Self::default();
            last.into_iter().for_each(|last| ctx.session.insert(last));
            block().show(ui, |ui| {
                caption(
                    ui,
                    tr("After an operation on a mesh, its settings are here."),
                );
            });
            return;
        };
        block().show(ui, |ui| self.edit(ui, ctx, last, &descriptor));
        let last = match ctx.game {
            GameState::Stopped => self.follow(ui, ctx, last.clone()),
            _ => last.clone(),
        };
        ctx.session.insert(last);
    }

    /// Forgets what is wanted, running or shown for an operation that is not the last one anymore.
    ///
    /// # Arguments
    ///
    /// * `last` - What was just done, if there is something.
    fn follow_last(&mut self, last: Option<&LastOperation>) {
        let result = last.map(|last| &last.result);
        let is_same = match (&self.result, result) {
            (Some(old), Some(new)) => Arc::ptr_eq(old, new),
            (None, None) => true,
            _ => false,
        };
        if !is_same {
            *self = Self {
                result: result.cloned(),
                ..Self::default()
            };
        }
    }

    /// Whether the mesh is still what the operation gave, or what the panel shows instead.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the editor gives to the panel.
    /// * `last` - What was just done.
    fn is_current(&self, ctx: &PanelContext, last: &LastOperation) -> bool {
        let shown = self.shown.as_ref().map(|(_, mesh)| mesh);
        last.is_current(ctx.world) || shown.is_some_and(|mesh| last.is_now(ctx.world, mesh))
    }

    /// The fields of the settings.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the panel is drawn.
    /// * `ctx` - What the editor gives to the panel.
    /// * `last` - What was just done.
    /// * `descriptor` - The settings that the operation has.
    fn edit(
        &mut self,
        ui: &mut Ui,
        ctx: &mut PanelContext,
        last: &LastOperation,
        descriptor: &ComponentDescriptor,
    ) {
        ui.horizontal(|ui| {
            let title = RichText::new(tr(last.label)).font(semibold(12.0));
            ui.label(title.color(Theme::of(ui).text));
            if self.running.is_some() {
                ui.spinner();
            }
        });
        ui.add_space(4.0);
        if ctx.game != GameState::Stopped {
            return caption(ui, tr("Stop the game to change it."));
        }
        let about = About {
            component: descriptor,
            look: Some(&last.look.settings),
        };
        let shown = self.shown.as_ref().map(|(settings, _)| settings);
        let current = self.wanted.as_ref().or(shown).unwrap_or(&last.settings);
        let mut new = current.clone();
        let id = last.look.id();
        let change = ui.push_id(id, |ui| edit_value(ui, ctx, &mut new, about));
        if change.inner.is_some() {
            self.wanted = Some(new);
        }
    }

    /// Does what the user chose, and returns the last operation as it is then. A single change can
    /// be undone, whatever the settings that the mouse went through.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the panel is drawn.
    /// * `ctx` - What the editor gives to the panel.
    /// * `last` - What was just done.
    fn follow(&mut self, ui: &Ui, ctx: &mut PanelContext, last: LastOperation) -> LastOperation {
        self.take_result(ctx);
        if self.running.is_none()
            && let Some(settings) = self.wanted.clone()
        {
            self.start(ctx, &last, settings);
        }
        let is_held = ui.input(|input| input.pointer.any_down());
        let is_over = !is_held && self.wanted.is_none();
        match self.shown.take() {
            Some((settings, result)) if is_over => {
                let kept = ctx.session.get_or_default::<KeptSettings>();
                kept.keep(&settings, &last.look.kept);
                self.result = Some(result.clone());
                let settings = ActionSettings(settings);
                ctx.session.insert(ReadyOperation {
                    action: Operate {
                        kind: last.look.id().to_owned(),
                        settings: settings.clone(),
                        ..Operate::default()
                    },
                    mesh: last.result.clone(),
                    base: last.base.clone(),
                    result: Ok(result),
                });
                ctx.commands.act_late(&ChangeLast { settings });
                last
            }
            shown => {
                if let Some((_, mesh)) = &shown {
                    ctx.commands.hold(replace(&last.path, mesh.clone()));
                }
                self.shown = shown;
                last
            }
        }
    }

    /// Shows what was done in the background. If it failed, the settings go back to the last ones
    /// that work.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the editor gives to the panel.
    fn take_result(&mut self, ctx: &mut PanelContext) {
        let Some(result) = self.running.as_ref().and_then(RunningOperation::take) else {
            return;
        };
        let Some(running) = self.running.take() else {
            return;
        };
        let settings = running.into_settings();
        let is_last = self.wanted.as_ref() == Some(&settings);
        self.wanted.take_if(|_| is_last);
        match result {
            Ok(mesh) => self.shown = Some((settings, mesh)),
            Err(error) => ctx.messages.add(Level::Warning, "modeling", error),
        }
    }

    /// Does the operation again with other settings.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the editor gives to the panel.
    /// * `last` - What was just done.
    /// * `settings` - What the user chose.
    fn start(&mut self, ctx: &mut PanelContext, last: &LastOperation, settings: Value) {
        let operation = LastOperation {
            settings,
            ..last.clone()
        };
        match RunningOperation::start(ctx.world, operation) {
            Ok(running) => self.running = Some(running),
            Err(error) => {
                self.wanted = None;
                ctx.messages.add(Level::Warning, "modeling", error);
            }
        }
    }
}

/// The part of the panel that it is in.
fn block() -> Block<'static> {
    Block::new(
        Id::unique("last operation"),
        Icon::Undo,
        tr("Last operation"),
    )
}
