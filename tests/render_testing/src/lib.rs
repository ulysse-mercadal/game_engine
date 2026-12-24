//! Graphics cards and reference images for tests.

mod images;

pub use images::compare;

use render::Gpu;
use render_api::wgpu::Backends;
use std::sync::LazyLock;

/// The machine seen through each graphics API that works here.
///
/// Every test of a program shares them, as a game would. Some versions of the Vulkan
/// loader crash when a thread opens Vulkan while another one uses it.
///
/// The APIs listed in `ENGINE_TEST_BACKENDS` must work, so that the CI notices when
/// it loses one.
pub fn all() -> &'static [Gpu] {
    static GPUS: LazyLock<Vec<Gpu>> = LazyLock::new(open);
    &GPUS
}

/// One of them, for tests that do not depend on the API.
pub fn any() -> &'static Gpu {
    &all()[0]
}

fn open() -> Vec<Gpu> {
    let required = std::env::var("ENGINE_TEST_BACKENDS").unwrap_or_default();
    let required = Backends::from_comma_list(&required);
    let known = [
        Backends::VULKAN,
        Backends::METAL,
        Backends::DX12,
        Backends::GL,
    ];
    let opened = known.map(|backend| (backend, Gpu::headless(backend)));
    let mut gpus = Vec::new();
    for (backend, gpu) in opened {
        match gpu {
            Ok(gpu) => gpus.push(gpu),
            Err(error) => assert!(!required.contains(backend), "{error}"),
        }
    }
    assert!(!gpus.is_empty(), "no graphics API works on this machine");
    gpus
}
