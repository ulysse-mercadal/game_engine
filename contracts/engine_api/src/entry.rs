use crate::plugin::LogicPlugin;

/// Identifies the compiler, the options and the contracts this code was built
/// with. Rust has no stable ABI, so a plugin only works with the exact same one.
pub const BUILD_ID: u64 = parse(env!("ENGINE_BUILD_ID"));

/// What a plugin library exports.
///
/// `build_id` comes first in a fixed layout: the host reads it before it trusts
/// anything else in the library.
#[repr(C)]
pub struct PluginEntry {
    pub build_id: u64,
    pub create: fn() -> Box<dyn LogicPlugin>,
}

impl PluginEntry {
    /// Name of the exported symbol, for a library built from `crate_name`.
    pub fn symbol(crate_name: &str) -> String {
        format!("engine_plugin_{crate_name}")
    }
}

/// Makes a type the plugin of its library. The type must implement
/// [`LogicPlugin`] and `Default`.
#[macro_export]
macro_rules! export_plugin {
    ($plugin:ty) => {
        // SAFETY: the name contains the crate's, so it is unique even when
        // several plugins are linked in the same executable.
        #[unsafe(export_name = concat!("engine_plugin_", env!("CARGO_CRATE_NAME")))]
        pub static ENGINE_PLUGIN: $crate::PluginEntry = $crate::PluginEntry {
            build_id: $crate::BUILD_ID,
            create: || ::std::boxed::Box::new(<$plugin as ::core::default::Default>::default()),
        };
    };
}

/// Runs at compile time, so that plugins embed the value they were built with.
const fn parse(digits: &str) -> u64 {
    let digits = digits.as_bytes();
    let mut value = 0;
    let mut i = 0;
    while i < digits.len() {
        value = value * 10 + (digits[i] - b'0') as u64;
        i += 1;
    }
    value
}
