//! Edits the script of the scene, as blocks or as text. Both show the same file.

use crate::blocks::BlockEditor;
use crate::code::CodeEditor;
use crate::file::{SceneScript, new_game};
use editor_api::egui::{Rect, RichText, Ui, UiBuilder, vec2};
use editor_api::ui_kit::{Button, ButtonKind, Icon, Theme, empty_state, small_choice, tr, tr_with};
use editor_api::{Panel, PanelContext};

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
        match self.mode {
            Mode::Blocks => match &self.file.script {
                Ok(script) => {
                    let edited = self.blocks.ui(ui, script, ctx);
                    if let Some(text) = edited.text {
                        let command = self.file.write(text);
                        let label = tr("Change the protocol");
                        match edited.gesture {
                            Some(gesture) => ctx.commands.drag(gesture, label, command),
                            None => ctx.commands.run(label, command),
                        }
                    }
                    if edited.wants_code {
                        self.mode = Mode::Lua;
                    }
                }
                Err(problem) => {
                    let line = problem.split_once(": ");
                    let text = match line {
                        Some((line, problem)) if line.parse::<usize>().is_ok() => {
                            let names = [("line", &line as _), ("problem", &problem as _)];
                            tr_with("Line {line}: {problem}", &names)
                        }
                        _ => problem.clone(),
                    };
                    let help = tr("Blocks come back once the text is right.");
                    ui.colored_label(Theme::of(ui).error, text);
                    ui.label(RichText::new(help).color(Theme::of(ui).secondary));
                }
            },
            Mode::Lua => {
                if let Some(text) = self.code.ui(ui, &self.file) {
                    let command = self.file.write(text);
                    ctx.commands.run(tr("Change the protocol"), command);
                }
            }
        }
    }
}

impl ProtocolPanel {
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

/// For a scene without any protocol.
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
    if create.clicked()
        && let Some(command) = new_game(ctx.world)
    {
        ctx.commands.run(tr("Create a protocol"), command);
    }
}
