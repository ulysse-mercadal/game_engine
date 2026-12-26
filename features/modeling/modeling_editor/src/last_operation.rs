use crate::operations::{descriptor, replace};
use edit_mesh_types::EditMesh;
use editor_api::egui::{Id, Ui};
use editor_api::ui_kit::{Block, Theme, tr};
use editor_api::{ActionSettings, Level, PanelContext, WorldView};
use engine_api::ecs::{ComponentDescriptor, Resource, Value};
use inspector_editor_types::{About, edit_value};
use modeling_editor_types::{
    ChangeLast, KeptSettings, LastOperation, MODELING, Operate, ReadyOperation, RunningOperation,
};
use scene_editor_types::ViewBox;
use std::sync::Arc;

/// The box over the view with the settings of what was just done to a mesh, if it has some. Changing one does it
/// again from the start.
pub struct LastOperationBox;

impl ViewBox for LastOperationBox {
    fn workspace(&self) -> Option<&str> {
        Some(MODELING)
    }

    fn is_shown(&self, ctx: &PanelContext) -> bool {
        let session = &ctx.session;
        let last = session.get::<LastOperation>();
        let adjusting = session.get::<Adjusting>();
        last.is_some_and(|last| {
            let is_shown = |it: &Adjusting| it.is_shown(ctx.world, last);
            let mut fields = last.look.settings.fields.iter();
            fields.any(|field| !field.is_hidden)
                && (last.is_current(ctx.world) || adjusting.is_some_and(is_shown))
        })
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut PanelContext) {
        let mut adjusting = ctx.session.remove::<Adjusting>().unwrap_or_default();
        adjusting.ui(ui, ctx);
        ctx.session.insert(adjusting);
    }
}

/// What the user changes in the settings of the last operation. It is done in the background. While the mouse is
/// held, the result is only shown. It is in the session.
#[derive(Resource, Default)]
#[resource(id = "modeling_editor.adjusting")]
struct Adjusting {
    /// What the user chose, until it is done.
    wanted: Option<Value>,
    running: Option<RunningOperation>,
    /// What was done with other settings, until the user releases the mouse.
    shown: Option<(Value, Arc<EditMesh>)>,
    /// What the last operation gave, to forget the rest once there is another one.
    result: Option<Arc<EditMesh>>,
}

impl Adjusting {
    /// Shows the settings, and follows what the user changes.
    ///
    /// # Arguments
    ///
    /// * `ui` - The box.
    /// * `ctx` - What the editor gives to the box.
    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let Some(last) = ctx.session.get::<LastOperation>().cloned() else {
            return;
        };
        self.follow_last(&last);
        let Some(descriptor) = descriptor(ctx.world, last.look.id()) else {
            return;
        };
        let title = tr(last.label);
        let mut block = Block::new(Id::unique("last operation"), last.icon(), title);
        if self.running.is_some() {
            block = block.status("…", Theme::of(ui).muted);
        }
        block.show(ui, |ui| self.edit(ui, ctx, &last, &descriptor));
        self.follow(ui, ctx, &last);
    }

    /// Forgets what is wanted, running or shown for an operation that is not the last one anymore.
    ///
    /// # Arguments
    ///
    /// * `last` - What was just done.
    fn follow_last(&mut self, last: &LastOperation) {
        let result = self.result.as_ref();
        if !result.is_some_and(|result| Arc::ptr_eq(result, &last.result)) {
            *self = Self {
                result: Some(last.result.clone()),
                ..Self::default()
            };
        }
    }

    /// Whether the mesh is what other settings gave.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene that has the mesh.
    /// * `last` - What was just done.
    fn is_shown(&self, world: WorldView, last: &LastOperation) -> bool {
        let shown = self.shown.as_ref();
        shown.is_some_and(|(_, mesh)| last.is_now(world, mesh))
    }

    /// The fields of the settings.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the box is drawn.
    /// * `ctx` - What the editor gives to the box.
    /// * `last` - What was just done.
    /// * `descriptor` - The settings that the operation has.
    fn edit(
        &mut self,
        ui: &mut Ui,
        ctx: &mut PanelContext,
        last: &LastOperation,
        descriptor: &ComponentDescriptor,
    ) {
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

    /// Does what the user chose. A single change can be undone, whatever the settings that the mouse went through.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the box is drawn.
    /// * `ctx` - What the editor gives to the box.
    /// * `last` - What was just done.
    fn follow(&mut self, ui: &Ui, ctx: &mut PanelContext, last: &LastOperation) {
        self.take_result(ctx);
        if self.running.is_none()
            && let Some(settings) = self.wanted.clone()
        {
            self.start(ctx, last, settings);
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
            }
            shown => {
                if let Some((_, mesh)) = &shown {
                    ctx.commands.hold(replace(&last.path, mesh.clone()));
                }
                self.shown = shown;
            }
        }
    }

    /// Shows what was done in the background. If it failed, the settings go back to the last ones
    /// that work.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the editor gives to the box.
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
    /// * `ctx` - What the editor gives to the box.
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
