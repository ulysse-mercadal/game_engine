//! Gives the keyboard, the mouse and the gamepads to the game while the user plays.

use crate::Editor;
use crate::party::RunningParty;
use editor_api::egui::viewport::CursorGrab;
use editor_api::egui::{
    self, Context, Event, MouseWheelUnit, PointerButton, Pos2, Rect, ViewportCommand,
};
use editor_api::{GameState, PlayerView};
use engine::Engine;
use engine_api::{Cursor, Input, Key, Mouse, MouseButton};
use gamepads::Gamepads;
use glam::Vec2;

impl Editor {
    /// Gives a game what the user does while they play. Keys do not reach the shortcuts
    /// of the editor meanwhile. Escape gives them back, and the game gets it too.
    ///
    /// What is for one game is not seen by the others.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    pub(crate) fn read_game_input(&mut self, ctx: &Context) {
        let player = self.player(ctx);
        let played = player.and_then(|player| played(&self.engine, &self.party, &player));
        for engine in std::iter::once(&self.engine).chain(self.party.engines()) {
            if !played.is_some_and(|played| std::ptr::eq(played, engine)) {
                engine.input().release_all();
            }
        }
        let Some((player, engine)) = player.zip(played) else {
            self.gamepads.iter_mut().for_each(Gamepads::skip);
            return;
        };
        let mut input = engine.input();
        let input = &mut *input;
        if let Some(gamepads) = &mut self.gamepads {
            gamepads.read(input);
        }
        ctx.input_mut(|state| {
            state.events.retain(|event| {
                read(event, player.area, input);
                !is_from_keyboard(event)
            });
        });
        if input.keys.is_pressed(Key::Escape) {
            ctx.memory_mut(|memory| memory.surrender_focus(player.focus));
        }
    }

    /// Where the user plays. `None` if the keyboard is for the editor.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    fn player(&self, ctx: &Context) -> Option<PlayerView> {
        let is_here = ctx.input(|input| input.focused);
        let focused = ctx.memory(|memory| memory.focused()).filter(|_| is_here)?;
        let mut players = self.panels.iter().filter_map(|panel| panel.view.player());
        let player = players.find(|player| player.focus == focused)?;
        let is_running = match player.game {
            Some(_) => self.party.is_running(),
            None => self.game_state() == GameState::Running,
        };
        is_running.then_some(player)
    }

    /// Hides the cursor if the game asks for it, and only while the user plays.
    ///
    /// There are two ways to do it, and some systems only know the first one. Both are
    /// asked for, and the second one, which lets the cursor stay still, comes last since it
    /// is better.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    pub(crate) fn capture_cursor(&mut self, ctx: &Context) {
        let is_asked = |player: &PlayerView| {
            let world = played(&self.engine, &self.party, player).map(Engine::world);
            let cursor = world.and_then(|world| world.resource::<Cursor>());
            cursor.is_some_and(|cursor| cursor.is_captured)
        };
        let player = self.player(ctx).filter(is_asked);
        let is_captured = player.is_some();
        let was_captured = self.captured.is_some();
        self.captured = player.map(|player| player.area);
        if is_captured == was_captured {
            return;
        }
        let grabs = match is_captured {
            true => &[CursorGrab::Confined, CursorGrab::Locked][..],
            false => &[CursorGrab::None],
        };
        for grab in grabs {
            ctx.send_viewport_cmd(ViewportCommand::CursorGrab(*grab));
        }
        ctx.send_viewport_cmd(ViewportCommand::CursorVisible(!is_captured));
    }

    /// Keeps a captured cursor over the game, or it would click on the panels that it
    /// goes over unseen. To call with what the window receives, before egui does.
    ///
    /// # Arguments
    ///
    /// * `events` - What the window receives.
    pub fn hold_cursor(&self, events: &mut [Event]) {
        let Some(area) = self.captured else {
            return;
        };
        for event in events {
            if let Event::PointerMoved(pos) | Event::PointerButton { pos, .. } = event {
                *pos = area.center();
            }
        }
    }
}

/// The game that a player is in, next to the one of the scene or not.
///
/// # Arguments
///
/// * `engine` - The game of the scene.
/// * `party` - The games next to it.
/// * `player` - The player.
fn played<'a>(
    engine: &'a Engine,
    party: &'a RunningParty,
    player: &PlayerView,
) -> Option<&'a Engine> {
    match player.game {
        Some(game) => party.engine(game),
        None => Some(engine),
    }
}

/// Whether something comes from the keyboard.
///
/// # Arguments
///
/// * `event` - What happened.
fn is_from_keyboard(event: &Event) -> bool {
    use Event::{Copy, Cut, Ime, Key, Paste, Text};
    matches!(event, Key { .. } | Text(_) | Copy | Cut | Paste(_) | Ime(_))
}

/// Puts what happened in the input of a game.
///
/// The system makes the events to copy, cut and paste from the control key with C, X
/// and V: they are these keys again. The window counts how far the content scrolls to the right,
/// which is to the left for the game.
///
/// # Arguments
///
/// * `event` - What happened.
/// * `area` - Where the game is in the window.
/// * `input` - The input of the game.
fn read(event: &Event, area: Rect, input: &mut Input) {
    match *event {
        Event::Key {
            key: written,
            physical_key,
            pressed,
            ..
        } => {
            let key = find_key(physical_key.unwrap_or(written));
            match key {
                Some(key) if pressed => input.keys.press(key),
                Some(key) => input.keys.release(key),
                None => {}
            }
        }
        Event::Copy => tap(Key::C, input),
        Event::Cut => tap(Key::X, input),
        Event::Paste(_) => tap(Key::V, input),
        Event::PointerMoved(position) => input.mouse.position = place(position, area),
        Event::PointerGone => input.mouse.position = None,
        Event::MouseMoved(motion) => input.mouse.motion += Vec2::new(motion.x, motion.y),
        Event::PointerButton {
            pos,
            button,
            pressed,
            ..
        } => {
            input.mouse.position = place(pos, area);
            let button = mouse_button(button);
            match pressed {
                true if area.contains(pos) => input.mouse.buttons.press(button),
                true => {}
                false => input.mouse.buttons.release(button),
            }
        }
        Event::MouseWheel { unit, delta, .. } => {
            let lines = match unit {
                MouseWheelUnit::Line => 1.0,
                MouseWheelUnit::Point => 1.0 / Mouse::LINE,
                MouseWheelUnit::Page => 10.0,
            };
            input.mouse.scroll += Vec2::new(-delta.x, delta.y) * lines;
        }
        _ => {}
    }
}

/// A key that is pressed and released at once.
///
/// # Arguments
///
/// * `key` - The key.
/// * `input` - The input of the game.
fn tap(key: Key, input: &mut Input) {
    input.keys.press(key);
    input.keys.release(key);
}

/// A place in the image of the game, from 0 to 1 on each side. `None` out of it.
///
/// # Arguments
///
/// * `position` - The place in the window.
/// * `area` - Where the game is in the window.
fn place(position: Pos2, area: Rect) -> Option<Vec2> {
    let place = (position - area.min) / area.size();
    let place = area.contains(position).then_some(place)?;
    Some(Vec2::new(place.x, place.y))
}

/// The button of the mouse, as games call it.
///
/// # Arguments
///
/// * `button` - The button, as egui calls it.
fn mouse_button(button: PointerButton) -> MouseButton {
    match button {
        PointerButton::Primary => MouseButton::Left,
        PointerButton::Middle => MouseButton::Middle,
        PointerButton::Secondary => MouseButton::Right,
        PointerButton::Extra1 => MouseButton::Back,
        PointerButton::Extra2 => MouseButton::Forward,
    }
}

/// `None` for a key that games cannot use.
///
/// # Arguments
///
/// * `key` - The key, as egui calls it.
fn find_key(key: egui::Key) -> Option<Key> {
    /// The names that are the same on both sides, then the others.
    macro_rules! table {
        ($($same:ident)*; $($theirs:ident $ours:ident)*) => {
            match key {
                $(egui::Key::$same => Some(Key::$same),)*
                $(egui::Key::$theirs => Some(Key::$ours),)*
                _ => None,
            }
        };
    }
    table! {
        A B C D E F G H I J K L M N O P Q R S T U V W X Y Z
        Num0 Num1 Num2 Num3 Num4 Num5 Num6 Num7 Num8 Num9
        F1 F2 F3 F4 F5 F6 F7 F8 F9 F10 F11 F12
        Escape Tab CapsLock Space Enter Backspace
        Insert Delete Home End PageUp PageDown
        ShiftLeft ShiftRight ControlLeft ControlRight
        AltLeft AltRight SuperLeft SuperRight
        Minus Equals Backslash Semicolon Quote Comma Period Slash;
        ArrowUp Up ArrowDown Down ArrowLeft Left ArrowRight Right
        Backtick Backquote OpenBracket BracketLeft CloseBracket BracketRight
    }
}
