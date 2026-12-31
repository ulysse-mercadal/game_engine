//! Runs the game inside the editor, then puts the scene back as it was.

use crate::Editor;
use crate::history::History;
use ecs::{Host, Snapshot};
use editor_api::egui::Ui;
use editor_api::ui_kit::tr_with;
use editor_api::{GameState, Level};
use std::time::Duration;

/// A game that was started from the editor.
pub struct Game {
    /// The scene before the game, and what the user had done to it.
    scene: Snapshot,
    pub history: History,
    is_paused: bool,
    /// Time to add even if the game is paused.
    step: Duration,
}

impl Editor {
    pub(crate) fn game_state(&self) -> GameState {
        match &self.game {
            None => GameState::Stopped,
            Some(game) if game.is_paused => GameState::Paused,
            Some(_) => GameState::Running,
        }
    }

    /// Starts the game from the scene as it is, and stops the games of the party. Does
    /// nothing if there is a game already, or while actions are being run.
    ///
    /// The systems settle first, without the previews: as without the editor, the game starts with
    /// everything that it needs. They may show previews again, which are hidden too.
    pub(crate) fn start_game(&mut self) {
        self.release();
        if self.game.is_some() || !self.can_change() {
            return;
        }
        self.stop_party();
        self.hide_previews();
        let failures = self.engine.settle();
        self.report_failures(failures);
        self.hide_previews();
        let scene = match self.engine.world_mut().snapshot() {
            Ok(scene) => scene,
            Err(error) => {
                let text = tr_with("The game cannot start: {error}", &[("error", &error)]);
                return self.report("game", text);
            }
        };
        self.engine.restart();
        self.history.end_gesture(self.engine.world());
        self.game = Some(Game {
            scene,
            history: std::mem::take(&mut self.history),
            is_paused: false,
            step: Duration::ZERO,
        });
    }

    /// Everything that happened since the start is forgotten. Does nothing if there is no
    /// game.
    pub(crate) fn stop_game(&mut self) {
        if self.game.is_some() {
            self.cancel_actions();
            self.release();
        }
        let Some(game) = self.game.take() else {
            return;
        };
        self.history = game.history;
        self.forget_players(false);
        let errors = self.engine.world_mut().go_back(game.scene);
        if !errors.is_empty() {
            self.history.mark_unsaved();
        }
        for error in errors {
            let text = tr_with(
                "A value could not be restored: {error}",
                &[("error", &error)],
            );
            self.messages.add(Level::Error, "game", text);
        }
        self.engine.restart();
    }

    /// Pauses the game, or lets it go on.
    ///
    /// # Arguments
    ///
    /// * `is_paused` - Whether it is paused.
    pub(crate) fn pause_game(&mut self, is_paused: bool) {
        if let Some(game) = &mut self.game {
            game.is_paused = is_paused;
        }
        if !is_paused {
            self.forget_players(false);
        }
    }

    /// The next view that shows the game gets the keyboard. The same for the games of the
    /// party.
    ///
    /// # Arguments
    ///
    /// * `is_party` - Whether to forget those of the party, or the one of the game of the scene.
    pub(crate) fn forget_players(&mut self, is_party: bool) {
        for panel in self.panels.iter_mut() {
            let player = panel.view.player();
            if player.is_some_and(|player| player.game.is_some() == is_party) {
                panel.view.stop_playing();
            }
        }
    }

    /// Runs a single frame of the game, which is then paused.
    pub(crate) fn step_game(&mut self) {
        if let Some(game) = &mut self.game {
            game.is_paused = true;
            game.step = self.engine.schedule().fixed_step();
        }
    }

    /// Time that goes by during this frame.
    ///
    /// # Arguments
    ///
    /// * `ui` - The window.
    pub(crate) fn time_to_run(&mut self, ui: &Ui) -> Duration {
        let Some(game) = &mut self.game else {
            return Duration::ZERO;
        };
        if game.is_paused {
            return std::mem::take(&mut game.step);
        }
        ui.request_repaint();
        let seconds = ui.input(|input| input.unstable_dt);
        Duration::from_secs_f32(seconds.max(0.0))
    }

    /// Whether the scene is not as it was saved, whatever the game does.
    pub(crate) fn is_changed(&self) -> bool {
        let game = self.game.as_ref();
        game.map_or(&self.history, |game| &game.history)
            .is_changed()
    }
}
