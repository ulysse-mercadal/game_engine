use crate::game::Game;
use crate::keys;
use crate::screen::Screen;
use engine_api::{Cursor, Input, Mouse};
use gamepads::Gamepads;
use glam::Vec2;
use render_api::wgpu::Backends;
use std::error::Error;
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{
    DeviceEvent, DeviceId, ElementState, MouseScrollDelta, StartCause, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::PhysicalKey;
use winit::window::{CursorGrabMode, Window, WindowId};

const SIZE: LogicalSize<f64> = LogicalSize::new(1280.0, 720.0);
/// How long to wait before a new try when the window cannot show anything.
const HIDDEN_FRAME: Duration = Duration::from_millis(16);

/// Opens a window for the game, and returns when it is closed.
///
/// # Arguments
///
/// * `game` - The game.
/// * `backends` - The graphics APIs that can be used.
///
/// # Errors
///
/// Fails if the window cannot be opened, or if nothing can be drawn in it.
pub fn run(game: Game, backends: Backends) -> Result<(), Box<dyn Error>> {
    let events = EventLoop::new()?;
    let gamepads = Gamepads::new();
    if let Err(error) = &gamepads {
        eprintln!("the gamepads cannot be read: {error}");
    }
    let mut player = Player {
        game,
        gamepads: gamepads.ok(),
        backends,
        opened: None,
        last_frame: Instant::now(),
        told: Vec::new(),
        failure: None,
    };
    events.run_app(&mut player)?;
    player.failure.map_or(Ok(()), Err)
}

struct Player {
    game: Game,
    /// `None` if they cannot be read.
    gamepads: Option<Gamepads>,
    backends: Backends,
    /// `None` until the system is ready.
    opened: Option<Opened>,
    last_frame: Instant,
    /// Problems of the last frame, to tell them only once.
    told: Vec<String>,
    /// Why the window could not be opened.
    failure: Option<Box<dyn Error>>,
}

struct Opened {
    /// Dropped before the window it draws in.
    screen: Screen,
    window: Arc<Window>,
    is_captured: bool,
}

impl ApplicationHandler for Player {
    fn new_events(&mut self, _: &ActiveEventLoop, cause: StartCause) {
        if let (StartCause::ResumeTimeReached { .. }, Some(opened)) = (cause, &self.opened) {
            opened.window.request_redraw();
        }
    }

    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.opened.is_some() {
            return;
        }
        match self.open(events) {
            Ok(opened) => {
                opened.window.request_redraw();
                self.opened = Some(opened);
                self.last_frame = Instant::now();
            }
            Err(error) => {
                self.failure = Some(error);
                events.exit();
            }
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(opened) = &mut self.opened else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::Resized(size) => opened.screen.resize(size),
            WindowEvent::RedrawRequested => self.run_frame(events),
            event => {
                let size = opened.window.inner_size();
                let size = Vec2::new(size.width as f32, size.height as f32);
                let scale = opened.window.scale_factor();
                read(&event, size, scale, &mut self.game.engine.input());
            }
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        let is_here = |opened: &Opened| opened.window.has_focus();
        if let DeviceEvent::MouseMotion { delta: (x, y) } = event
            && self.opened.as_ref().is_some_and(is_here)
        {
            self.game.engine.input().mouse.motion += Vec2::new(x as f32, y as f32);
        }
    }
}

impl Player {
    /// Opens the window, ready to draw the game.
    ///
    /// # Arguments
    ///
    /// * `events` - What opens windows.
    fn open(&self, events: &ActiveEventLoop) -> Result<Opened, Box<dyn Error>> {
        let attributes = Window::default_attributes()
            .with_title(self.game.project.name())
            .with_inner_size(SIZE);
        let window = Arc::new(events.create_window(attributes)?);
        let display = events.owned_display_handle();
        let mut screen = Screen::new(window.clone(), display, self.backends)?;
        screen.load(&self.game.project, self.game.engine.world())?;
        Ok(Opened {
            screen,
            window,
            is_captured: false,
        })
    }

    /// Runs and draws one frame. A problem of the drawing is only told once as long as
    /// it stays.
    ///
    /// # Arguments
    ///
    /// * `events` - What decides when the next frame is.
    fn run_frame(&mut self, events: &ActiveEventLoop) {
        let now = Instant::now();
        let delta = now - std::mem::replace(&mut self.last_frame, now);
        self.read_gamepads();
        for problem in self.game.update(delta) {
            eprintln!("{problem}");
        }
        let Some(opened) = &mut self.opened else {
            return;
        };
        let cursor = self.game.engine.world().resource::<Cursor>();
        let captured = opened.capture_cursor(cursor.is_some_and(|cursor| cursor.is_captured));
        let drawn = opened.screen.draw(self.game.engine.world(), &opened.window);
        match drawn {
            Some(_) => {
                events.set_control_flow(ControlFlow::Wait);
                opened.window.request_redraw();
            }
            None => events.set_control_flow(ControlFlow::wait_duration(HIDDEN_FRAME)),
        }
        let mut problems = drawn.unwrap_or_default();
        problems.extend(captured.err());
        for problem in problems.iter().filter(|it| !self.told.contains(it)) {
            eprintln!("{problem}");
        }
        self.told = problems;
    }

    fn read_gamepads(&mut self) {
        let is_here = |opened: &Opened| opened.window.has_focus();
        let is_here = self.opened.as_ref().is_some_and(is_here);
        match &mut self.gamepads {
            Some(gamepads) if is_here => gamepads.read(&mut self.game.engine.input()),
            Some(gamepads) => gamepads.skip(),
            None => {}
        }
    }
}

impl Opened {
    /// Keeps the cursor in the window, or lets it go. This is tried again at each frame
    /// while the system refuses. A window that does not have the focus lets it go,
    /// because another one needs it. There are two ways to capture it, because some
    /// systems only know the second one.
    ///
    /// # Arguments
    ///
    /// * `is_asked` - Whether the game wants it.
    fn capture_cursor(&mut self, is_asked: bool) -> Result<(), String> {
        let is_captured = is_asked && self.window.has_focus();
        if is_captured == self.is_captured {
            return Ok(());
        }
        let grab = |mode| self.window.set_cursor_grab(mode);
        let result = match is_captured {
            true => grab(CursorGrabMode::Locked).or_else(|_| grab(CursorGrabMode::Confined)),
            false => grab(CursorGrabMode::None),
        };
        result.map_err(|error| format!("the cursor cannot be captured: {error}"))?;
        self.window.set_cursor_visible(!is_captured);
        self.is_captured = is_captured;
        Ok(())
    }
}

/// Puts what happened in the input of a game. Keys that were already down when the
/// window got the focus are not for the game. The window counts how far the content scrolls to the right, which is to the
/// left for the game.
///
/// # Arguments
///
/// * `event` - What happened.
/// * `size` - The size of the window, in pixels.
/// * `scale` - How many pixels there are for each point of the display.
/// * `input` - The input of the game.
fn read(event: &WindowEvent, size: Vec2, scale: f64, input: &mut Input) {
    match event {
        WindowEvent::Focused(false) => input.release_all(),
        WindowEvent::KeyboardInput {
            event,
            is_synthetic,
            ..
        } if !is_synthetic || event.state == ElementState::Released => {
            let PhysicalKey::Code(code) = event.physical_key else {
                return;
            };
            if let Some(key) = keys::find_key(code) {
                match event.state {
                    ElementState::Pressed => input.keys.press(key),
                    ElementState::Released => input.keys.release(key),
                }
            }
        }
        WindowEvent::CursorMoved {
            position: PhysicalPosition { x, y },
            ..
        } => {
            let place = Vec2::new(*x as f32, *y as f32) / size;
            let is_inside = place.cmpge(Vec2::ZERO).all() && place.cmple(Vec2::ONE).all();
            input.mouse.position = is_inside.then_some(place);
        }
        WindowEvent::CursorLeft { .. } => input.mouse.position = None,
        WindowEvent::MouseInput { state, button, .. } => {
            if let Some(button) = keys::find_button(*button) {
                match state {
                    ElementState::Pressed => input.mouse.buttons.press(button),
                    ElementState::Released => input.mouse.buttons.release(button),
                }
            }
        }
        WindowEvent::MouseWheel { delta, .. } => {
            input.mouse.scroll += match delta {
                MouseScrollDelta::LineDelta(x, y) => Vec2::new(-x, *y),
                MouseScrollDelta::PixelDelta(delta) => {
                    let points = delta.to_logical::<f32>(scale);
                    Vec2::new(-points.x, points.y) / Mouse::LINE
                }
            };
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::event::TouchPhase;

    #[test]
    fn the_mouse_has_no_place_outside_the_window() {
        let mut input = Input::default();
        let mut place = |x, y| {
            let event = WindowEvent::CursorMoved {
                device_id: DeviceId::dummy(),
                position: PhysicalPosition::new(x, y),
            };
            read(&event, Vec2::new(200.0, 100.0), 1.0, &mut input);
            input.mouse.position
        };
        assert_eq!(place(50.0, 50.0), Some(Vec2::new(0.25, 0.5)));
        assert_eq!(place(-1.0, 50.0), None);
        assert_eq!(place(50.0, 101.0), None);
    }

    /// What the game reads when the wheel or the fingers move, on a screen where everything is twice as large.
    ///
    /// # Arguments
    ///
    /// * `delta` - How far they move.
    fn scrolled(delta: MouseScrollDelta) -> Vec2 {
        let mut input = Input::default();
        let event = WindowEvent::MouseWheel {
            device_id: DeviceId::dummy(),
            delta,
            phase: TouchPhase::Moved,
        };
        read(&event, Vec2::new(200.0, 100.0), 2.0, &mut input);
        input.mouse.scroll
    }

    /// The system counts how far the content moves to the right.
    #[test]
    fn a_scroll_to_the_right_is_positive() {
        let lines = scrolled(MouseScrollDelta::LineDelta(-1.0, 1.0));
        assert_eq!(lines, Vec2::ONE);
    }

    #[test]
    fn a_large_display_does_not_scroll_faster() {
        let line = f64::from(Mouse::LINE) * 2.0;
        let pixels = MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, line));
        assert_eq!(scrolled(pixels).y, 1.0);
    }
}
