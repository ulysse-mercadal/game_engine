use crate::lesson::LessonCard;
use crate::mesh_actions::GiveOwnMesh;
use crate::modifier_actions::{
    AddModifier, ApplyOneModifier, BindModifier, EnableModifier, MoveModifier, RemoveModifier,
    SetModifier, binding,
};
use crate::modifier_film::show_beside;
use crate::objects;
use edit_mesh_types::EditableMesh;
use editor_api::egui::{Response, ScrollArea, Ui};
use editor_api::ui_kit::{
    Button, Entry, Heading, Icon, Theme, caption, empty_state, error_details, menu, tr,
};
use editor_api::{ActionSettings, GameState, Looks, Panel, PanelContext, WorldView};
use engine_api::Extensions;
use engine_api::ecs::{ChildOf, Entity};
use inspector_editor_types::{About, edit_value, object_title, value_summary};
use modeling_editor_types::{MakeMeshEditable, ModifierLook, ModifierLooks, ModifierParts};
use modeling_types::{MeshFile, MeshFiles, ModifiedMeshes, Modifiers, StackedModifier};

/// The height of what a plugin says about an error.
const ERROR_ROOM: f32 = 80.0;

/// The changes to the mesh that stay changeable, from the first one that is applied. It is about a
/// single object: the main one, when several are selected.
pub struct ModifiersPanel(pub LessonCard);

/// A modifier of the object that is shown.
pub struct Shown {
    pub entity: Entity,
    pub look: ModifierLook,
    pub order: i32,
}

/// What the user asked for in the menu of a modifier.
enum Asked {
    Up,
    Down,
    Apply,
    Remove,
}

impl Panel for ModifiersPanel {
    fn title(&self) -> &str {
        "Modifiers"
    }

    fn icon(&self) -> Icon {
        Icon::Modifier
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let object = ctx.selection.main();
        let object = object.filter(|object| objects::can_edit(ctx.world, *object));
        let Some(object) = object else {
            let help = tr("Select an object that has a mesh to change its shape.");
            return empty_state(ui, Icon::Modifier, tr("No mesh is selected"), help);
        };
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.push_id(object, |ui| {
                object_title(ui, ctx, &[object]);
                ui.add_space(8.0);
                of_object(ui, ctx, &self.0, object);
            });
        });
    }
}

/// The modifiers of an object. If its mesh comes from a file, the panel offers to make
/// it editable first.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `ctx` - What the panel can read and change.
/// * `cards` - Draws the examples.
/// * `object` - The object.
fn of_object(ui: &mut Ui, ctx: &mut PanelContext, cards: &LessonCard, object: Entity) {
    if ctx.world.get::<EditableMesh>(object).is_none() {
        caption(
            ui,
            tr("This mesh comes from a file. Modifiers need one of their own."),
        );
        ui.add_space(4.0);
        let button = Button::new(tr("Make the mesh editable")).wide();
        if button.show(ui).clicked() {
            ctx.commands.act(&MakeMeshEditable {
                object: Some(object),
            });
        }
        return;
    }
    if let Some(error) = file_error(ctx.world, object) {
        error_details(ui, &error, ERROR_ROOM);
        return;
    }
    if objects::is_shared(ctx.world, object) {
        shared_mesh(ui, ctx, object);
    }
    let shown = modifiers(ctx.world, ctx.extensions, object);
    for (index, modifier) in shown.iter().enumerate() {
        ui.push_id(modifier.entity, |ui| {
            if let Some(asked) = modifier_ui(ui, ctx, cards, object, modifier, (index, shown.len()))
            {
                run(ctx, modifier.entity, index as u32, asked);
            }
        });
        ui.add_space(6.0);
    }
    ui.add_space(4.0);
    add_menu(ui, ctx, cards, object);
    ui.add_space(12.0);
}

/// Tells that other objects have the same mesh, and offers to change this object alone.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `ctx` - What the panel can read and change.
/// * `object` - The object.
fn shared_mesh(ui: &mut Ui, ctx: &mut PanelContext, object: Entity) {
    caption(
        ui,
        tr("Other objects have the same mesh, and change with it."),
    );
    ui.add_space(4.0);
    let label = tr("Give it its own mesh");
    if Button::new(label).wide().show(ui).clicked() {
        ctx.commands.act(&GiveOwnMesh {
            objects: vec![object],
        });
    }
    ui.add_space(4.0);
}

/// Why the file of the mesh of an object could not be read. `None` if the mesh is
/// there.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `object` - The object.
fn file_error(world: WorldView, object: Entity) -> Option<String> {
    let path = &world.get::<EditableMesh>(object)?.path;
    let files = world.resource::<MeshFiles>()?;
    match files.0.get(path) {
        Some(MeshFile::Failed(error)) if crate::state::stored(world, path).is_none() => {
            Some(format!("{path}\n{error}"))
        }
        _ => None,
    }
}

/// The modifiers of an object that some plugin knows how to show, in order.
///
/// # Arguments
///
/// * `world` - Where the object is.
/// * `extensions` - What the plugins bring to the editor.
/// * `object` - The one with the modifiers.
pub fn modifiers(world: WorldView, extensions: &Extensions, object: Entity) -> Vec<Shown> {
    let looks = looks(extensions);
    let children = world.sources::<ChildOf>(object).iter();
    let shown = children.filter_map(|child| {
        let order = world.get::<StackedModifier>(*child)?.order;
        let components = world.components_of(*child);
        let look = looks
            .iter()
            .find(|look| components.contains(&look.component))?;
        Some(Shown {
            entity: *child,
            look: look.clone(),
            order,
        })
    });
    let mut shown: Vec<_> = shown.collect();
    shown.sort_by_key(|it| (it.order, it.entity));
    shown
}

/// What the user reads for a modifier, in English.
///
/// # Arguments
///
/// * `looks` - How the components are shown.
/// * `component` - The one of the modifier.
pub fn label(looks: &Looks, component: &'static str) -> &'static str {
    let label = looks.get(component).map(|look| look.label);
    let label = label.filter(|label| !label.is_empty());
    label.unwrap_or(component)
}

/// How the modifiers are listed.
///
/// # Arguments
///
/// * `extensions` - What the plugins bring to the editor.
pub fn looks(extensions: &Extensions) -> Vec<ModifierLook> {
    let looks = extensions.get::<ModifierLooks>();
    looks
        .filter_map(|look| look.call(ModifierLook::clone))
        .collect()
}

/// A button with the modifiers that can be added, by group. Only those whose plugin runs
/// are there.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `ctx` - What the panel can read and change.
/// * `cards` - Draws the examples.
/// * `object` - The object.
fn add_menu(ui: &mut Ui, ctx: &mut PanelContext, cards: &LessonCard, object: Entity) {
    let button = Button::new(tr("Add a modifier")).icon(Icon::Add).wide();
    menu(&button.show(ui), |ui| {
        let known = known(ctx.world);
        let mut looks = looks(ctx.extensions);
        looks.retain(|look| known.contains(&look.component));
        let mut groups: Vec<&str> = Vec::new();
        for look in &looks {
            if !groups.contains(&look.group) {
                groups.push(look.group);
            }
        }
        for group in groups {
            let icon = group_icon(group);
            Entry::new(tr(group)).icon(icon).show_menu(ui, |ui| {
                let looks = looks.iter().filter(|look| look.group == group);
                looks.for_each(|look| add_entry(ui, ctx, cards, object, look));
            });
        }
    });
}

/// The icon of a group of modifiers.
///
/// # Arguments
///
/// * `group` - Its name.
fn group_icon(group: &str) -> Icon {
    match group {
        ModifierLook::DEFORM => Icon::ModifierDeform,
        ModifierLook::DATA => Icon::Stats,
        _ => Icon::Modifier,
    }
}

/// A line of the menu that adds a modifier.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `ctx` - What the panel can read and change.
/// * `cards` - Draws the examples.
/// * `object` - The object.
/// * `look` - The modifier.
fn add_entry(
    ui: &mut Ui,
    ctx: &mut PanelContext,
    cards: &LessonCard,
    object: Entity,
    look: &ModifierLook,
) {
    let component = look.component;
    let icon = ctx.looks.get(component);
    let icon = icon.map_or(Icon::Modifier, |look| look.icon);
    let label = tr(label(ctx.looks, component));
    let line = Entry::new(label).icon(icon).show(ui);
    if let Some(lesson) = &look.lesson {
        show_beside(&line, ctx, cards, component, lesson);
    }
    if line.clicked() {
        ctx.commands.act(&AddModifier {
            object: Some(object),
            kind: component.to_owned(),
            ..AddModifier::default()
        });
    }
}

/// The modifiers whose plugin runs.
///
/// # Arguments
///
/// * `world` - The scene, which has them.
pub fn known(world: WorldView) -> Vec<&'static str> {
    let Some(extensions) = world.resource::<Extensions>() else {
        return Vec::new();
    };
    let kinds = extensions.get::<Modifiers>();
    kinds
        .filter_map(|kind| kind.call(|kind| kind.component()))
        .collect()
}

/// The title of a modifier, with its menu, then its settings. Returns what the user
/// asks for.
///
/// The first time that the modifiers show, only the last one is open. While one is
/// closed, its title says its main values, or its error.
///
/// It cannot be applied to a mesh that other objects have, since the result would be
/// for them too.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `ctx` - What the panel can read and change.
/// * `cards` - Draws the examples.
/// * `object` - The object.
/// * `modifier` - The modifier.
/// * `index` - Its place among those of the object.
/// * `count` - How many of them there are.
fn modifier_ui(
    ui: &mut Ui,
    ctx: &mut PanelContext,
    cards: &LessonCard,
    object: Entity,
    modifier: &Shown,
    (index, count): (usize, usize),
) -> Option<Asked> {
    let Shown { entity, look, .. } = modifier;
    let component = look.component;
    let settings_look = ctx.looks.get(component);
    let icon = settings_look.map_or(Icon::Modifier, |look| look.icon);
    let is_enabled = ctx.world.is_enabled(*entity, component) == Some(true);
    let id = ui.scope_id().with("modifier");
    let error = error_of(ctx.world, object, *entity);
    let title = Heading::new(id, icon, tr(label(ctx.looks, component)));
    let title = title.enabled(Some(is_enabled)).summary(|ui| match &error {
        Some(error) => (error.clone(), Theme::of(ui).error),
        None => {
            let text = summary(ui, ctx, *entity, component);
            (text, Theme::of(ui).muted)
        }
    });
    let title = title.starts_open(index + 1 == count).show(ui);
    if let Some(lesson) = &look.lesson {
        show_beside(&title.line, ctx, cards, component, lesson);
    }
    if title.is_toggled {
        ctx.commands.act(&EnableModifier {
            modifier: *entity,
            is_enabled: !is_enabled,
        });
    }
    let can_apply =
        is_enabled && ctx.game == GameState::Stopped && !objects::is_shared(ctx.world, object);
    let asked = modifier_menu(&title.options, index, count, can_apply);
    if title.is_open {
        ui.add_space(2.0);
        if let Some(error) = error {
            error_details(ui, &error, ERROR_ROOM);
            ui.add_space(2.0);
        }
        ui.add_enabled_ui(is_enabled, |ui| {
            fields(ui, ctx, *entity, component);
            parts(ui, ctx, object, component);
        });
    }
    asked
}

/// The menu of a modifier. Returns what the user asks for.
///
/// # Arguments
///
/// * `button` - What opens it.
/// * `index` - The place of the modifier among those of the object.
/// * `count` - How many of them there are.
/// * `can_apply` - Whether the modifier can be applied now.
fn modifier_menu(button: &Response, index: usize, count: usize, can_apply: bool) -> Option<Asked> {
    let mut asked = None;
    menu(button, |ui| {
        let lines = [
            (tr("Move up"), Icon::ChevronUp, index > 0, Asked::Up),
            (
                tr("Move down"),
                Icon::ChevronDown,
                index + 1 < count,
                Asked::Down,
            ),
            (tr("Apply"), Icon::Check, can_apply, Asked::Apply),
            (tr("Remove"), Icon::Delete, true, Asked::Remove),
        ];
        for (label, icon, is_possible, action) in lines {
            let line = Entry::new(label).icon(icon).enabled(is_possible);
            if line.show(ui).clicked() {
                asked = Some(action);
            }
        }
    });
    asked
}

/// Why a modifier could not be done.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `object` - The object.
/// * `modifier` - The modifier.
fn error_of(world: WorldView, object: Entity, modifier: Entity) -> Option<String> {
    let meshes = world.resource::<ModifiedMeshes>()?;
    let error = meshes.0.get(&object)?.errors.get(&modifier)?;
    Some(tr(error).to_owned())
}

/// What to write next to the name of a modifier that is closed.
///
/// # Arguments
///
/// * `ui` - Any part of the window.
/// * `ctx` - What the panel can read and change.
/// * `modifier` - The modifier.
/// * `component` - Its settings.
fn summary(ui: &Ui, ctx: &mut PanelContext, modifier: Entity, component: &'static str) -> String {
    let about = ctx.world.component(component).map(|descriptor| About {
        component: descriptor,
        look: ctx.looks.get(component),
    });
    let value = ctx.world.value(modifier, component).and_then(Result::ok);
    let known = value.zip(about);
    known.map_or_else(String::new, |(value, about)| {
        value_summary(ui, ctx, &value, about)
    })
}

/// The settings of a modifier.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `ctx` - What the panel can read and change.
/// * `modifier` - The modifier.
/// * `component` - The component that holds its settings.
fn fields(ui: &mut Ui, ctx: &mut PanelContext, modifier: Entity, component: &'static str) {
    let Some(descriptor) = ctx.world.component(component) else {
        return;
    };
    let mut value = match ctx.world.value(modifier, component) {
        Some(Ok(value)) => value,
        Some(Err(error)) => return error_details(ui, &error, ERROR_ROOM),
        None => return,
    };
    let about = About {
        component: descriptor,
        look: ctx.looks.get(component),
    };
    let change = edit_value(ui, ctx, &mut value, about);
    bind_button(ui, ctx, modifier, component);
    let Some(change) = change else {
        return;
    };
    let set = SetModifier {
        modifier,
        settings: ActionSettings(value),
    };
    match change.gesture {
        Some(gesture) => ctx.commands.act_during(gesture, &set),
        None => ctx.commands.act(&set),
    }
}

/// What the plugins put below the settings of a modifier.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `ctx` - What the panel can read and change.
/// * `object` - What has the modifier.
/// * `component` - The component that holds its settings.
fn parts(ui: &mut Ui, ctx: &mut PanelContext, object: Entity, component: &str) {
    for part in ctx.extensions.get::<ModifierParts>() {
        part.call(|part| {
            if part.component() == component {
                ui.add_space(4.0);
                part.ui(ui, ctx, object);
            }
        });
    }
}

/// The button that binds a modifier to the object that it follows, or takes it back.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `ctx` - What the panel can read and change.
/// * `modifier` - The modifier.
/// * `component` - The component that holds its settings.
fn bind_button(ui: &mut Ui, ctx: &mut PanelContext, modifier: Entity, component: &str) {
    let Some(binding) = binding(ctx.extensions, component) else {
        return;
    };
    let [has_target, is_bound] = binding.state(ctx.world, modifier);
    if !has_target {
        return caption(ui, tr("Choose the object to follow first"));
    }
    let label = if is_bound { tr("Unbind") } else { tr("Bind") };
    ui.add_space(4.0);
    if Button::new(label)
        .icon(Icon::Link)
        .wide()
        .show(ui)
        .clicked()
    {
        ctx.commands.act(&BindModifier {
            modifier,
            is_bound: !is_bound,
        });
    }
}

/// Does what the user chose in the menu of a modifier.
///
/// # Arguments
///
/// * `ctx` - What the editor gives to the panel.
/// * `modifier` - The modifier.
/// * `position` - How many are applied before it.
/// * `asked` - What to do.
fn run(ctx: &mut PanelContext, modifier: Entity, position: u32, asked: Asked) {
    let moved = |position| MoveModifier { modifier, position };
    match asked {
        Asked::Up => ctx.commands.act(&moved(position - 1)),
        Asked::Down => ctx.commands.act(&moved(position + 1)),
        Asked::Apply => ctx.commands.act(&ApplyOneModifier { modifier }),
        Asked::Remove => ctx.commands.act(&RemoveModifier { modifier }),
    }
}
