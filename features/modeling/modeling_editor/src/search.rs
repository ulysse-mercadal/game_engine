//! The window that finds by its name anything that the user can do now.

use crate::add_mesh::Adding;
use crate::held_tool::{Tool, take};
use crate::keys::{self, is_pressed};
use crate::menus::Line;
use editor_api::egui::{Id, Key, KeyboardShortcut, Modifiers, Popup, Shape, Ui};
use editor_api::ui_kit::{Entry, Theme, search, size, tr, window_in_center};
use engine_api::ecs::{Entity, Resource};
use modeling_editor_types::menus::ADD;
use modeling_editor_types::{HeldTool, WorkOn};
use scene_editor_types::ToolContext;

/// Opens the window.
pub const SEARCH: KeyboardShortcut = KeyboardShortcut::new(Modifiers::NONE, Key::F3);
/// The most lines that are shown.
const MOST: usize = 10;

/// What the user looks for. It is in the session.
#[derive(Resource, Default)]
#[resource(id = "modeling_editor.search")]
struct Search {
    wanted: String,
    /// The line that Enter chooses, from the first one.
    line: usize,
}

/// Something that the user can find.
enum Found {
    /// A line of a menu, with this menu if another one has a line with the same name.
    Line {
        line: Line,
        menu: Option<&'static str>,
    },
    /// A mesh to add.
    Shape(Line),
    Tool(Tool),
}

/// The id of the window.
pub fn search_window() -> Id {
    Id::unique("modeling search")
}

/// Shows the window once its key is pressed, or once something else opened it. Returns the line of a menu that the
/// user chooses. A tool or a mesh is given to them at once.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the window can read and change.
/// * `lines` - The lines of the menus.
/// * `edited` - The object whose mesh the user changes, if they do.
/// * `is_over` - Whether the mouse is over the view, and the keys are for it.
pub fn show_search(
    ui: &Ui,
    ctx: &mut ToolContext,
    lines: &[Line],
    edited: Option<Entity>,
    is_over: bool,
) -> Option<Line> {
    if is_over {
        ctx.commands.hold_shortcut(SEARCH);
    }
    let opens = is_over && is_pressed(ui, &[SEARCH]);
    let is_open = opens || Popup::is_id_open(ui.ctx(), search_window());
    if !is_open {
        ctx.session.remove::<Search>();
        return None;
    }
    let is_new = ctx.session.get::<Search>().is_none();
    let mut state = ctx.session.remove::<Search>().unwrap_or_default();
    let adding = Adding {
        world: ctx.world,
        extensions: ctx.extensions,
        edited,
    };
    let work_on = match edited {
        Some(_) => WorkOn::Mesh,
        None => WorkOn::Objects,
    };
    let tools = Tool::all(ctx.world, ctx.extensions, work_on);
    let shapes = adding.lines();
    let mut chosen = None;
    window_in_center(ui, search_window(), opens, |ui| {
        let all = everything(lines, shapes, tools);
        chosen = state.ui(ui, all, is_new);
    });
    ctx.session.insert(state);
    match chosen? {
        Found::Line { line, .. } => return Some(line),
        Found::Shape(line) => {
            let request = adding.add(line);
            request.into_iter().for_each(|it| ctx.commands.request(it));
        }
        Found::Tool(tool) => take(
            ctx.world,
            ctx.extensions,
            ctx.session,
            &tool,
            HeldTool::default(),
        ),
    }
    None
}

/// Everything that can be found, without the tools that a line of a menu already does. The lines of the menu [`ADD`]
/// are those of the shapes.
///
/// # Arguments
///
/// * `lines` - The lines of the menus.
/// * `shapes` - The meshes to add.
/// * `tools` - The tools.
fn everything(lines: &[Line], shapes: Vec<Line>, tools: Vec<Tool>) -> Vec<Found> {
    let is_done = |tool: &Tool| {
        let mut labels = lines.iter().map(|line| tr(line.label()));
        labels.any(|label| label == tr(tool.look.label))
    };
    let tools = tools.into_iter().filter(|tool| !is_done(tool));
    let is_shape = |it: &Found| matches!(it, Found::Line { line, .. } if line.is_in(&ADD));
    let lines = lines_to_find(lines).into_iter();
    let lines = lines.filter(|it| !is_shape(it));
    let all = lines.chain(shapes.into_iter().map(Found::Shape));
    all.chain(tools.map(Found::Tool)).collect()
}

/// The lines of the menus. One that is in no menu is only there for its keys: it is left out if another line has its
/// name.
///
/// # Arguments
///
/// * `lines` - The lines.
fn lines_to_find(lines: &[Line]) -> Vec<Found> {
    let has_same_name = |a: &Line, b: &Line| tr(a.label()) == tr(b.label());
    let is_kept = |(index, line): &(usize, &Line)| {
        let mut others = lines.iter().enumerate();
        let is_better = |it: &Line, place: usize| it.menu().is_some() || place < *index;
        line.menu().is_some()
            || !others.any(|(place, it)| has_same_name(it, line) && is_better(it, place))
    };
    let kept = lines.iter().enumerate().filter(is_kept);
    let kept: Vec<_> = kept.map(|(_, line)| line).collect();
    let found = kept.iter().map(|line| {
        let same = kept.iter().filter(|it| has_same_name(it, line)).count();
        Found::Line {
            line: (*line).clone(),
            menu: line.menu().filter(|_| same > 1).map(|menu| menu.label),
        }
    });
    found.collect()
}

impl Search {
    /// Shows the field and what is found. Returns what the user chooses.
    ///
    /// # Arguments
    ///
    /// * `ui` - The window.
    /// * `all` - Everything that can be found.
    /// * `is_new` - Whether the window just opened, to write in the field at once.
    fn ui(&mut self, ui: &mut Ui, all: Vec<Found>, is_new: bool) -> Option<Found> {
        const WIDTH: f32 = 380.0;
        const GAP: f32 = 6.0;
        ui.set_width(WIDTH);
        ui.set_height(size::SEARCH + GAP + MOST as f32 * size::MENU_ENTRY);
        ui.spacing_mut().item_spacing.y = 0.0;
        let pressed = |ui: &mut Ui, key| ui.input_mut(|it| it.consume_key(Modifiers::NONE, key));
        let [up, down] = [Key::ArrowUp, Key::ArrowDown].map(|key| pressed(ui, key));
        let accepts = ui.input(|input| input.key_pressed(Key::Enter));
        let field = search(
            ui,
            tr("Search for a tool or an operation"),
            &mut self.wanted,
        );
        if is_new {
            field.request_focus();
        }
        ui.add_space(GAP);
        let mut found = matching(all, &self.wanted);
        found.truncate(MOST);
        let last = found.len().saturating_sub(1);
        self.line = match (up, down) {
            _ if field.changed() => 0,
            (true, _) => self.line.checked_sub(1).unwrap_or(last),
            (_, true) if self.line >= last => 0,
            (_, true) => self.line + 1,
            _ => self.line.min(last),
        };
        let mut chosen = accepts.then_some(self.line);
        for (index, found) in found.iter().enumerate() {
            let below = ui.painter().add(Shape::Noop);
            let name = found.name();
            let entry = found.entry(ui, &name).show(ui);
            if index == self.line {
                let radius = size::MENU_ENTRY / 2.0;
                let mark = Shape::rect_filled(entry.rect, radius, Theme::of(ui).hover);
                ui.painter().set(below, mark);
            }
            if entry.hovered() && ui.input(|input| input.pointer.is_moving()) {
                self.line = index;
            }
            if entry.clicked() {
                chosen = Some(index);
            }
        }
        let chosen = chosen.filter(|index| *index < found.len())?;
        ui.close();
        Some(found.swap_remove(chosen))
    }
}

impl Found {
    /// What the user reads, in English.
    fn label(&self) -> &'static str {
        match self {
            Self::Line { line, .. } | Self::Shape(line) => line.label(),
            Self::Tool(tool) => tool.look.label,
        }
    }

    /// What is written in the list, in the language of the user.
    fn name(&self) -> String {
        let label = tr(self.label());
        match self {
            Self::Line {
                menu: Some(menu), ..
            } => format!("{label} ({})", tr(menu)),
            _ => label.to_owned(),
        }
    }

    /// How it looks in the list.
    ///
    /// # Arguments
    ///
    /// * `ui` - The list.
    /// * `name` - Its [name](Self::name).
    fn entry<'a>(&self, ui: &Ui, name: &'a str) -> Entry<'a> {
        let (shortcuts, icon) = match self {
            Self::Line { line, .. } | Self::Shape(line) => (line.shortcuts(), line.icon()),
            Self::Tool(tool) => (&tool.look.shortcuts[..], Some(tool.look.icon)),
        };
        let entry = Entry::new(name).shortcut(keys::name(ui, shortcuts));
        match icon {
            Some(icon) => entry.icon(icon),
            None => entry,
        }
    }
}

/// What has every word that the user writes, those that start with them first.
///
/// # Arguments
///
/// * `all` - Everything that can be found.
/// * `wanted` - What the user writes.
fn matching(all: Vec<Found>, wanted: &str) -> Vec<Found> {
    let wanted = simple(wanted);
    let mut found: Vec<_> = all
        .into_iter()
        .filter_map(|it| Some((rank(&simple(tr(it.label())), &wanted)?, it)))
        .collect();
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().map(|(_, it)| it).collect()
}

/// How far a name is from what the user writes: 0 if it starts with it, 1 if one of its words does, and 2 if it is
/// elsewhere. `None` if a word is not there.
///
/// # Arguments
///
/// * `name` - The name, [without accents](simple).
/// * `wanted` - What the user writes, without them either.
fn rank(name: &str, wanted: &str) -> Option<u8> {
    let has_all = wanted.split_whitespace().all(|word| name.contains(word));
    let wanted = wanted.trim();
    has_all.then(|| match name {
        _ if name.starts_with(wanted) => 0,
        _ if name.split_whitespace().any(|word| word.starts_with(wanted)) => 1,
        _ => 2,
    })
}

/// A text in lowercase and without accents, which are long to write.
///
/// # Arguments
///
/// * `text` - The text.
fn simple(text: &str) -> String {
    let lowercase = text.to_lowercase();
    let letters = lowercase.chars().map(|letter| match letter {
        'à' | 'â' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'î' | 'ï' => 'i',
        'ô' | 'ö' => 'o',
        'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        _ => letter,
    });
    letters.collect()
}

#[cfg(test)]
mod tests {
    use super::{rank, simple};

    #[test]
    fn a_name_is_found_without_its_accents() {
        assert_eq!(simple("Découpe À ÇA"), "decoupe a ca");
        assert_eq!(rank("couper en deux", "coup"), Some(0));
        assert_eq!(rank("couper en deux", "deux"), Some(1));
        assert_eq!(rank("couper en deux", "deux coup"), Some(2));
        assert_eq!(rank("couper en deux", "trois"), None);
    }
}
