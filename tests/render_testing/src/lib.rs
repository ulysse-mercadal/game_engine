//! Graphics cards and reference images for tests.

#[cfg(windows)]
mod crashes;
mod images;

pub use images::compare;

use render::Gpu;
use render_api::wgpu::Backends;
use std::sync::{LazyLock, Mutex, PoisonError};

/// The machine seen through each graphics API that works here.
///
/// Every test of a program shares them, as a game would. Some versions of the Vulkan
/// loader crash when a thread opens Vulkan while another one uses it.
///
/// Direct3D 12 is the exception: two threads, so two tests, never have the same device
/// at the same time. Before version 31, wgpu frees a compiled shader too early when
/// several threads create pipelines from it on the same device:
/// <https://github.com/gfx-rs/wgpu/pull/10805>.
///
/// # Panics
///
/// The APIs listed in `ENGINE_TEST_BACKENDS` must work, so that the CI notices when
/// it loses one. At least one API must work.
pub fn all() -> &'static [Gpu] {
    thread_local! {
        static LOAN: Loan = Loan::new();
    }
    LOAN.with(|loan| loan.gpus)
}

/// One of them, for tests that do not depend on the API.
pub fn any() -> &'static Gpu {
    &all()[0]
}

/// The graphics cards of a thread, that another one takes when it ends.
///
/// A device for each test would use all the memory of a machine without a graphics card.
struct Loan {
    gpus: &'static [Gpu],
}

/// Those that no thread uses.
static FREE: Mutex<Vec<&'static [Gpu]>> = Mutex::new(Vec::new());

impl Loan {
    fn new() -> Self {
        let free = FREE.lock().unwrap_or_else(PoisonError::into_inner).pop();
        let gpus = free.unwrap_or_else(|| Box::leak(open().into_boxed_slice()));
        Self { gpus }
    }
}

impl Drop for Loan {
    fn drop(&mut self) {
        let mut free = FREE.lock().unwrap_or_else(PoisonError::into_inner);
        free.push(self.gpus);
    }
}

fn open() -> Vec<Gpu> {
    #[cfg(windows)]
    if std::env::var_os("ENGINE_KEEP_CRASHES").is_some() {
        crashes::keep();
    }
    let required = std::env::var("ENGINE_TEST_BACKENDS").unwrap_or_default();
    let required = Backends::from_comma_list(&required);
    let known = [
        Backends::VULKAN,
        Backends::METAL,
        Backends::DX12,
        Backends::GL,
    ];
    let mut gpus = Vec::new();
    for backend in known {
        match open_or_share(backend) {
            Ok(gpu) => gpus.push(gpu),
            Err(error) => assert!(!required.contains(backend), "{error}"),
        }
    }
    assert!(!gpus.is_empty(), "no graphics API works on this machine");
    gpus
}

/// A new device for Direct3D 12, and the one of the whole program for the others.
///
/// # Arguments
///
/// * `backend` - A single API.
fn open_or_share(backend: Backends) -> Result<Gpu, String> {
    static VULKAN: LazyLock<Result<Gpu, String>> = LazyLock::new(|| headless(Backends::VULKAN));
    static METAL: LazyLock<Result<Gpu, String>> = LazyLock::new(|| headless(Backends::METAL));
    static GL: LazyLock<Result<Gpu, String>> = LazyLock::new(|| headless(Backends::GL));
    match backend {
        Backends::VULKAN => VULKAN.clone(),
        Backends::METAL => METAL.clone(),
        Backends::GL => GL.clone(),
        _ => headless(backend),
    }
}

/// Opens an API without a window.
///
/// # Arguments
///
/// * `backend` - A single API.
fn headless(backend: Backends) -> Result<Gpu, String> {
    Gpu::headless(backend).map_err(|error| error.to_string())
}

#[cfg(test)]
mod crash_test {
    #[test]
    fn crash_on_purpose() {
        super::any();
        // SAFETY: none, this is a crash.
        unsafe { std::ptr::write_volatile(8 as *mut u8, 0) }
    }
}
