//! The menus of the operations.

use crate::keys;
use crate::operations::{Choice, choices};
use edit_mesh_types::Domain;
use editor_api::WorldView;
use editor_api::egui::{Id, KeyboardShortcut, Ui};
use editor_api::ui_kit::{Entry, Icon, menu_at_pointer, tr};
use engine_api::Extensions;
use modeling_editor_types::{MenuAction, MenuActions, OperationMenu, WorkOn};
use scene_editor_types::ToolKey;

/// A line of a menu.
#[derive(Clone)]
pub enum Line {
    Operation(Box<Choice>),
    Action(MenuAction),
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

    /// What the user reads, in English.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Operation(choice) => choice.entry.label,
            Self::Action(action) => action.label,
        }
    }

    /// Its icon, if it has one.
    pub fn icon(&self) -> Option<Icon> {
        match self {
            Self::Operation(choice) => choice.entry.icon,
            Self::Action(action) => action.icon,
        }
    }

    /// The keys that do the same.
    pub fn shortcuts(&self) -> &[KeyboardShortcut] {
        match self {
            Self::Operation(choice) => &choice.entry.shortcuts,
            Self::Action(action) => &action.shortcuts,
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

    /// The menu that shows it. `None` for one that only has a shortcut, or that the panel of the tools has already.
    fn shown_in(&self) -> Option<&'static OperationMenu> {
        match self {
            Self::Operation(choice) if choice.entry.tool.is_some() => None,
            _ => self.menu(),
        }
    }

    /// The menu that has it. `None` for one that only has a shortcut.
    fn menu(&self) -> Option<&'static OperationMenu> {
        match self {
            Self::Operation(choice) => choice.entry.menu,
            Self::Action(action) => Some(action.menu),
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
    for menu in lines.iter().filter_map(Line::shown_in) {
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

/// Shows the lines of a menu, then the menus that are in it, and returns the one that the user clicks.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `lines` - The lines of every menu.
/// * `menu` - The id of the menu.
pub fn entries(ui: &mut Ui, lines: &[Line], menu: &str) -> Option<Line> {
    let mut chosen = None;
    let is_inside = |line: &&Line| line.shown_in().is_some_and(|it| it.id == menu);
    for line in lines.iter().filter(is_inside) {
        let shortcut = keys::name(ui, line.shortcuts());
        let mut entry = Entry::new(tr(line.label())).shortcut(shortcut);
        if let Some(icon) = line.icon() {
            entry = entry.icon(icon);
        }
        if entry.show(ui).clicked() {
            chosen = Some(line.clone());
        }
    }
    let mut menus = menus_of(lines);
    menus.retain(|it| it.inside.is_some_and(|above| above.id == menu));
    if !menus.is_empty() && lines.iter().any(|line| is_inside(&line)) {
        Entry::separator(ui);
    }
    for below in menus {
        let shortcut = keys::name(ui, below.shortcuts);
        Entry::new(tr(below.label))
            .shortcut(shortcut)
            .show_menu(ui, |ui| {
                chosen = entries(ui, lines, below.id).or(chosen.take());
            });
    }
    chosen
}
