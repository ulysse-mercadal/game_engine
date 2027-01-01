//! The menus of the operations.

use crate::held_tool::Tool;
use crate::keys;
use crate::menu_layout::{Part, all_parts, icon_of, parts_of};
use crate::object_entries::ObjectLine;
use crate::operations::{Choice, choices};
use edit_mesh_types::Domain;
use editor_api::WorldView;
use editor_api::egui::{Id, KeyboardShortcut, Ui};
use editor_api::ui_kit::{Entry, Icon, menu_at_pointer, modifiers_text, tr};
use engine_api::Extensions;
use modeling_editor_types::{MenuAction, MenuActions, OperationMenu, WorkOn};
use scene_editor_types::ToolKey;

/// A line of a menu.
#[derive(Clone)]
pub enum Line {
    Operation(Box<Choice>),
    Action(MenuAction),
    Object(ObjectLine),
    /// The view reads the keys of tools by itself.
    Tool(Box<Tool>),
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

    /// The tools that the user can hold.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene, which has the operations.
    /// * `extensions` - What the plugins bring to the editor.
    /// * `work_on` - What the user changes.
    pub fn of_tools(world: WorldView, extensions: &Extensions, work_on: WorkOn) -> Vec<Self> {
        let tools = Tool::all(world, extensions, work_on).into_iter();
        tools.map(|tool| Self::Tool(Box::new(tool))).collect()
    }

    /// What the user reads, in English.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Operation(choice) => choice.entry.label,
            Self::Action(action) => action.label,
            Self::Object(line) => line.entry.label,
            Self::Tool(tool) => tool.look.label,
        }
    }

    /// Its icon, if it has one.
    pub fn icon(&self) -> Option<Icon> {
        let own = match self {
            Self::Operation(choice) => {
                let tool = choice.entry.tool.as_ref();
                choice.entry.icon.or(tool.map(|tool| tool.icon))
            }
            Self::Action(action) => action.icon,
            Self::Object(line) => Some(line.entry.icon),
            Self::Tool(tool) => Some(tool.look.icon),
        };
        own.or_else(|| icon_of(self.label(), self.menu()))
    }

    /// The keys that do the same.
    pub fn shortcuts(&self) -> &[KeyboardShortcut] {
        match self {
            Self::Operation(choice) => &choice.entry.shortcuts,
            Self::Action(action) => &action.shortcuts,
            Self::Object(line) => line.entry.shortcuts,
            Self::Tool(_) => &[],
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
            Self::Object(line) => line.entry.menu,
            Self::Tool(_) => None,
        }
    }

    /// Where it is in its menu.
    fn order(&self) -> i32 {
        match self {
            Self::Operation(choice) => choice.entry.order,
            Self::Action(action) => action.order,
            Self::Object(line) => line.entry.order,
            Self::Tool(_) => 0,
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
    show(ui, lines, &content(lines, menu))
}

/// What a menu shows.
///
/// # Arguments
///
/// * `lines` - The lines of every menu.
/// * `menu` - The id of the menu.
fn content<'a>(lines: &'a [Line], menu: &str) -> Vec<Item<'a>> {
    let mut items = items(lines, parts_of(menu));
    let others = others(lines, menu);
    if !items.is_empty() && !others.is_empty() {
        items.push(Item::Separator);
    }
    items.extend(others);
    items
}

/// A menu that is in another one, or its line if it only has one. `None` if other menus show all that it has.
///
/// # Arguments
///
/// * `lines` - The lines of every menu.
/// * `menu` - The menu.
/// * `icon` - Its icon.
fn inside<'a>(
    lines: &'a [Line],
    menu: &'static OperationMenu,
    icon: Option<Icon>,
) -> Option<Item<'a>> {
    match content(lines, menu.id)[..] {
        [] => None,
        [Item::Line(line)] => Some(Item::Line(line)),
        _ => Some(Item::Menu(menu, icon)),
    }
}

/// Shows some lines and menus. Returns the line that the user clicks.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `lines` - The lines of every menu.
/// * `parts` - What to show.
pub fn entries_of(ui: &mut Ui, lines: &[Line], parts: &'static [Part]) -> Option<Line> {
    show(ui, lines, &items(lines, parts))
}

/// What a menu shows.
enum Item<'a> {
    Line(&'a Line),
    /// Some lines that only this menu puts together.
    List(&'static str, Icon, Vec<Self>),
    Menu(&'static OperationMenu, Option<Icon>),
    Separator,
}

/// What the parts of a menu are, without those that do not exist now.
///
/// # Arguments
///
/// * `lines` - The lines of every menu.
/// * `parts` - The parts.
fn items<'a>(lines: &'a [Line], parts: &'static [Part]) -> Vec<Item<'a>> {
    let menus = menus_of(lines);
    let line = |is_it: &dyn Fn(&Line) -> bool| lines.iter().find(|line| is_it(line));
    let named = |label: &str, line: &Line| line.label() == label && !matches!(line, Line::Tool(_));
    let mut items = Vec::new();
    for part in parts {
        let item = match part {
            Part::Line(label) => {
                let in_menu = line(&|it| named(label, it) && it.menu().is_some());
                in_menu.or(line(&|it| named(label, it))).map(Item::Line)
            }
            Part::In(menu, label) => {
                line(&|it| named(label, it) && it.menu().is_some_and(|it| it.id == *menu))
                    .map(Item::Line)
            }
            Part::Tool(id) => {
                line(&|it| matches!(it, Line::Tool(tool) if tool.look.id == *id)).map(Item::Line)
            }
            Part::Menu(id, icon) => {
                let mut menus = menus.iter();
                let menu = menus.find(|menu| menu.id == *id);
                menu.and_then(|menu| inside(lines, menu, Some(*icon)))
            }
            Part::List(label, icon, parts) => {
                let inside = self::items(lines, parts);
                match inside[..] {
                    [] => None,
                    [Item::Line(line)] => Some(Item::Line(line)),
                    _ => Some(Item::List(label, *icon, inside)),
                }
            }
            Part::Separator => {
                let is_useful = !matches!(items.last(), None | Some(Item::Separator));
                is_useful.then_some(Item::Separator)
            }
        };
        items.extend(item);
    }
    if matches!(items.last(), Some(Item::Separator)) {
        items.pop();
    }
    items
}

/// What a menu has that is in no layout, from the smallest number, with a line between the tens.
///
/// # Arguments
///
/// * `lines` - The lines of every menu.
/// * `menu` - The id of the menu.
fn others<'a>(lines: &'a [Line], menu: &str) -> Vec<Item<'a>> {
    const GROUP: i32 = 10;
    let known: Vec<_> = all_parts().collect();
    let is_there = |it: Option<&OperationMenu>| it.is_some_and(|it| it.id == menu);
    let is_known = |line: &Line| {
        known.iter().any(|part| match part {
            Part::Line(label) => *label == line.label(),
            Part::In(menu, label) => {
                *label == line.label() && line.menu().is_some_and(|it| it.id == *menu)
            }
            _ => false,
        })
    };
    let is_known_menu = |menu: &OperationMenu| {
        let mut known = known.iter();
        known.any(|part| matches!(part, Part::Menu(id, _) if *id == menu.id))
    };
    let own = lines.iter();
    let own = own.filter(|line| is_there(line.menu()) && !is_known(line));
    let own = own.map(|line| (line.order(), Item::Line(line)));
    let below = menus_of(lines).into_iter();
    let below = below.filter(|below| is_there(below.inside) && !is_known_menu(below));
    let below = below.filter_map(|below| Some((below.order, inside(lines, below, None)?)));
    let mut all: Vec<_> = own.chain(below).collect();
    all.sort_by_key(|(order, _)| *order);
    let mut items = Vec::new();
    let mut group = all.first().map(|(order, _)| order / GROUP);
    for (order, item) in all {
        if group.replace(order / GROUP) != Some(order / GROUP) {
            items.push(Item::Separator);
        }
        items.push(item);
    }
    items
}

/// Draws what a menu shows. Returns the line that the user clicks.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `lines` - The lines of every menu.
/// * `items` - What to show.
fn show(ui: &mut Ui, lines: &[Line], items: &[Item]) -> Option<Line> {
    let mut chosen = None;
    for item in items {
        match item {
            Item::Separator => Entry::separator(ui),
            Item::Line(line) => {
                if line_entry(ui, line, lines).show(ui).clicked() {
                    chosen = Some((*line).clone());
                }
            }
            Item::List(label, icon, items) => {
                Entry::new(tr(label)).icon(*icon).show_menu(ui, |ui| {
                    chosen = show(ui, lines, items).or(chosen.take());
                });
            }
            Item::Menu(menu, icon) => {
                let entry = Entry::new(tr(menu.label)).shortcut(keys::name(ui, menu.shortcuts));
                let entry = match icon {
                    Some(icon) => entry.icon(*icon),
                    None => entry,
                };
                entry.show_menu(ui, |ui| {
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
/// * `lines` - The lines of every menu. The keys of another one that does the same are written beside this one.
fn line_entry<'a>(ui: &Ui, line: &Line, lines: &[Line]) -> Entry<'a> {
    let entry = Entry::new(tr(line.label())).shortcut(keys_beside(ui, line, lines));
    let entry = match line.icon() {
        Some(icon) => entry.icon(icon),
        None => entry,
    };
    match line {
        Line::Object(line) => {
            let entry = entry.enabled(line.is_enabled);
            match line.is_on {
                Some(is_on) => entry.toggle(is_on),
                None => entry,
            }
        }
        Line::Action(action) => entry.checked(action.is_on),
        _ => entry,
    }
}

/// The keys that do the same as a line, or the click that does it on what is under the mouse.
///
/// # Arguments
///
/// * `ui` - The menu.
/// * `line` - The line.
/// * `lines` - The lines of every menu.
fn keys_beside(ui: &Ui, line: &Line, lines: &[Line]) -> String {
    let choice = match line {
        Line::Tool(tool) => return keys::name(ui, tool.shown_shortcuts()),
        Line::Operation(choice) => choice,
        Line::Object(line) => return line.entry.keys_text(ui),
        Line::Action(_) => return keys::name(ui, line.shortcuts()),
    };
    let own = &choice.entry.shortcuts;
    if !own.is_empty() {
        return keys::name(ui, own);
    }
    let others = lines.iter().filter_map(|line| match line {
        Line::Operation(other) if other.look.id() == choice.look.id() => Some(&other.entry),
        _ => None,
    });
    let mut same = others.filter(|other| other.label == choice.entry.label);
    if let Some(other) = same.find(|other| !other.shortcuts.is_empty()) {
        return keys::name(ui, &other.shortcuts);
    }
    choice.entry.shown_click.map_or(String::new(), |modifiers| {
        format!("{} {}", modifiers_text(ui, modifiers), tr("Click"))
    })
}
