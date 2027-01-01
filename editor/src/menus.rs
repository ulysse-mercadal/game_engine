//! What is in the menus, however they are drawn.

use crate::Editor;
use crate::panels::ReadyAction;
use crate::scenes::Next;
use crate::workspaces::{NEXT, PREVIOUS};
use editor_api::egui::{Context, Event, InputState, Key, KeyboardShortcut, Modifiers, Ui};
use editor_api::ui_kit::{Icon, Language, Typeface, tr, tr_with};
use editor_api::{ActionInput, ActionLine};

#[derive(Clone, Debug, PartialEq)]
pub struct Menu {
    pub title: &'static str,
    pub lines: Vec<Line>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    Item(Item),
    Separator,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub label: String,
    pub icon: Option<Icon>,
    pub shortcut: Option<KeyboardShortcut>,
    pub is_checked: bool,
    pub is_enabled: bool,
    /// Why it cannot be used now, if there is something to say.
    pub problem: String,
    pub choice: Choice,
}

/// What an item of a menu does.
#[derive(Clone, Debug, PartialEq)]
pub enum Choice {
    NewScene,
    OpenScene,
    SaveScene,
    SaveSceneAs,
    Quit,
    Undo,
    Redo,
    StartGame,
    StopGame,
    PauseGame(bool),
    /// Runs one frame of the game.
    StepGame,
    /// An action of a plugin, by id, with the number of its line.
    Action(&'static str, usize),
    DarkTheme(bool),
    Language(Language),
    Typeface(Typeface),
    /// Goes to the one with this id.
    Workspace(&'static str),
    TogglePanel(String),
    /// Gives the place of the column on the left to the center, or takes it back.
    ShrinkLeft,
    HideRight,
    ResetLayout,
    ShowExtensions,
    ShowAssistant,
    ShowShortcuts,
}

impl Choice {
    /// A stable name, for an AI.
    pub fn id(&self) -> String {
        let id = match self {
            Self::NewScene => "new_scene",
            Self::OpenScene => "open_scene",
            Self::SaveScene => "save_scene",
            Self::SaveSceneAs => "save_scene_as",
            Self::Quit => "quit",
            Self::Undo => "undo",
            Self::Redo => "redo",
            Self::StartGame => "start_game",
            Self::StopGame => "stop_game",
            Self::PauseGame(true) => "pause_game",
            Self::PauseGame(false) => "resume_game",
            Self::StepGame => "step_game",
            Self::Action(id, 0) => id,
            Self::Action(id, line) => return format!("{id}.{}", line + 1),
            Self::DarkTheme(true) => "dark_theme",
            Self::DarkTheme(false) => "light_theme",
            Self::Language(language) => return format!("language.{}", language.code()),
            Self::Typeface(typeface) => return format!("typeface.{}", typeface.name()),
            Self::Workspace(id) => return format!("workspace.{id}"),
            Self::TogglePanel(panel) => return format!("panel.{panel}"),
            Self::ShrinkLeft => "shrink_left",
            Self::HideRight => "hide_right",
            Self::ResetLayout => "reset_layout",
            Self::ShowExtensions => "extensions",
            Self::ShowAssistant => "assistant",
            Self::ShowShortcuts => "shortcuts",
        };
        id.to_owned()
    }

    /// Whether it makes sense while the user writes.
    pub(crate) fn is_about_files(&self) -> bool {
        matches!(
            self,
            Self::NewScene | Self::OpenScene | Self::SaveScene | Self::SaveSceneAs
        )
    }

    /// Whether it is on or off, rather than something to do.
    #[cfg_attr(not(target_os = "macos"), expect(dead_code))]
    pub fn is_state(&self) -> bool {
        matches!(
            self,
            Self::DarkTheme(_)
                | Self::Language(_)
                | Self::Typeface(_)
                | Self::Workspace(_)
                | Self::TogglePanel(_)
                | Self::ShrinkLeft
                | Self::HideRight
        )
    }
}

const NEW: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::N);
const OPEN: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::O);
pub const SAVE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
const SAVE_AS: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::S);
pub const UNDO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);
const REDO: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z);
const REDO_ON_WINDOWS: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Y);
/// Elsewhere, the system has its own way to close a window.
const QUIT_ON_MACOS: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Q);

impl Item {
    /// An item that does something.
    ///
    /// # Arguments
    ///
    /// * `label` - What it says.
    /// * `choice` - What it does.
    fn new(label: impl Into<String>, choice: Choice) -> Self {
        Self {
            label: label.into(),
            icon: None,
            shortcut: None,
            is_checked: false,
            is_enabled: true,
            problem: String::new(),
            choice,
        }
    }

    /// The same with an icon.
    ///
    /// # Arguments
    ///
    /// * `icon` - The icon.
    fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The same with a shortcut.
    ///
    /// # Arguments
    ///
    /// * `shortcut` - The shortcut.
    fn shortcut(mut self, shortcut: KeyboardShortcut) -> Self {
        self.shortcut = Some(shortcut);
        self
    }

    /// The same with a check mark, or without.
    ///
    /// # Arguments
    ///
    /// * `is_checked` - Whether there is one.
    fn checked(mut self, is_checked: bool) -> Self {
        self.is_checked = is_checked;
        self
    }

    /// The same, which can be used or not.
    ///
    /// # Arguments
    ///
    /// * `is_enabled` - Whether it can be.
    fn enabled(mut self, is_enabled: bool) -> Self {
        self.is_enabled = is_enabled;
        self
    }
}

impl Editor {
    /// The shortcuts of the menus, with what the user reads there for each one.
    pub fn menu_shortcuts(&mut self) -> Vec<(KeyboardShortcut, String)> {
        let menus = self.menus().into_iter().flat_map(|menu| menu.lines);
        let items = menus.filter_map(Line::item);
        let shortcuts = items.filter_map(|item| Some((item.shortcut?, item.label)));
        shortcuts.collect()
    }

    pub(crate) fn menus(&mut self) -> Vec<Menu> {
        vec![
            self.file_menu(),
            self.edit_menu(),
            self.scene_menu(),
            self.view_menu(),
            self.panels_menu(),
            menu(
                tr("Extensions"),
                [
                    Item::new(tr("Loaded extensions"), Choice::ShowExtensions).icon(Icon::Plugin),
                    Item::new(tr("Connect an AI…"), Choice::ShowAssistant).icon(Icon::Link),
                ],
            ),
            menu(
                tr("Help"),
                [self.key_of_menu(
                    Item::new(tr("Shortcuts"), Choice::ShowShortcuts).icon(Icon::Info),
                    Key::F1,
                )],
            ),
        ]
    }

    fn file_menu(&self) -> Menu {
        let item = |label: &str, choice, shortcut| Item::new(label, choice).shortcut(shortcut);
        let save = item(tr("Save"), Choice::SaveScene, SAVE).icon(Icon::Save);
        let save_as = item(tr("Save as…"), Choice::SaveSceneAs, SAVE_AS);
        let mut menu = menu(
            tr("File"),
            [
                item(tr("New scene"), Choice::NewScene, NEW).icon(Icon::File),
                item(tr("Open a scene…"), Choice::OpenScene, OPEN).icon(Icon::Folder),
                save.enabled(self.can_save()),
                save_as.enabled(self.game.is_none()),
            ],
        );
        menu.lines.push(Line::Separator);
        let quit = Item {
            shortcut: cfg!(target_os = "macos").then_some(QUIT_ON_MACOS),
            ..Item::new(tr("Quit"), Choice::Quit)
        };
        menu.lines.push(Line::Item(quit));
        menu
    }

    fn edit_menu(&self) -> Menu {
        let item = |name: &str, change: Option<&str>, choice| {
            let label = change
                .map(|change| tr_with("{name}: {change}", &[("name", &name), ("change", &change)]));
            let is_enabled = label.is_some();
            Item::new(label.unwrap_or_else(|| name.to_owned()), choice).enabled(is_enabled)
        };
        let undo = item(tr("Undo"), self.next_undo(), Choice::Undo);
        let redo = item(tr("Redo"), self.history.next_redo(), Choice::Redo);
        menu(
            tr("Edit"),
            [
                undo.icon(Icon::Undo).shortcut(UNDO),
                redo.icon(Icon::Redo).shortcut(REDO),
            ],
        )
    }

    /// Those of the workspace come first, and so do their shortcuts.
    fn scene_menu(&mut self) -> Menu {
        let workspace = self.workspace();
        let actions = self.panels.actions(&self.engine);
        let mut lines: Vec<_> = actions.iter().flat_map(ReadyAction::lines).collect();
        let is_elsewhere =
            |line: &ActionLine| line.workspace.is_some() && !workspace.uses(line.workspace);
        lines.retain(|(_, _, line)| !is_elsewhere(line));
        lines.sort_by_key(|(_, _, line)| line.workspace.is_none());
        let items = lines.into_iter().map(|(ready, index, line)| {
            let is_here = workspace.uses_action(line.workspace);
            let problem = is_here.then(|| self.problem_of(ready, index)).flatten();
            Item {
                icon: line.icon,
                shortcut: line.shortcut,
                is_enabled: is_here && problem.is_none(),
                problem: problem.unwrap_or_default(),
                ..Item::new(tr(line.label), Choice::Action(ready.id, index))
            }
        });
        menu(tr("Scene"), items.collect::<Vec<_>>())
    }

    fn view_menu(&self) -> Menu {
        let preferences = self.preferences;
        let theme = |label, is_dark| {
            let is_checked = preferences.is_dark == is_dark;
            Item::new(label, Choice::DarkTheme(is_dark)).checked(is_checked)
        };
        let typefaces = Typeface::ALL.map(|typeface| {
            let label = tr_with("{name} font", &[("name", &typeface.name())]);
            let is_checked = preferences.typeface == typeface;
            Line::Item(Item::new(label, Choice::Typeface(typeface)).checked(is_checked))
        });
        let languages = Language::ALL.map(|language| {
            let item = Item::new(language.name(), Choice::Language(language));
            Line::Item(item.checked(preferences.language() == language))
        });
        let current = self.workspace().id;
        let workspaces = self.panels.workspaces().iter().map(|workspace| {
            Item::new(tr(workspace.label), Choice::Workspace(workspace.id))
                .icon(workspace.icon)
                .checked(workspace.id == current)
        });
        let mut menu = menu(tr("View"), workspaces);
        menu.lines.push(Line::Separator);
        let layout = self.workspaces.layout_of(&self.workspace());
        let (is_small, is_hidden) =
            layout.map_or((false, false), |it| (it.is_left_small, it.is_right_hidden));
        let left = Item::new(tr("Small column on the left"), Choice::ShrinkLeft);
        let right = Item::new(tr("Hide the column on the right"), Choice::HideRight);
        let left = self.key_of_menu(left.checked(is_small), Key::T);
        let right = self.key_of_menu(right.checked(is_hidden), Key::N);
        menu.lines.extend([left, right].map(Line::Item));
        menu.lines.push(Line::Separator);
        let themes = [(tr("Dark theme"), true), (tr("Light theme"), false)];
        let themes = themes.map(|(label, is_dark)| Line::Item(theme(label, is_dark)));
        menu.lines.extend(themes);
        menu.lines.push(Line::Separator);
        menu.lines.extend(typefaces);
        menu.lines.push(Line::Separator);
        menu.lines.extend(languages);
        menu
    }

    fn panels_menu(&self) -> Menu {
        let panels = self.panels.iter().map(|panel| {
            let choice = Choice::TogglePanel(panel.id.to_owned());
            Item::new(tr(&panel.title), choice).checked(self.is_panel_open(panel.id))
        });
        let mut menu = menu(tr("Panels"), panels.collect::<Vec<_>>());
        menu.lines.push(Line::Separator);
        let reset = Item::new(tr("Reset the layout"), Choice::ResetLayout);
        menu.lines.push(Line::Item(reset));
        menu
    }

    /// Adds a key without modifiers to an item. The game has all of them while it runs.
    ///
    /// # Arguments
    ///
    /// * `item` - The item.
    /// * `key` - The key.
    fn key_of_menu(&self, item: Item, key: Key) -> Item {
        match self.game {
            None => item.shortcut(KeyboardShortcut::new(Modifiers::NONE, key)),
            Some(_) => item,
        }
    }

    /// Does what an item of a menu is for.
    ///
    /// The menus and the button of the workspaces are already drawn, so another frame is
    /// asked for when the language or the workspace changes.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    /// * `choice` - What to do.
    pub(crate) fn choose(&mut self, ctx: &Context, choice: Choice) {
        match choice {
            Choice::NewScene => self.leave_scene(ctx, Next::New),
            Choice::OpenScene => self.leave_scene(ctx, Next::Open),
            Choice::SaveScene => self.save_scene(ctx, None),
            Choice::SaveSceneAs => self.ask_name(None),
            Choice::Quit => self.leave_scene(ctx, Next::Quit),
            Choice::Undo => self.undo(),
            Choice::Redo => self.redo(),
            Choice::StartGame => self.start_game(),
            Choice::StopGame => self.stop_game(),
            Choice::PauseGame(is_paused) => self.pause_game(is_paused),
            Choice::StepGame => self.step_game(),
            Choice::Action(id, line) => {
                if self.can_change() {
                    self.act(ctx, id, ActionInput::Line(line), None, None);
                }
            }
            Choice::DarkTheme(is_dark) => self.preferences.is_dark = is_dark,
            Choice::Language(language) => {
                self.set_language(language);
                ctx.request_repaint();
            }
            Choice::Typeface(typeface) => self.preferences.typeface = typeface,
            Choice::Workspace(id) => {
                self.open_workspace(id);
                ctx.request_repaint();
            }
            Choice::TogglePanel(panel) => match self.is_panel_open(&panel) {
                true => self.close_panel(&panel),
                false => self.show_panel(&panel),
            },
            Choice::ShrinkLeft => {
                let workspace = self.workspace();
                self.workspaces.layout(&workspace).is_left_small ^= true;
            }
            Choice::HideRight => {
                let workspace = self.workspace();
                self.workspaces.layout(&workspace).is_right_hidden ^= true;
            }
            Choice::ResetLayout => self.reset_layout(),
            Choice::ShowExtensions => self.dialog = Some(crate::dialogs::Dialog::Extensions),
            Choice::ShowAssistant => self.dialog = Some(crate::dialogs::Dialog::Assistant),
            Choice::ShowShortcuts => self.dialog = Some(crate::dialogs::Dialog::Shortcuts),
        }
    }

    /// For a menu that is not drawn by egui, and takes the shortcuts for itself.
    ///
    /// The keys that a text or a panel waits for are given back to the window, except those to
    /// quit.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    /// * `item` - The item.
    #[cfg_attr(not(any(test, target_os = "macos")), expect(dead_code))]
    pub(crate) fn choose_from_system(&mut self, ctx: &Context, item: Item) {
        let is_writing = ctx.text_edit_focused();
        if item.choice == Choice::Quit {
            return match is_writing {
                true => self.choose_after_text(ctx, item.choice),
                false => self.choose(ctx, item.choice),
            };
        }
        let is_for_window = |it: &KeyboardShortcut| is_writing || self.is_for_panel(ctx, it);
        if let Some(shortcut) = item.shortcut.filter(is_for_window) {
            ctx.input_mut(|input| input.events.push(press(shortcut)));
        } else if self.dialog.is_none() && !self.is_in_gesture(ctx) {
            self.choose(ctx, item.choice);
        }
    }

    /// Whether a panel holds a shortcut, or takes it since it is under the mouse.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    /// * `shortcut` - The shortcut.
    fn is_for_panel(&self, ctx: &Context, shortcut: &KeyboardShortcut) -> bool {
        self.held_shortcuts.has(shortcut) || self.panels.shortcuts(ctx).contains(shortcut)
    }

    /// Whether the user is in the middle of a change, such as moving an object: it cannot be undone,
    /// saved nor left half done.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    pub(crate) fn is_in_gesture(&self, ctx: &Context) -> bool {
        self.panels.are_busy() || ctx.input(|input| input.pointer.primary_down())
    }

    /// Does what the shortcuts that were pressed are for. A text that is being written
    /// keeps its own, such as to undo, and the panel under the mouse too.
    ///
    /// What is being written is not a change yet, but it will be, so the scene can
    /// already be saved. In the same way, a gesture that ends in this frame is only a change once
    /// the panels are drawn.
    ///
    /// The key to delete has another name on macOS.
    ///
    /// # Arguments
    ///
    /// * `ui` - The window.
    pub(crate) fn shortcuts(&mut self, ui: &Ui) {
        if self.dialog.is_some() || self.is_in_gesture(ui.ctx()) {
            return;
        }
        let is_writing = ui.ctx().text_edit_focused();
        let is_ending = ui.input(|input| input.pointer.primary_released());
        let is_editing = self.game.is_none();
        let mut shortcuts = vec![
            (REDO_ON_WINDOWS, Choice::Redo),
            (NEXT, Choice::Workspace(self.workspace_after(1))),
            (PREVIOUS, Choice::Workspace(self.workspace_after(-1))),
        ];
        for menu in self.menus() {
            let items = menu.lines.into_iter().filter_map(Line::item);
            let is_ready = |item: &Item| is_writing && is_editing && item.choice.is_about_files();
            let items = items.filter(|item| item.is_enabled || is_ready(item));
            shortcuts.extend(items.filter_map(|item| Some((item.shortcut?, item.choice))));
        }
        if cfg!(target_os = "macos") {
            let delete = shortcuts
                .iter()
                .find(|(it, _)| it.logical_key == Key::Delete);
            let delete = delete.map(|(it, choice)| (it.modifiers, choice.clone()));
            shortcuts.extend(delete.map(|(modifiers, choice)| {
                (KeyboardShortcut::new(modifiers, Key::Backspace), choice)
            }));
        }
        shortcuts.retain(|(shortcut, _)| !self.held_shortcuts.has(shortcut));
        shortcuts.retain(|(_, choice)| !is_writing || choice.is_about_files());
        let taken = self.panels.shortcuts(ui.ctx());
        shortcuts.retain(|(shortcut, _)| !taken.contains(shortcut));
        let mut shortcuts = shortcuts.into_iter();
        let pressed =
            shortcuts.find(|(shortcut, _)| ui.input_mut(|input| consume(input, shortcut)));
        match pressed {
            Some((_, choice)) if is_writing => self.choose_after_text(ui.ctx(), choice),
            Some((_, choice)) if is_ending => {
                self.waiting = Some(choice);
                ui.request_repaint();
            }
            Some((_, choice)) => self.choose(ui.ctx(), choice),
            None => {}
        }
    }

    /// Leaves the text that is being written, which changes the scene, then does this at the
    /// next frame.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    /// * `choice` - What to do.
    pub(crate) fn choose_after_text(&mut self, ctx: &Context, choice: Choice) {
        ctx.memory_mut(|memory| {
            if let Some(text) = memory.focused() {
                memory.surrender_focus(text);
            }
        });
        self.waiting = Some(choice);
        ctx.request_repaint();
    }
}

impl Line {
    /// The item, unless this is a separator.
    pub fn item(self) -> Option<Item> {
        match self {
            Self::Item(item) => Some(item),
            Self::Separator => None,
        }
    }
}

/// A menu without separators.
///
/// # Arguments
///
/// * `title` - Its title.
/// * `items` - What is in it.
fn menu(title: &'static str, items: impl IntoIterator<Item = Item>) -> Menu {
    let lines = items.into_iter().map(Line::Item).collect();
    Menu { title, lines }
}

/// Whether a shortcut was pressed, which nothing else gets then. Unlike with egui, it
/// does not work with more modifiers than its own.
///
/// # Arguments
///
/// * `input` - What the user does.
/// * `shortcut` - The shortcut.
fn consume(input: &mut InputState, shortcut: &KeyboardShortcut) -> bool {
    let is_exact = input.modifiers.matches_exact(shortcut.modifiers);
    is_exact && input.consume_shortcut(shortcut)
}

/// The press of the keys of a shortcut.
///
/// # Arguments
///
/// * `shortcut` - The shortcut.
fn press(shortcut: KeyboardShortcut) -> Event {
    Event::Key {
        key: shortcut.logical_key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: shortcut.modifiers,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_api::HeldShortcuts;
    use editor_api::egui::RawInput;

    const TURN_INSIDE: KeyboardShortcut =
        KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::N);

    /// A window where a text is being written.
    fn writing() -> Context {
        let ctx = Context::default();
        let mut text = String::new();
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            ui.text_edit_singleline(&mut text).request_focus();
        });
        output.textures_delta.clear();
        assert!(ctx.text_edit_focused());
        ctx
    }

    /// Whether the window gets the press of a shortcut.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    /// * `shortcut` - The shortcut.
    fn is_sent(ctx: &Context, shortcut: KeyboardShortcut) -> bool {
        ctx.input(|input| input.events.contains(&press(shortcut)))
    }

    #[test]
    fn a_shortcut_of_the_system_menu_is_left_to_the_panel_that_holds_it() {
        let mut editor = Editor::default();
        let item = Item::new("New object", Choice::ShowShortcuts).shortcut(TURN_INSIDE);
        let ctx = Context::default();
        editor.held_shortcuts = HeldShortcuts::These(vec![TURN_INSIDE]);
        editor.choose_from_system(&ctx, item.clone());
        assert_eq!(editor.dialog, None, "the menu took the key of the panel");
        assert!(is_sent(&ctx, TURN_INSIDE));

        let ctx = Context::default();
        editor.held_shortcuts = HeldShortcuts::default();
        editor.choose_from_system(&ctx, item);
        assert_eq!(editor.dialog, Some(crate::dialogs::Dialog::Shortcuts));
        assert!(!is_sent(&ctx, TURN_INSIDE));
    }

    #[test]
    fn a_shortcut_of_the_system_menu_is_for_the_text_of_a_dialog() {
        let ctx = writing();
        let mut editor = Editor::default();
        let item = Item::new("Undo", Choice::Undo).shortcut(UNDO);
        editor.dialog = Some(crate::dialogs::Dialog::Shortcuts);
        editor.choose_from_system(&ctx, item);
        assert!(is_sent(&ctx, UNDO), "the text does not get the key");
    }

    #[test]
    fn the_system_menu_quits_while_a_text_is_written() {
        let ctx = writing();
        let quit = KeyboardShortcut::new(Modifiers::COMMAND, Key::Q);
        let mut editor = Editor::default();
        editor.choose_from_system(&ctx, Item::new("Quit", Choice::Quit).shortcut(quit));
        assert_eq!(editor.waiting, Some(Choice::Quit), "the choice is lost");
        assert!(!is_sent(&ctx, quit));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_program_quits_with_the_keyboard_on_macos() {
        let lines = Editor::default().file_menu().lines;
        let mut items = lines.into_iter().filter_map(Line::item);
        let quit = items.find(|item| item.choice == Choice::Quit);
        let shortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Q);
        assert_eq!(quit.and_then(|item| item.shortcut), Some(shortcut));
    }
}
