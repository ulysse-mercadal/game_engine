use crate::file_picker::SystemPicker;
use crate::keypad::{Presses, WithKeypad};
use crate::thumbnails::Folder;
use crate::{Editor, Libraries, Preferences, Project, Workspaces};
use editor_api::Level;
use editor_api::egui::{Context, RawInput, Ui, ViewportBuilder};
use editor_api::ui_kit::set_language;
use eframe::{App, CreationContext, NativeOptions, Storage};
use egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
use log::{LevelFilter, Log, Metadata, Record};
use render::Gpu;
use render_api::wgpu::Backends;
use std::env::{home_dir, var_os};
use std::error::Error;
use std::fmt::Display;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::event_loop::EventLoop;

const NAME: &str = "game_engine editor";
/// The version changes with what is saved.
const LAYOUT: &str = "layout.3";
const PREFERENCES: &str = "preferences";
/// How often to look for plugins that were built again.
const RELOAD_PERIOD: Duration = Duration::from_millis(500);

/// Opens the window, and returns when it is closed.
///
/// # Arguments
///
/// * `project` - The project.
/// * `libraries` - Where its plugins are.
/// * `backends` - What can be used to talk to the graphics card.
///
/// # Errors
///
/// Fails if the system has no window to give. The program stops by itself if the editor cannot start, and once the
/// window is closed.
pub fn run(project: Project, libraries: &Path, backends: Backends) -> eframe::Result {
    let options = NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([900.0, 560.0]),
        wgpu_options: WgpuConfiguration {
            wgpu_setup: setup(backends),
            ..WgpuConfiguration::default()
        },
        ..NativeOptions::default()
    };
    let libraries = libraries.to_owned();
    let presses = Presses::default();
    let marked = presses.clone();
    let create = move |context: &CreationContext| {
        let window = Window::new(&project, &libraries, context, marked);
        let window = window.unwrap_or_else(|error| fail(&error));
        Ok(Box::new(window) as Box<dyn App>)
    };
    if log::set_logger(&ErrorsOnly).is_ok() {
        log::set_max_level(LevelFilter::Error);
    }
    let event_loop = EventLoop::with_user_event().build()?;
    let window = eframe::create_native(NAME, options, Box::new(create), &event_loop);
    event_loop.run_app(&mut WithKeypad { window, presses })?;
    Ok(())
}

/// Tells why the editor cannot start, and stops: eframe would stop without a word, as if all went well.
///
/// # Arguments
///
/// * `error` - What went wrong.
fn fail(error: &impl Display) -> ! {
    eprintln!("{error}");
    std::process::exit(1)
}

/// Writes the errors of the libraries that open the window, such as when the graphics card does not answer.
struct ErrorsOnly;

impl Log for ErrorsOnly {
    fn enabled(&self, about: &Metadata) -> bool {
        about.level() == log::Level::Error
    }

    fn log(&self, record: &Record) {
        if self.enabled(record.metadata()) {
            eprintln!("{}", record.args());
        }
    }

    fn flush(&self) {}
}

/// How to open the graphics card.
///
/// # Arguments
///
/// * `backends` - What can be used to talk to the graphics card.
fn setup(backends: Backends) -> WgpuSetup {
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends = backends;
    setup.device_descriptor = Arc::new(Gpu::descriptor);
    setup.into()
}

/// Where the system wants what a program can make again.
fn pictures() -> Option<PathBuf> {
    let folder = |name| {
        var_os(name)
            .map(PathBuf::from)
            .filter(|it| it.is_absolute())
    };
    let home = |inside| home_dir().map(|home| home.join(inside));
    let folder = if cfg!(windows) {
        folder("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        home("Library/Caches")
    } else {
        folder("XDG_CACHE_HOME").or_else(|| home(".cache"))
    };
    Some(folder?.join("game_engine/thumbnails"))
}

struct Window {
    editor: Editor,
    libraries: Libraries,
    last_reload: Instant,
    picker: SystemPicker,
    presses: Presses,
    #[cfg(target_os = "macos")]
    menu: crate::native_menu::NativeMenu,
}

impl Window {
    /// Starts the editor. The language comes first, before anything can fail with a
    /// message.
    ///
    /// # Arguments
    ///
    /// * `project` - The project.
    /// * `libraries` - Where its plugins are.
    /// * `context` - What the system gives to the window.
    /// * `presses` - What is pressed on the numeric keypad.
    fn new(
        project: &Project,
        libraries: &Path,
        context: &CreationContext,
        presses: Presses,
    ) -> Result<Self, Box<dyn Error + Send + Sync>> {
        let preferences = context.storage;
        let preferences =
            preferences.and_then(|it| eframe::get_value::<Preferences>(it, PREFERENCES));
        let preferences = preferences.unwrap_or_default();
        set_language(preferences.language());
        let mut editor = Editor::new(project);
        editor.preferences = preferences;
        editor.use_gamepads();
        editor.has_system_menu = cfg!(target_os = "macos");
        let gpu = context.wgpu_render_state.clone();
        let ready = editor.use_gpu(project, gpu.ok_or("the window has no graphics card")?);
        if let Some(path) = pictures() {
            editor.keep_thumbnails(Folder {
                path,
                assets: project.folder.clone(),
                libraries: libraries.to_owned(),
            });
        }
        let libraries = Libraries::load(libraries, project, &mut editor)?;
        let opened = editor.open_scene(&project.settings.scene);
        for error in [ready, opened].into_iter().filter_map(Result::err) {
            let text = error.to_string();
            editor.messages.add(Level::Error, "project", text);
        }
        if let Some(storage) = context.storage {
            let layout = eframe::get_value::<Workspaces>(storage, LAYOUT);
            editor.workspaces = layout.unwrap_or_default().repaired();
        }
        Ok(Self {
            editor,
            libraries,
            last_reload: Instant::now(),
            picker: SystemPicker::default(),
            presses,
            #[cfg(target_os = "macos")]
            menu: crate::native_menu::NativeMenu::new(&context.egui_ctx),
        })
    }
}

impl App for Window {
    fn raw_input_hook(&mut self, _: &Context, input: &mut RawInput) {
        self.presses.mark(&mut input.events);
        self.editor.hold_cursor(&mut input.events);
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        if self.last_reload.elapsed() >= RELOAD_PERIOD {
            self.last_reload = Instant::now();
            self.libraries.reload_changed(&mut self.editor);
        }
        #[cfg(target_os = "macos")]
        self.menu.update(&mut self.editor, ui.ctx());
        self.editor.ui(ui);
        self.picker.update(self.editor.files(), ui.ctx(), frame);
        ui.request_repaint_after(RELOAD_PERIOD);
    }

    fn save(&mut self, storage: &mut dyn Storage) {
        eframe::set_value(storage, LAYOUT, &self.editor.workspaces);
        eframe::set_value(storage, PREFERENCES, &self.editor.preferences);
    }
}
