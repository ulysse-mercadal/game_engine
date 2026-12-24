use crate::game::Game;
use crate::keys;
use crate::screen::Screen;
use engine_api::{Cursor, Input};
use gamepads::Gamepads;
use glam::Vec2;
use render_api::wgpu::Backends;
use std::error::Error;
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::PhysicalKey;
use winit::window::{CursorGrabMode, Window, WindowId};

const SIZE: LogicalSize<f64> = LogicalSize::new(1280.0, 720.0);
/// Pixels of a wheel that count for one line.
const LINE: f32 = 50.0;

/// Opens a window for the game, and returns when it is closed.
pub fn run(game: Game, backends: Backends) -> Result<(), Box<dyn Error>> {
    let events = EventLoop::new()?;
    events.set_control_flow(ControlFlow::Poll);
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
    /// Problems of the last image, to tell them only once.
    told: Vec<String>,
    /// Why the window could not be opened.
    failure: Option<Box<dyn Error>>,
}

struct Opened {
    // Dropped before the window it draws in.
    screen: Screen,
    window: Arc<Window>,
    is_captured: bool,
}

impl ApplicationHandler for Player {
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
            WindowEvent::RedrawRequested => self.run_frame(),
            event => {
                let size = opened.window.inner_size();
                let size = Vec2::new(size.width as f32, size.height as f32);
                read(&event, size, &mut self.game.engine.input());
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

    fn run_frame(&mut self) {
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
        opened.capture_cursor(cursor.is_some_and(|cursor| cursor.is_captured));
        let problems = opened.screen.draw(self.game.engine.world());
        for problem in problems.iter().filter(|it| !self.told.contains(it)) {
            eprintln!("{problem}");
        }
        self.told = problems;
        opened.window.request_redraw();
    }
}

impl Player {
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
    fn capture_cursor(&mut self, is_asked: bool) {
        // Another window needs it.
        let is_captured = is_asked && self.window.has_focus();
        if is_captured == self.is_captured {
            return;
        }
        let grab = |mode| self.window.set_cursor_grab(mode);
        let result = match is_captured {
            // Some systems only know the second one.
            true => grab(CursorGrabMode::Locked).or_else(|_| grab(CursorGrabMode::Confined)),
            false => grab(CursorGrabMode::None),
        };
        if let Err(error) = result {
            eprintln!("the cursor cannot be captured: {error}");
        }
        self.window.set_cursor_visible(!is_captured);
        self.is_captured = is_captured;
    }
}

/// Puts what happened in the input of a game shown in a window of this size.
fn read(event: &WindowEvent, size: Vec2, input: &mut Input) {
    match event {
        WindowEvent::Focused(false) => input.release_all(),
        WindowEvent::KeyboardInput { event, .. } => {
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
        } => input.mouse.position = Some(Vec2::new(*x as f32, *y as f32) / size),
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
                MouseScrollDelta::LineDelta(x, y) => Vec2::new(*x, *y),
                MouseScrollDelta::PixelDelta(delta) => {
                    Vec2::new(delta.x as f32, delta.y as f32) / LINE
                }
            };
        }
        _ => {}
    }
}
