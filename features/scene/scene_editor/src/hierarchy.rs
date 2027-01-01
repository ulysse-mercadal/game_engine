use crate::actions;
use crate::drop::{self, drop_below};
use editor_api::egui::collapsing_header::CollapsingState;
use editor_api::egui::{
    Align, Id, Key, KeyboardShortcut, Label, Rect, Response, RichText, ScrollArea, Sense, Ui,
};
use editor_api::ui_kit::{
    Entry, Icon, RowResponse, Theme, TreeRow, Written, context_menu, icon_button, search,
    shortcut_text, tr, write_over,
};
use editor_api::{Panel, PanelContext, WorldView, is_shortcut_pressed};
use engine_api::ecs::{ChildOf, Entity, SceneNumber};
use scene_editor_types::{
    ActivateObjects, AddObject, Align as AlignObjects, AskedName, Axis, DeleteObjects,
    DuplicateObjects, MakeGroup, MoveObjects, RenameObject, ShowObjects, ancestors, is_any_active,
    is_any_visible, is_hidden, parent_of,
};
use scene_types::{Hidden, Name};
use std::collections::HashSet;

/// The entities as a tree of parents and children.
#[derive(Default)]
pub struct Hierarchy {
    wanted: String,
    /// The entity whose name is being written.
    renamed: Option<Entity>,
    /// The last selected entity that was brought into view.
    shown: Option<Entity>,
    /// The number of the last frame that drew the panel.
    last_frame: Option<u64>,
}

/// How deep the tree is open at first.
const OPEN_DEPTH: usize = 2;

impl Panel for Hierarchy {
    fn title(&self) -> &str {
        "Hierarchy"
    }

    fn icon(&self) -> Icon {
        Icon::Scene
    }

    /// If the row that is renamed is hidden, its field is closed, or it would open by
    /// surprise later. A name that was asked for while the panel was not drawn is forgotten for the
    /// same reason.
    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        self.top(ui, ctx);
        let selected = ctx.selection.main();
        let is_new = selected != self.shown;
        self.shown = selected;
        if let Some(entity) = selected.filter(|_| is_new) {
            open_parents(ui, ctx.world, entity);
        }
        let mut tree = Tree {
            renamed: &mut self.renamed,
            is_renaming: false,
            reveals: is_new,
            rows: Vec::new(),
            last_of_range: None,
            hidden: Hidden::spread(&ctx.world.query(), |it| ctx.world.sources::<ChildOf>(it)),
        };
        ui.spacing_mut().item_spacing.y = 0.0;
        ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| match self.wanted.trim() {
                "" => tree.scene(ui, ctx),
                wanted => tree.found(ui, ctx, wanted),
            });
        tree.select_range(ctx);
        if !tree.is_renaming {
            self.renamed = None;
        }
        let wants_rename = ui.ui_contains_pointer() && is_shortcut_pressed(ui, Key::F2);
        let asked = ctx.session.get_or_default::<AskedName>().0.take();
        let frame = ui.ctx().cumulative_frame_nr();
        let last_frame = self.last_frame.replace(frame);
        let asked = asked.filter(|_| last_frame.is_some_and(|last| frame.abs_diff(last) <= 1));
        if let Some(entity) = asked.or(selected.filter(|_| wants_rename)) {
            open_parents(ui, ctx.world, entity);
            self.renamed = Some(entity);
        }
    }
}

impl Hierarchy {
    /// The search, and the button to add an entity.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `ctx` - What the panel can read and change.
    fn top(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let width = ui.available_width() - 28.0;
            ui.allocate_ui(editor_api::egui::vec2(width, 28.0), |ui| {
                search(ui, tr("Search for an object"), &mut self.wanted);
            });
            ui.with_layout(
                editor_api::egui::Layout::right_to_left(Align::Center),
                |ui| {
                    if icon_button(ui, Icon::Add, tr("New object")).clicked() {
                        ctx.commands.act(&AddObject::default());
                    }
                },
            );
        });
        ui.add_space(2.0);
    }
}

/// What the rows share while they are drawn.
struct Tree<'a> {
    renamed: &'a mut Option<Entity>,
    /// Whether the row of that entity is there.
    is_renaming: bool,
    /// Scrolls to the main selected row.
    reveals: bool,
    /// Every entity that has a row, from top to bottom.
    rows: Vec<Entity>,
    /// Selects every row from the main selected one to this one.
    last_of_range: Option<Entity>,
    /// What is not drawn.
    hidden: HashSet<Entity>,
}

/// What is dragged from the tree.
type Dragged = Vec<Entity>;

impl Tree<'_> {
    /// The whole scene, below a row with its name.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `ctx` - What the panel can read and change.
    fn scene(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let id = Id::unique("hierarchy scene");
        let mut state = CollapsingState::load_with_default_open(ui.ctx(), id, true);
        let row = TreeRow {
            depth: 0,
            icon: Icon::Scene,
            label: ctx.scene,
            is_open: Some(state.is_open()),
            is_selected: false,
            is_hovered: false,
            is_target: is_target(ui, id),
            is_dimmed: false,
            is_visible: None,
        };
        let response = row.show(ui, id.with("row"));
        if response.is_toggled {
            state.toggle(ui);
        }
        if state.is_open() {
            let is_root = |entity: &Entity| parent_of(ctx.world, *entity).is_none();
            let mut roots: Vec<_> = ctx.world.entities().filter(is_root).collect();
            roots.sort_by_cached_key(|root| rank(ctx.world, *root));
            for root in roots {
                self.entity(ui, ctx, root, 1);
            }
        }
        state.store(ui.ctx());
        let empty = ui.available_size_before_wrap();
        let below = ui.allocate_response(empty, Sense::click());
        if below.clicked() || response.row.clicked() {
            ctx.selection.clear();
        }
        let is_target = response.row.dnd_hover_payload::<Dragged>().is_some()
            || drop::is_target(&response.row, ctx);
        remember_target(ui, id, is_target);
        drop_below(&below, ctx, None);
        drop_below(&response.row, ctx, None);
        let dropped = below.dnd_release_payload::<Dragged>();
        let dropped = dropped.or_else(|| response.row.dnd_release_payload::<Dragged>());
        if let Some(dropped) = dropped {
            move_to(ctx, &dropped, None);
        }
    }

    /// Draws the row of an object, then those of its children if it is open.
    ///
    /// The children are sorted, since the order of the links changes when a child is
    /// removed and put back.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `ctx` - What the panel can read and change.
    /// * `entity` - The object.
    /// * `depth` - How far the row is from the left: 1 for an object without a parent,
    ///   since the row of the scene is at 0.
    fn entity(&mut self, ui: &mut Ui, ctx: &mut PanelContext, entity: Entity, depth: usize) {
        let mut children = ctx.world.sources::<ChildOf>(entity).to_vec();
        children.sort_by_cached_key(|child| rank(ctx.world, *child));
        let id = row_id(entity);
        let is_open = depth < OPEN_DEPTH;
        let mut state = CollapsingState::load_with_default_open(ui.ctx(), id, is_open);
        let is_open = (!children.is_empty()).then(|| state.is_open());
        if self.row(ui, ctx, entity, depth, is_open) {
            state.toggle(ui);
        }
        state.store(ui.ctx());
        if is_open == Some(true) {
            for child in children {
                self.entity(ui, ctx, child, depth + 1);
            }
        }
    }

    /// The entities whose name has this text, without their parents.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `ctx` - What the panel can read and change.
    /// * `wanted` - The text.
    fn found(&mut self, ui: &mut Ui, ctx: &mut PanelContext, wanted: &str) {
        let wanted = wanted.to_lowercase();
        let is_found = |entity: &Entity| name(ctx.world, *entity).to_lowercase().contains(&wanted);
        let found: Vec<_> = ctx.world.entities().filter(is_found).collect();
        if found.is_empty() {
            ui.add_space(8.0);
            let text = RichText::new(tr("No object has this name."));
            let text = text.color(Theme::of(ui).muted);
            ui.vertical_centered(|ui| ui.add(Label::new(text).wrap()));
        }
        for entity in found {
            self.row(ui, ctx, entity, 0, None);
        }
    }

    /// Draws the row of an object. Returns whether the chevron was clicked.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `ctx` - What the panel can read and change.
    /// * `entity` - The object.
    /// * `depth` - How far the row is from the left, as a number of steps. 0 is the left
    ///   edge.
    /// * `is_open` - Whether its children are shown. `None` for a row without a chevron: it
    ///   has no children, or it was found by the search.
    fn row(
        &mut self,
        ui: &mut Ui,
        ctx: &mut PanelContext,
        entity: Entity,
        depth: usize,
        is_open: Option<bool>,
    ) -> bool {
        self.rows.push(entity);
        let id = row_id(entity);
        let name = name(ctx.world, entity);
        let row = TreeRow {
            depth,
            icon: ctx.looks.icon(ctx.world, entity),
            label: &name,
            is_open,
            is_selected: ctx.selection.contains(entity),
            is_hovered: ctx.selection.hovered() == Some(entity),
            is_target: is_target(ui, id),
            is_dimmed: self.hidden.contains(&entity) || !ctx.world.is_active(entity),
            is_visible: Some(!is_hidden(ctx.world, entity)),
        };
        let response = row.show(ui, id.with("row"));
        if self.reveals && ctx.selection.main() == Some(entity) {
            response.row.scroll_to_me(None);
        }
        if *self.renamed == Some(entity) {
            self.is_renaming = true;
            self.rename(ui, ctx, entity, &name, response.label);
        }
        self.react(ui, ctx, entity, &response);
        response.is_toggled
    }

    /// Does what the user does with the row of an object: selects it, drags it, or uses its
    /// menu.
    ///
    /// Hiding, dragging and most of the menu are for all the selected objects if this one
    /// is selected. A new child and a new name are only for this one.
    ///
    /// # Arguments
    ///
    /// * `ui` - Any part of the window.
    /// * `ctx` - What the panel can read and change.
    /// * `entity` - The object.
    /// * `response` - What they did.
    fn react(&mut self, ui: &Ui, ctx: &mut PanelContext, entity: Entity, response: &RowResponse) {
        let row = &response.row;
        if row.hovered() {
            ctx.selection.hover(entity);
        }
        if row.clicked() && !response.is_toggled && !response.is_eye_clicked {
            self.select(ui, ctx, entity);
        }
        if row.secondary_clicked() && !ctx.selection.contains(entity) {
            ctx.selection.select(entity);
        }
        if row.double_clicked() {
            self.start_renaming(entity);
        }
        if response.is_eye_clicked {
            let hides = !is_hidden(ctx.world, entity);
            let objects = concerned(ctx, entity);
            show(ctx, &objects, !hides);
        }
        drag(ui, ctx, entity, row);
        let mut choice = None;
        context_menu(row, |ui| {
            choice = menu(ui, ctx.world, &concerned(ctx, entity));
        });
        if let Some(choice) = choice {
            self.make_choice(ctx, entity, choice);
        }
    }

    /// Does what the user chose in the menu of an object.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the panel can read and change.
    /// * `entity` - The object.
    /// * `choice` - What they chose.
    fn make_choice(&mut self, ctx: &mut PanelContext, entity: Entity, choice: Choice) {
        let objects = concerned(ctx, entity);
        match choice {
            Choice::AddChild => ctx.commands.act(&AddObject {
                parent: Some(entity),
                ..AddObject::default()
            }),
            Choice::Rename => self.start_renaming(entity),
            Choice::MoveToRoot => move_to(ctx, &objects, None),
            Choice::Duplicate => {
                ctx.commands.act(&DuplicateObjects { objects });
            }
            Choice::Group => ctx.commands.act(&MakeGroup { objects }),
            Choice::Align(axis) => {
                ctx.commands.act(&AlignObjects { objects, axis });
            }
            Choice::Hide(hides) => show(ctx, &objects, !hides),
            Choice::Activate(is_active) => {
                ctx.commands.act(&ActivateObjects { objects, is_active });
            }
            Choice::Delete => ctx.commands.act(&DeleteObjects { objects }),
        }
    }

    /// Selects the object that was clicked. With Ctrl, or Cmd on macOS, adds it to the
    /// selection or takes it out. With Shift, notes it as the end of a range, see
    /// `Tree::select_range`.
    ///
    /// # Arguments
    ///
    /// * `ui` - Any part of the window.
    /// * `ctx` - What the panel can read and change.
    /// * `entity` - The object.
    fn select(&mut self, ui: &Ui, ctx: &mut PanelContext, entity: Entity) {
        let keys = ui.input(|input| input.modifiers);
        if keys.shift && ctx.selection.main().is_some() {
            self.last_of_range = Some(entity);
        } else if keys.command {
            ctx.selection.toggle(entity);
        } else {
            ctx.selection.select(entity);
        }
    }

    /// Selects the rows from the main one to the one clicked with Shift, once every row is
    /// known. The main one stays the same, to choose another end after.
    ///
    /// If the main one is in a closed parent, or left out by the search, only the clicked
    /// one is selected.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the panel can read and change.
    fn select_range(&self, ctx: &mut PanelContext) {
        let row_of = |entity| self.rows.iter().position(|row| Some(*row) == entity);
        let main = ctx.selection.main();
        let Some(last) = row_of(self.last_of_range) else {
            return;
        };
        let Some(first) = row_of(main) else {
            return ctx.selection.select(self.rows[last]);
        };
        let range = &self.rows[first.min(last)..=first.max(last)];
        let others = range.iter().copied().filter(|row| Some(*row) != main);
        ctx.selection.select_all(others.chain(main));
    }

    /// Shows the field for the name of an object, in place of the name in its row, from the
    /// next frame.
    ///
    /// # Arguments
    ///
    /// * `entity` - The object.
    fn start_renaming(&mut self, entity: Entity) {
        *self.renamed = Some(entity);
        self.is_renaming = true;
    }

    /// Shows the field for the name of an object. An empty name changes nothing.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `ctx` - What the panel can read and change.
    /// * `entity` - The object.
    /// * `name` - What the row shows: its name, or its number if it has none.
    /// * `label` - Where the name is in the row.
    fn rename(
        &mut self,
        ui: &mut Ui,
        ctx: &mut PanelContext,
        entity: Entity,
        name: &str,
        label: Rect,
    ) {
        let area = label.expand2(editor_api::egui::vec2(8.0, 0.0));
        let id = row_id(entity).with("rename");
        let written = write_over(ui, id, area, name);
        if written != Written::NotYet {
            *self.renamed = None;
        }
        if let Written::Done(new) = written
            && new != name
            && !new.trim().is_empty()
        {
            let object = Some(entity);
            ctx.commands.act(&RenameObject { object, name: new });
        }
    }
}

/// The objects that a change to one of them is for: all the selected ones if it is selected, or
/// else only this one.
///
/// # Arguments
///
/// * `ctx` - What the panel can read and change.
/// * `entity` - The object.
fn concerned(ctx: &PanelContext, entity: Entity) -> Vec<Entity> {
    match ctx.selection.contains(entity) {
        true => ctx.selection.entities().to_vec(),
        false => vec![entity],
    }
}

/// Drags the row of an object, or drops something on it: other rows, that go below the object,
/// or files.
///
/// # Arguments
///
/// * `ui` - Any part of the window.
/// * `ctx` - What the panel can read and change.
/// * `entity` - The object.
/// * `row` - The row, with what the mouse does on it.
fn drag(ui: &Ui, ctx: &mut PanelContext, entity: Entity, row: &Response) {
    if row.drag_started() {
        row.dnd_set_drag_payload::<Dragged>(concerned(ctx, entity));
    }
    let dragged = row.dnd_hover_payload::<Dragged>();
    let is_target =
        dragged.is_some_and(|dragged| !dragged.contains(&entity)) || drop::is_target(row, ctx);
    drop_below(row, ctx, Some(entity));
    remember_target(ui, row_id(entity), is_target);
    if let Some(dropped) = row.dnd_release_payload::<Dragged>() {
        move_to(ctx, &dropped, Some(entity));
    }
}

/// Puts objects below another one, or at the root. One that is dropped on itself stays there.
///
/// # Arguments
///
/// * `ctx` - What the panel can read and change.
/// * `objects` - The objects.
/// * `parent` - What they go below. `None` for the root.
fn move_to(ctx: &mut PanelContext, objects: &[Entity], parent: Option<Entity>) {
    let objects = objects.iter().copied();
    let objects: Vec<_> = objects.filter(|object| Some(*object) != parent).collect();
    if !objects.is_empty() {
        ctx.commands.act(&MoveObjects {
            objects,
            parent,
            ..MoveObjects::default()
        });
    }
}

/// Shows or hides objects.
///
/// # Arguments
///
/// * `ctx` - What the panel can read and change.
/// * `objects` - The objects.
/// * `is_visible` - Whether they are shown.
fn show(ctx: &mut PanelContext, objects: &[Entity], is_visible: bool) {
    ctx.commands.act(&ShowObjects {
        objects: objects.to_vec(),
        is_visible: Some(is_visible),
    });
}

enum Choice {
    AddChild,
    Rename,
    Duplicate,
    Group,
    Align(Axis),
    Hide(bool),
    Activate(bool),
    MoveToRoot,
    Delete,
}

/// What is in the menu of a row. Returns what the user chooses.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `world` - The scene.
/// * `entities` - The objects that it is about.
fn menu(ui: &mut Ui, world: WorldView, entities: &[Entity]) -> Option<Choice> {
    let mut choice = None;
    let mut entry = |ui: &mut Ui, entry: Entry, value| {
        if entry.show(ui).clicked() {
            choice = Some(value);
        }
    };
    let add = Entry::new(tr("New child object")).icon(Icon::Add);
    entry(ui, add, Choice::AddChild);
    entry(ui, Entry::new(tr("Rename")).shortcut("F2"), Choice::Rename);
    let duplicate = Entry::new(tr("Duplicate")).icon(Icon::Duplicate);
    let duplicate = duplicate.shortcut(keys(ui, &actions::DUPLICATE));
    entry(ui, duplicate, Choice::Duplicate);
    let group = Entry::new(tr("Make a group")).icon(Icon::Group);
    let group = group.shortcut(keys(ui, &actions::GROUP));
    entry(ui, group, Choice::Group);
    if entities.len() > 1 {
        Entry::separator(ui);
        for axis in Axis::ALL {
            entry(ui, Entry::new(tr(axis.label())), Choice::Align(axis));
        }
    }
    Entry::separator(ui);
    let hides = is_any_visible(world, entities);
    let (label, icon) = match hides {
        true => (tr("Hide"), Icon::Hidden),
        false => (tr("Show"), Icon::Visible),
    };
    entry(
        ui,
        Entry::new(label).icon(icon).shortcut("H"),
        Choice::Hide(hides),
    );
    let is_active = is_any_active(world, entities);
    let label = if is_active {
        tr("Disable")
    } else {
        tr("Enable")
    };
    entry(ui, Entry::new(label), Choice::Activate(!is_active));
    Entry::separator(ui);
    let has_parent = entities.iter().any(|it| parent_of(world, *it).is_some());
    let to_root = Entry::new(tr("Move to the root")).enabled(has_parent);
    entry(ui, to_root, Choice::MoveToRoot);
    Entry::separator(ui);
    let delete = Entry::new(tr("Delete")).icon(Icon::Delete);
    entry(ui, delete.shortcut(tr("Del")), Choice::Delete);
    choice
}

/// A shortcut, as its keys are called on this system.
///
/// # Arguments
///
/// * `ui` - Any part of the window.
/// * `shortcut` - The shortcut.
fn keys(ui: &Ui, shortcut: &KeyboardShortcut) -> String {
    shortcut_text(ui, shortcut)
}

/// Entities are shown as they are in the file, then those that were never saved. The order
/// is the same once the scene is opened again.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `entity` - The object.
fn rank(world: WorldView, entity: Entity) -> (u32, u32) {
    let number = world.get::<SceneNumber>(entity).map(|number| number.0);
    (number.unwrap_or(u32::MAX), entity.index())
}

/// The same wherever the entity is in the tree.
///
/// # Arguments
///
/// * `entity` - The object.
fn row_id(entity: Entity) -> Id {
    Id::unique(("hierarchy", entity))
}

/// Whether something was dragged over a row in the last frame. The row is drawn before this
/// frame knows it.
///
/// # Arguments
///
/// * `ui` - Any part of the window.
/// * `row` - The id of the row.
fn is_target(ui: &Ui, row: Id) -> bool {
    let id = row.with("target");
    ui.data(|data| data.get_temp(id)).unwrap_or(false)
}

/// Keeps whether something is dragged over a row, for the next frame.
///
/// # Arguments
///
/// * `ui` - Any part of the window.
/// * `row` - The id of the row.
/// * `is_target` - Whether something is dragged over it.
fn remember_target(ui: &Ui, row: Id, is_target: bool) {
    let id = row.with("target");
    ui.data_mut(|data| data.insert_temp(id, is_target));
}

/// Opens the tree down to an entity.
///
/// # Arguments
///
/// * `ui` - Any part of the window.
/// * `world` - The scene.
/// * `entity` - The object.
fn open_parents(ui: &Ui, world: WorldView, entity: Entity) {
    for parent in ancestors(world, entity) {
        let mut state = CollapsingState::load_with_default_open(ui.ctx(), row_id(parent), true);
        state.set_open(true);
        state.store(ui.ctx());
    }
}

/// The name of an object, or its number if it has none.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `entity` - The object.
pub fn name(world: WorldView, entity: Entity) -> String {
    let name = world.get::<Name>(entity).map(|name| name.0.clone());
    let name = name.filter(|name| !name.is_empty());
    name.unwrap_or_else(|| format!("{} {entity:?}", tr("Object")))
}
