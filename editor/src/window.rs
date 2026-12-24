use crate::{Editor, Layout, Libraries, Project};
use editor_api::egui::{Ui, ViewportBuilder};
use eframe::{App, CreationContext, NativeOptions, Storage};
use egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
use render::Gpu;
use render_api::wgpu::Backends;
use std::error::Error;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

const NAME: &str = "game_engine editor";
const LAYOUT: &str = "layout";
/// How often to look for plugins that were built again.
const RELOAD_PERIOD: Duration = Duration::from_millis(500);

/// Opens the window and returns when it is closed. `libraries` is where the plugins are.
pub fn run(project: Project, libraries: &Path, backends: Backends) -> eframe::Result {
    let options = NativeOptions {
        viewport: ViewportBuilder::default().with_inner_size([1440.0, 900.0]),
        wgpu_options: WgpuConfiguration {
            wgpu_setup: setup(backends),
            ..WgpuConfiguration::default()
        },
        ..NativeOptions::default()
    };
    let libraries = libraries.to_owned();
    let create = move |context: &CreationContext| {
        let window = Window::new(&project, &libraries, context)?;
        Ok(Box::new(window) as Box<dyn App>)
    };
    eframe::run_native(NAME, options, Box::new(create))
}

fn setup(backends: Backends) -> WgpuSetup {
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends = backends;
    setup.device_descriptor = Arc::new(Gpu::descriptor);
    setup.into()
}

struct Window {
    editor: Editor,
    libraries: Libraries,
    last_reload: Instant,
}

impl Window {
    fn new(
        project: &Project,
        libraries: &Path,
        context: &CreationContext,
    ) -> Result<Self, Box<dyn Error + Send + Sync>> {
        let mut editor = Editor::new(project);
        let gpu = context.wgpu_render_state.clone();
        let ready = editor.use_gpu(project, gpu.ok_or("the window has no graphics card")?);
        let libraries = Libraries::load(libraries, project, &mut editor)?;
        let opened = editor.open_scene(project);
        for error in [ready, opened].into_iter().filter_map(Result::err) {
            editor.messages.add(error.to_string());
        }
        let saved = context.storage;
        let saved = saved.and_then(|storage| eframe::get_value::<Layout>(storage, LAYOUT));
        editor.layout = saved.unwrap_or_default();
        Ok(Self {
            editor,
            libraries,
            last_reload: Instant::now(),
        })
    }
}

impl App for Window {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        if self.last_reload.elapsed() >= RELOAD_PERIOD {
            self.last_reload = Instant::now();
            self.libraries.reload_changed(&mut self.editor);
        }
        self.editor.ui(ui);
        ui.request_repaint_after(RELOAD_PERIOD);
    }

    fn save(&mut self, storage: &mut dyn Storage) {
        eframe::set_value(storage, LAYOUT, &self.editor.layout);
    }
}
