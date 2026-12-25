//! What is in the menus, however they are drawn.

use crate::Editor;
use crate::scenes::Next;
use crate::workspaces::{NEXT, PREVIOUS};
use editor_api::egui::{Context, Event, InputState, Key, KeyboardShortcut, Modifiers, Ui};
use editor_api::ui_kit::{Icon, Language, Typeface, tr, tr_with};
use editor_api::{Action, ActionContext, Commands, WorldView};
use engine_api::ecs::catch_panic;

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
    /// An action of a plugin, by id.
    Action(&'static str),
    DarkTheme(bool),
    Language(Language),
    Typeface(Typeface),
    /// Goes to the one with this id.
    Workspace(&'static str),
    TogglePanel(String),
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
            Self::Action(id) => id,
            Self::DarkTheme(true) => "dark_theme",
            Self::DarkTheme(false) => "light_theme",
            Self::Language(language) => return format!("language.{}", language.code()),
            Self::Typeface(typeface) => return format!("typeface.{}", typeface.name()),
            Self::Workspace(id) => return format!("workspace.{id}"),
            Self::TogglePanel(panel) => return format!("panel.{panel}"),
            Self::ResetLayout => "reset_layout",
            Self::ShowExtensions => "extensions",
            Self::ShowAssistant => "assistant",
            Self::ShowShortcuts => "shortcuts",
        };
        id.to_owned()
    }

    /// Whether it makes sense while the user writes.
    fn is_about_files(&self) -> bool {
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
        )
    }
}

const NEW: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::N);
const OPEN: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::O);
pub const SAVE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
const SAVE_AS: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::S);
const UNDO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);
const REDO: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z);
const REDO_ON_WINDOWS: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Y);

impl Item {
    fn new(label: impl Into<String>, choice: Choice) -> Self {
        Self {
            label: label.into(),
            icon: None,
            shortcut: None,
            is_checked: false,
            is_enabled: true,
            choice,
        }
    }

    fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    fn shortcut(mut self, shortcut: KeyboardShortcut) -> Self {
        self.shortcut = Some(shortcut);
        self
    }

    fn checked(mut self, is_checked: bool) -> Self {
        self.is_checked = is_checked;
        self
    }

    fn enabled(mut self, is_enabled: bool) -> Self {
        self.is_enabled = is_enabled;
        self
    }
}

/// The keys of a shortcut, as they are called on the keyboard.
pub fn shortcut_text(ui: &Ui, shortcut: &KeyboardShortcut) -> String {
    let text = ui.ctx().format_shortcut(shortcut);
    text.replace("Delete", tr("Del"))
}

impl Editor {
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
                [Item::new(tr("Shortcuts"), Choice::ShowShortcuts).icon(Icon::Info)],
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
        menu.lines
            .push(Line::Item(Item::new(tr("Quit"), Choice::Quit)));
        menu
    }

    fn edit_menu(&self) -> Menu {
        let item = |name: &str, change: Option<&str>, choice| {
            let label = change
                .map(|change| tr_with("{name}: {change}", &[("name", &name), ("change", &change)]));
            let is_enabled = label.is_some();
            Item::new(label.unwrap_or_else(|| name.to_owned()), choice).enabled(is_enabled)
        };
        let undo = item(tr("Undo"), self.history.next_undo(), Choice::Undo);
        let redo = item(tr("Redo"), self.history.next_redo(), Choice::Redo);
        menu(
            tr("Edit"),
            [
                undo.icon(Icon::Undo).shortcut(UNDO),
                redo.icon(Icon::Redo).shortcut(REDO),
            ],
        )
    }

    fn scene_menu(&mut self) -> Menu {
        let workspace = self.workspace();
        let mut actions = self.panels.actions(&self.engine);
        let is_elsewhere =
            |action: &Action| action.workspace.is_some() && !workspace.uses(action.workspace);
        actions.retain(|(action, _)| !is_elsewhere(action));
        // For their shortcuts to come first.
        actions.sort_by_key(|(action, _)| action.workspace.is_none());
        let items = actions.into_iter().map(|(action, is_ready)| {
            let is_here = workspace.uses_action(action.workspace);
            let is_enabled = is_ready && is_here && self.is_action_enabled(&action);
            Item {
                icon: action.icon,
                shortcut: action.shortcut,
                ..Item::new(tr(action.label), Choice::Action(action.id)).enabled(is_enabled)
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
            Choice::Action(id) => self.act(id),
            Choice::DarkTheme(is_dark) => self.preferences.is_dark = is_dark,
            Choice::Language(language) => {
                self.set_language(language);
                // The menus are already drawn.
                ctx.request_repaint();
            }
            Choice::Typeface(typeface) => self.preferences.typeface = typeface,
            Choice::Workspace(id) => {
                self.open_workspace(id);
                // Its tab is already drawn.
                ctx.request_repaint();
            }
            Choice::TogglePanel(panel) => match self.is_panel_open(&panel) {
                true => self.close_panel(&panel),
                false => self.show_panel(&panel),
            },
            Choice::ResetLayout => self.reset_layout(),
            Choice::ShowExtensions => self.dialog = Some(crate::dialogs::Dialog::Extensions),
            Choice::ShowAssistant => self.dialog = Some(crate::dialogs::Dialog::Assistant),
            Choice::ShowShortcuts => self.dialog = Some(crate::dialogs::Dialog::Shortcuts),
        }
    }

    /// For a menu that is not drawn by egui, and takes the shortcuts for itself.
    #[cfg_attr(not(target_os = "macos"), expect(dead_code))]
    pub(crate) fn choose_from_system(&mut self, ctx: &Context, item: Item) {
        if self.dialog.is_some() && item.choice != Choice::Quit {
            return;
        }
        let shortcut = item.shortcut.filter(|_| ctx.text_edit_focused());
        match shortcut {
            // It is for the text.
            Some(shortcut) => ctx.input_mut(|input| input.events.push(press(shortcut))),
            None => self.choose(ctx, item.choice),
        }
    }

    pub(crate) fn shortcuts(&mut self, ui: &Ui) {
        // Something that the mouse is still doing cannot be undone, nor left half done.
        let is_dragging = ui.input(|input| input.pointer.primary_down());
        if self.dialog.is_some() || self.panels.are_busy() || is_dragging {
            return;
        }
        let is_writing = ui.ctx().text_edit_focused();
        let is_editing = self.game.is_none();
        let mut shortcuts = vec![
            (REDO_ON_WINDOWS, Choice::Redo),
            (NEXT, Choice::Workspace(self.workspace_after(1))),
            (PREVIOUS, Choice::Workspace(self.workspace_after(-1))),
        ];
        for menu in self.menus() {
            let items = menu.lines.into_iter().filter_map(Line::item);
            // What is being written is not a change yet, but it will be.
            let is_ready = |item: &Item| is_writing && is_editing && item.choice.is_about_files();
            let items = items.filter(|item| item.is_enabled || is_ready(item));
            shortcuts.extend(items.filter_map(|item| Some((item.shortcut?, item.choice))));
        }
        if cfg!(target_os = "macos") {
            // The key to delete has another name there.
            let delete = shortcuts
                .iter()
                .find(|(it, _)| it.logical_key == Key::Delete);
            let delete = delete.map(|(it, choice)| (it.modifiers, choice.clone()));
            shortcuts.extend(delete.map(|(modifiers, choice)| {
                (KeyboardShortcut::new(modifiers, Key::Backspace), choice)
            }));
        }
        shortcuts.retain(|(shortcut, _)| !self.held_shortcuts.has(shortcut));
        // A text being written has its own undo, for instance.
        shortcuts.retain(|(_, choice)| !is_writing || choice.is_about_files());
        let taken = self.panels.shortcuts(ui.ctx());
        shortcuts.retain(|(shortcut, _)| !taken.contains(shortcut));
        let mut shortcuts = shortcuts.into_iter();
        let pressed =
            shortcuts.find(|(shortcut, _)| ui.input_mut(|input| consume(input, shortcut)));
        match pressed {
            Some((_, choice)) if is_writing => self.choose_after_text(ui.ctx(), choice),
            Some((_, choice)) => self.choose(ui.ctx(), choice),
            None => {}
        }
    }

    /// Leaves the text that is being written, which changes the scene, then does this at the
    /// next frame.
    pub(crate) fn choose_after_text(&mut self, ctx: &Context, choice: Choice) {
        ctx.memory_mut(|memory| {
            if let Some(text) = memory.focused() {
                memory.surrender_focus(text);
            }
        });
        self.waiting = Some(choice);
        ctx.request_repaint();
    }

    fn act(&mut self, id: &str) {
        let actions = self.panels.actions(&self.engine);
        let Some((action, true)) = actions.into_iter().find(|(it, _)| it.id == id) else {
            return;
        };
        if let Err(error) = self.with_actions(|ctx| (action.run)(ctx)) {
            self.report_action(&action, &error);
        }
    }

    /// An action that cannot even tell is not used again until its plugin is reloaded.
    fn is_action_enabled(&mut self, action: &Action) -> bool {
        let is_enabled = self.with_actions(|ctx| (action.is_enabled)(ctx));
        is_enabled.unwrap_or_else(|error| {
            self.panels.stop_action(action.id);
            self.report_action(action, &error);
            false
        })
    }

    fn report_action(&mut self, action: &Action, error: &str) {
        let text = tr_with(
            "“{action}” failed: {error}",
            &[("action", &tr(action.label)), ("error", &error)],
        );
        self.report("extension", text);
    }

    /// Calls the code of a plugin, then makes what it asks for.
    pub(crate) fn with_actions<R>(
        &mut self,
        call: impl FnOnce(&mut ActionContext) -> R,
    ) -> Result<R, String> {
        let mut commands = Commands::default();
        let workspace = self.workspace();
        let result = catch_panic(|| {
            call(&mut ActionContext {
                world: WorldView::new(self.engine.world()),
                commands: &mut commands,
                selection: &mut self.selection,
                extensions: self.panels.extensions(),
                session: &mut self.session,
                workspace: &workspace,
            })
        });
        if result.is_ok() {
            for request in commands.take() {
                self.run(request);
            }
            if let Some(workspace) = commands.take_workspace() {
                self.open_workspace(workspace);
            }
        }
        result
    }
}

impl Line {
    pub fn item(self) -> Option<Item> {
        match self {
            Self::Item(item) => Some(item),
            Self::Separator => None,
        }
    }
}

fn menu(title: &'static str, items: impl IntoIterator<Item = Item>) -> Menu {
    let lines = items.into_iter().map(Line::Item).collect();
    Menu { title, lines }
}

/// Unlike with egui, a shortcut does not work with more modifiers than its own.
fn consume(input: &mut InputState, shortcut: &KeyboardShortcut) -> bool {
    let is_exact = input.modifiers.matches_exact(shortcut.modifiers);
    is_exact && input.consume_shortcut(shortcut)
}

fn press(shortcut: KeyboardShortcut) -> Event {
    Event::Key {
        key: shortcut.logical_key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: shortcut.modifiers,
    }
}
