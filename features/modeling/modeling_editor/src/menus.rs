//! The menus of the operations.

use crate::keys;
use crate::object_entries::{OBJECT_ENTRIES, ObjectEntry};
use crate::operations::{Choice, choices};
use edit_mesh_types::Domain;
use editor_api::WorldView;
use editor_api::egui::{Id, KeyboardShortcut, Ui};
use editor_api::ui_kit::{Entry, Icon, menu_at_pointer, tr};
use engine_api::Extensions;
use modeling_editor_types::{MenuAction, MenuActions, OperationMenu, RightClick, WorkOn};
use scene_editor_types::ToolKey;

/// A line of a menu.
#[derive(Clone)]
pub enum Line {
    Operation(Box<Choice>),
    Action(MenuAction),
    Object(&'static ObjectEntry),
}

impl Line {
    /// The lines of an operation or of an action, for what the user changes now.
    ///
    /// # Arguments
    ///
    /// * `choices` - The operations.
    /// * `extensions` - What the plugins bring to the editor.
    /// * `work_on` - What the user changes.
    pub fn all(choices: Vec<Choice>, extensions: &Extensions, work_on: WorkOn) -> Vec<Self> {
        let actions = extensions.get::<MenuActions>();
        let actions = actions.filter_map(|action| action.call(MenuAction::clone));
        let actions = actions.filter(|it| it.work_on.is_none_or(|only| only == work_on));
        let choices = choices.into_iter().map(Box::new).map(Self::Operation);
        choices.chain(actions.map(Self::Action)).collect()
    }

    /// The lines for the objects.
    ///
    /// # Arguments
    ///
    /// * `extensions` - What the plugins bring to the editor.
    pub fn of_objects(extensions: &Extensions) -> Vec<Self> {
        let own = OBJECT_ENTRIES.iter().map(Self::Object);
        let added = Self::all(Vec::new(), extensions, WorkOn::Objects);
        own.chain(added).collect()
    }

    /// The lines for a mesh, while the user selects these elements.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene, which has the operations.
    /// * `extensions` - What the plugins bring to the editor.
    /// * `selects` - The kind of the elements.
    pub fn of_mesh(world: WorldView, extensions: &Extensions, selects: Domain) -> Vec<Self> {
        let mut choices = choices(world, extensions);
        choices.retain(|choice| choice.is_for(selects));
        Self::all(choices, extensions, WorkOn::Mesh)
    }

    /// What the user reads, in English.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Operation(choice) => choice.entry.label,
            Self::Action(action) => action.label,
            Self::Object(entry) => entry.label,
        }
    }

    /// Its icon, if it has one.
    pub fn icon(&self) -> Option<Icon> {
        match self {
            Self::Operation(choice) => {
                let tool = choice.entry.tool.as_ref();
                choice.entry.icon.or(tool.map(|tool| tool.icon))
            }
            Self::Action(action) => action.icon,
            Self::Object(entry) => Some(entry.icon),
        }
    }

    /// The keys that do the same.
    pub fn shortcuts(&self) -> &[KeyboardShortcut] {
        match self {
            Self::Operation(choice) => &choice.entry.shortcuts,
            Self::Action(action) => &action.shortcuts,
            Self::Object(entry) => entry.shortcuts,
        }
    }

    /// Whether it is in a menu, or in one that is inside of it.
    ///
    /// # Arguments
    ///
    /// * `menu` - The menu.
    pub fn is_in(&self, menu: &OperationMenu) -> bool {
        let mut above = std::iter::successors(self.menu(), |menu| menu.inside);
        above.any(|above| above.id == menu.id)
    }

    /// The menu that has it. `None` for one that only has a shortcut.
    pub fn menu(&self) -> Option<&'static OperationMenu> {
        match self {
            Self::Operation(choice) => choice.entry.menu,
            Self::Action(action) => action.menu,
            Self::Object(entry) => entry.menu,
        }
    }

    /// Where it is in its menu.
    fn order(&self) -> i32 {
        match self {
            Self::Operation(choice) => choice.entry.order,
            Self::Action(action) => action.order,
            Self::Object(entry) => entry.order,
        }
    }

    /// Where it is in the menu of the right button of the mouse, if it is there.
    fn right_click(&self) -> Option<RightClick> {
        match self {
            Self::Operation(choice) => choice.entry.right_click,
            Self::Action(action) => action.right_click,
            Self::Object(entry) => entry.right_click,
        }
    }
}

/// The menus that show these lines, in order.
///
/// # Arguments
///
/// * `lines` - The lines.
pub fn menus_of(lines: &[Line]) -> Vec<&'static OperationMenu> {
    let mut menus: Vec<&'static OperationMenu> = Vec::new();
    let shown = lines.iter().filter_map(Line::menu);
    for menu in shown.flat_map(|menu| std::iter::successors(Some(menu), |menu| menu.inside)) {
        if !menus.iter().any(|known| known.id == menu.id) {
            menus.push(menu);
        }
    }
    menus.sort_by_key(|menu| menu.order);
    menus
}

/// Opens the menus whose keys are pressed, under the mouse. Returns the line that the user clicks.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `lines` - The lines of the menus.
/// * `is_over` - Whether the mouse is over the view, and the keys are for it.
pub fn menus_at_pointer(ui: &Ui, lines: &[Line], is_over: bool) -> Option<Line> {
    let mut chosen = None;
    for menu in menus_of(lines) {
        let opens = is_over && keys::is_pressed(ui, menu.shortcuts);
        let id = Id::unique(("modeling menu", menu.id));
        menu_at_pointer(ui, id, opens, |ui| {
            chosen = entries(ui, lines, menu.id).or(chosen.take());
        });
    }
    chosen
}

/// The keys of the lines and of their menus. The view keeps them while the mouse is over it, so that
/// they do nothing else in the editor.
///
/// # Arguments
///
/// * `lines` - The lines.
pub fn shortcuts(lines: &[Line]) -> impl Iterator<Item = KeyboardShortcut> {
    keys_of(lines).map(|key| key.shortcut)
}

/// The same keys, with what each one does.
///
/// # Arguments
///
/// * `lines` - The lines.
pub fn keys_of(lines: &[Line]) -> impl Iterator<Item = ToolKey> {
    let of_menus = menus_of(lines).into_iter();
    let of_menus = of_menus.map(|menu| (menu.shortcuts, menu.label));
    let of_lines = lines.iter().map(|line| (line.shortcuts(), line.label()));
    of_menus.chain(of_lines).flat_map(|(shortcuts, label)| {
        let shortcuts = shortcuts.iter();
        shortcuts.map(move |it| ToolKey {
            shortcut: *it,
            label,
        })
    })
}

/// Shows the lines of a menu and the menus that are in it. Returns the line that the user clicks.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `lines` - The lines of every menu.
/// * `menu` - The id of the menu.
pub fn entries(ui: &mut Ui, lines: &[Line], menu: &str) -> Option<Line> {
    let is_there = |it: Option<&OperationMenu>| it.is_some_and(|it| it.id == menu);
    let own = lines.iter().filter(|line| is_there(line.menu()));
    let own = own.map(|line| (line.order(), Item::Line(line)));
    let below = menus_of(lines).into_iter();
    let below = below.filter(|below| is_there(below.inside));
    let below = below.map(|below| (below.order, Item::Menu(below)));
    items(ui, lines, own.chain(below).collect())
}

/// Shows what the user most often does to the selection. Returns the line that they click.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `lines` - The lines of every menu.
/// * `selects` - The kind of the elements that they select. `None` for objects.
pub fn right_click_entries(ui: &mut Ui, lines: &[Line], selects: Option<Domain>) -> Option<Line> {
    let place = |place: Option<RightClick>| place.filter(|place| place.is_for(selects));
    let own = lines.iter().filter_map(|line| {
        let place = place(line.right_click())?;
        Some((place.order, Item::Line(line)))
    });
    let menus = menus_of(lines).into_iter().filter_map(|menu| {
        let place = place(menu.right_click)?;
        Some((place.order, Item::Menu(menu)))
    });
    items(ui, lines, own.chain(menus).collect())
}

/// What a menu shows.
enum Item<'a> {
    Line(&'a Line),
    Menu(&'static OperationMenu),
}

/// Shows lines and menus from the smallest number, with a line between the tens. Returns the line that the user
/// clicks.
///
/// # Arguments
///
/// * `ui` - Where to draw them.
/// * `lines` - The lines of every menu.
/// * `items` - What to show, with the numbers.
fn items(ui: &mut Ui, lines: &[Line], mut items: Vec<(i32, Item)>) -> Option<Line> {
    const GROUP: i32 = 10;
    items.sort_by_key(|(order, _)| *order);
    let mut chosen = None;
    let mut group = items.first().map(|(order, _)| order / GROUP);
    for (order, item) in items {
        if group.replace(order / GROUP) != Some(order / GROUP) {
            Entry::separator(ui);
        }
        match item {
            Item::Line(line) => {
                if line_entry(ui, line).show(ui).clicked() {
                    chosen = Some(line.clone());
                }
            }
            Item::Menu(menu) => {
                let shown = Entry::new(tr(menu.label)).shortcut(keys::name(ui, menu.shortcuts));
                shown.show_menu(ui, |ui| {
                    chosen = entries(ui, lines, menu.id).or(chosen.take());
                });
            }
        }
    }
    chosen
}

/// How a line looks in a menu.
///
/// # Arguments
///
/// * `ui` - The menu.
/// * `line` - The line.
fn line_entry<'a>(ui: &Ui, line: &Line) -> Entry<'a> {
    let entry = Entry::new(tr(line.label())).shortcut(keys::name(ui, line.shortcuts()));
    match line.icon() {
        Some(icon) => entry.icon(icon),
        None => entry,
    }
}
