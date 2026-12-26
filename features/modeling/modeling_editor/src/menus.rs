//! The menus of the operations.

use crate::keys;
use crate::operations::Choice;
use edit_mesh_types::Domain;
use editor_api::egui::{Align, Id, KeyboardShortcut, Layout, Rect, Response, Ui, UiBuilder, vec2};
use editor_api::ui_kit::{Button, Entry, Icon, menu, menu_at_pointer, size, tr};
use engine_api::Extensions;
use modeling_editor_types::{MenuAction, MenuActions, OperationMenu, WorkOn, menus};
use scene_editor_types::{ToolContext, ViewBar};

/// Buttons over the image, below those of the view. They go to the next line when the view is
/// narrow.
///
/// # Arguments
///
/// * `ui` - The one of the view.
/// * `ctx` - Where the image is.
pub fn bar(ui: &mut Ui, ctx: &mut ToolContext) -> Ui {
    let view = ctx.view.rect;
    let above = ctx.session.get_or_default::<ViewBar>().height;
    let space = vec2(view.width() - 20.0 - ViewBar::AXES, size::FIELD);
    let place = Rect::from_min_size(view.min + vec2(10.0, above), space);
    let layout = Layout::left_to_right(Align::Center).with_main_wrap(true);
    let mut bar = ui.new_child(UiBuilder::new().max_rect(place).layout(layout));
    bar.spacing_mut().item_spacing = vec2(4.0, 4.0);
    bar
}

/// A button of the bar.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `label` - What it says, in English.
pub fn button(ui: &mut Ui, label: &str) -> Response {
    Button::new(tr(label)).show(ui)
}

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

    /// The menu that has it. `None` for one that only has a shortcut.
    fn menu(&self) -> Option<&'static OperationMenu> {
        match self {
            Self::Operation(choice) => choice.entry.menu,
            Self::Action(action) => Some(action.menu),
        }
    }
}

/// The menus of these lines, in order.
///
/// # Arguments
///
/// * `lines` - The lines.
fn menus_of(lines: &[Line]) -> Vec<&'static OperationMenu> {
    let mut menus: Vec<&'static OperationMenu> = Vec::new();
    for menu in lines.iter().filter_map(Line::menu) {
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
    let of_menus = menus_of(lines).into_iter().flat_map(|menu| menu.shortcuts);
    let of_lines = lines.iter().flat_map(Line::shortcuts);
    of_menus.chain(of_lines).copied()
}

/// A button for each menu of some lines. Returns the line that the user clicks.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `lines` - The lines.
pub fn buttons(ui: &mut Ui, lines: &[Line]) -> Option<Line> {
    let mut chosen = None;
    let menus = menus_of(lines).into_iter();
    for shown in menus.filter(|menu| menu.inside.is_none()) {
        menu(&button(ui, shown.label), |ui| {
            chosen = entries(ui, lines, shown.id).or(chosen.take());
        });
    }
    chosen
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
    let is_inside = |line: &&Line| line.menu().is_some_and(|it| it.id == menu);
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
    let menus = menus_of(lines).into_iter();
    let is_below = |it: &&OperationMenu| it.inside.is_some_and(|above| above.id == menu);
    for below in menus.filter(is_below) {
        Entry::new(tr(below.label)).show_menu(ui, |ui| {
            chosen = entries(ui, lines, below.id).or(chosen.take());
        });
    }
    chosen
}

/// The menu of the right button of the mouse, for what the user selects.
///
/// # Arguments
///
/// * `selects` - The kind of the elements that they select.
pub fn context_menu_id(selects: Domain) -> &'static str {
    match selects {
        Domain::Vertex => menus::VERTEX.id,
        Domain::Edge => menus::EDGE.id,
        Domain::Face | Domain::Corner => menus::FACE.id,
    }
}
