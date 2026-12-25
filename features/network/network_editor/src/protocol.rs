//! Edits the script of the scene, as blocks or as text. Both show the same file.

use crate::actions::CreateGame;
use crate::blocks::BlockEditor;
use crate::code::CodeEditor;
use crate::file::SceneScript;
use editor_api::egui::{Rect, RichText, Ui, UiBuilder, vec2};
use editor_api::ui_kit::{
    Button, ButtonKind, Icon, Theme, caption, empty_state, small_choice, tr, tr_with,
};
use editor_api::{GameState, Panel, PanelContext};

/// The script cannot be changed while the game of the scene runs, since it would not be undone
/// with the rest when the game stops. The games of the network do not prevent it.
#[derive(Default)]
pub struct ProtocolPanel {
    file: SceneScript,
    mode: Mode,
    blocks: BlockEditor,
    code: CodeEditor,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Blocks,
    Lua,
}

impl Mode {
    const ALL: [Self; 2] = [Self::Blocks, Self::Lua];

    fn label(self) -> &'static str {
        match self {
            Self::Blocks => tr("Blocks"),
            Self::Lua => tr("Lua"),
        }
    }
}

impl Panel for ProtocolPanel {
    fn title(&self) -> &str {
        "Protocol"
    }

    fn icon(&self) -> Icon {
        Icon::Script
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        if !self.file.refresh(ctx.world) {
            return propose_game(ui, ctx);
        }
        self.header(ui);
        if ctx.game != GameState::Stopped {
            caption(ui, tr("Stop the game to change it."));
            ui.disable();
        }
        match self.mode {
            Mode::Blocks => self.show_blocks(ui, ctx),
            Mode::Lua => {
                if let Some(written) = self.code.ui(ui, &self.file) {
                    ctx.commands.act(&written);
                }
            }
        }
    }
}

impl ProtocolPanel {
    /// Shows the script as blocks, or why it cannot be.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `ctx` - What the panel can read and change.
    fn show_blocks(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let script = match &self.file.script {
            Ok(script) => script,
            Err(problem) => return show_problem(ui, problem),
        };
        let edited = self.blocks.ui(ui, script, ctx);
        if let Some(text) = edited.text {
            let written = self.file.write(text);
            match edited.gesture {
                Some(gesture) => ctx.commands.act_during(gesture, &written),
                None => ctx.commands.act(&written),
            }
        }
        if edited.wants_code {
            self.mode = Mode::Lua;
        }
    }

    /// Lets the user choose between blocks and text, and tells which file they change.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    fn header(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let labels = Mode::ALL.map(Mode::label);
            let chosen = small_choice(ui, tr("Show as"), self.mode.label(), &labels);
            if let Some(chosen) = chosen {
                self.mode = Mode::ALL[chosen];
            }
            ui.label(RichText::new(&self.file.path).color(Theme::of(ui).muted));
        });
    }
}

/// Tells why the script cannot be shown as blocks.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `problem` - What is wrong with the text, which can start with the number of a line.
fn show_problem(ui: &mut Ui, problem: &str) {
    let text = match problem.split_once(": ") {
        Some((line, problem)) if line.parse::<usize>().is_ok() => {
            let names = [("line", &line as _), ("problem", &problem as _)];
            tr_with("Line {line}: {problem}", &names)
        }
        _ => problem.to_owned(),
    };
    let help = tr("Blocks come back once the text is right.");
    ui.colored_label(Theme::of(ui).error, text);
    ui.label(RichText::new(help).color(Theme::of(ui).secondary));
}

/// Offers to create a protocol, for a scene without any.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `ctx` - What the panel can read and change.
fn propose_game(ui: &mut Ui, ctx: &mut PanelContext) {
    let area = ui.available_rect_before_wrap();
    let title = tr("This scene is played alone");
    let help = tr("A protocol tells what games send to each other, in Lua or with blocks.");
    empty_state(ui, Icon::Link, title, help);
    let place = area.center() + vec2(-100.0, 50.0);
    let place = Rect::from_min_size(place, vec2(200.0, 30.0));
    let mut inside = ui.new_child(UiBuilder::new().max_rect(place));
    let create = Button::new(tr("Create a protocol")).icon(Icon::Add);
    let create = create.kind(ButtonKind::Main).wide().show(&mut inside);
    if create.clicked() {
        ctx.commands.act(&CreateGame {});
    }
}
