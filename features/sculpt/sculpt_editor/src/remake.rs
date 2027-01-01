use crate::brush_panel::missing_field;
use crate::settings::SculptSettings;
use crate::target::{Target, kept_faces};
use editor_api::egui::{ScrollArea, Ui};
use editor_api::ui_kit::{Block, Button, Icon, Theme, caption, shortcut_text, tr};
use editor_api::{ActionSettings, Panel, PanelContext, WorldView};
use engine_api::Extensions;
use engine_api::ecs::{ComponentDescriptor, Entity, Value};
use inspector_editor_types::{About, edit_value};
use modeling_editor_types::{
    Operate, OperationEntry, OperationLook, ToolChoices, operation_descriptor, operation_look,
};
use sculpt_editor_types::{SculptRemake, SculptSections, sculpt_remakes};

/// An operation whose plugin is there, with its settings as the user left them.
pub struct Remake {
    shown: SculptRemake,
    look: OperationLook,
    descriptor: ComponentDescriptor,
    settings: Value,
}

impl Remake {
    /// The settings of an operation. `None` if its plugin is gone.
    ///
    /// # Arguments
    ///
    /// * `shown` - The operation.
    /// * `world` - The scene, which has the operations.
    /// * `extensions` - What the plugins bring to the editor.
    /// * `choices` - What the user chose.
    pub fn new(
        shown: SculptRemake,
        world: WorldView,
        extensions: &Extensions,
        choices: &ToolChoices,
    ) -> Option<Self> {
        let look = operation_look(extensions, shown.operation)?;
        let descriptor = operation_descriptor(world, shown.operation)?;
        let entry = OperationEntry::hidden(shown.label);
        let mut settings = look.first_settings(&descriptor, &entry, None)?;
        choices.fill(shown.operation, &mut settings);
        Some(Self {
            shown,
            look,
            descriptor,
            settings,
        })
    }

    /// What does it to the whole mesh of the last selected object.
    pub fn action(&self) -> Operate {
        Operate {
            kind: self.shown.operation.to_owned(),
            settings: ActionSettings(self.settings.clone()),
            is_whole: true,
            ..Operate::default()
        }
    }

    /// The settings, and the button that does it.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw them.
    /// * `ctx` - Keeps what the user chooses, and does it.
    /// * `can_apply` - Whether there is a mesh to change.
    fn ui(&self, ui: &mut Ui, ctx: &mut PanelContext, can_apply: bool) {
        let about = About {
            component: &self.descriptor,
            look: Some(&self.look.settings),
        };
        let mut new = self.settings.clone();
        if edit_value(ui, ctx, &mut new, about).is_some() {
            let choices = ctx.session.get_or_default::<ToolChoices>();
            let names = self.look.settings.fields.iter().map(|field| field.name);
            let changed = names.filter(|name| new.get(name) != self.settings.get(name));
            for (name, value) in changed.filter_map(|name| Some((name, new.get(name)?))) {
                choices.choose(self.shown.operation, name, value.clone());
            }
        }
        let button = Button::new(tr(self.shown.button)).wide();
        let button = ui.add_enabled_ui(can_apply, |ui| button.show(ui)).inner;
        if button.clicked() {
            ctx.commands.act_late(&self.action());
        }
    }
}

/// Every operation that can be done to a sculpture, the first one to show first.
///
/// # Arguments
///
/// * `ctx` - What the editor gives to a panel.
fn remakes(ctx: &mut PanelContext) -> Vec<Remake> {
    let choices = ctx.session.get_or_default::<ToolChoices>();
    let known = sculpt_remakes(ctx.extensions).into_iter();
    let there = known.filter_map(|shown| Remake::new(shown, ctx.world, ctx.extensions, choices));
    there.collect()
}

/// What the plugins let the user do to the mesh, the first one to show first.
///
/// # Arguments
///
/// * `ui` - Where to draw them.
/// * `ctx` - What they can read and change.
/// * `object` - The object that the user sculpts.
fn sections(ui: &mut Ui, ctx: &mut PanelContext, object: Entity) {
    let all = ctx.extensions.get::<SculptSections>();
    let mut all: Vec<_> = all
        .filter_map(|section| Some((section.call(|it| (it.order(), it.label()))?, section)))
        .collect();
    all.sort_by_key(|(place, _)| *place);
    for ((_, label), section) in all {
        section.call(|section| {
            let id = ui.scope_id().with(label);
            let block = Block::new(id, section.icon(), tr(label));
            block.show(ui, |ui| section.ui(ui, ctx, object));
        });
    }
}

/// What makes the faces again, with the settings.
pub struct RemakePanel;

impl Panel for RemakePanel {
    fn title(&self) -> &str {
        "Mesh"
    }

    fn icon(&self) -> Icon {
        Icon::Mesh
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let target = Target::find(ctx.world, ctx.selection.main());
        let can_apply = target.as_ref().is_ok_and(|it| it.check_faces().is_ok());
        let object = match target {
            Ok(target) => {
                if !can_apply {
                    caption(ui, kept_faces());
                }
                Some(target.object)
            }
            Err(missing) => {
                missing_field(ui, ctx, missing);
                missing.object()
            }
        };
        ScrollArea::vertical().show(ui, |ui| {
            let id = ui.scope_id().with("detail");
            Block::new(id, Icon::Grid, tr("Dynamic detail")).show(ui, |ui| {
                let settings = ctx.session.get_or_default::<SculptSettings>();
                settings.detail.ui(ui);
            });
            if let Some(object) = object {
                sections(ui, ctx, object);
            }
            for remake in remakes(ctx) {
                let shown = remake.shown;
                let id = ui.scope_id().with(shown.operation);
                let shortcut = shown.shortcut.map(|it| shortcut_text(ui, &it));
                let shortcut = shortcut.unwrap_or_default();
                let block = Block::new(id, shown.icon, tr(shown.label));
                let block = block.status(&shortcut, Theme::of(ui).muted);
                block.show(ui, |ui| remake.ui(ui, ctx, can_apply));
            }
        });
    }
}
