use crate::plugin::LogicPlugin;

/// Changes each time this crate is compiled, which happens whenever the
/// compiler, its options, the contracts or their dependencies change. Rust has no
/// stable ABI, so a plugin only works with the exact same build.
pub const BUILD_ID: u64 = ecs::unique_token!();

/// What a plugin library exports.
///
/// `build_id` comes first in a fixed layout: the host reads it before it trusts
/// anything else in the library. `P` is what the host installs: other contracts, such
/// as the one of the editor, have their own.
#[repr(C)]
pub struct PluginEntry<P: ?Sized + 'static = dyn LogicPlugin> {
    pub build_id: u64,
    pub create: fn() -> Box<P>,
}

impl PluginEntry {
    /// Name of the exported symbol, for a library built from `crate_name`.
    ///
    /// # Arguments
    ///
    /// * `crate_name` - Name of the crate of the plugin as the compiler knows it, with `_` instead of `-`.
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
