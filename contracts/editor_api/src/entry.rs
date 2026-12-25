/// Same as [`engine_api::BUILD_ID`], for panels.
pub const BUILD_ID: u64 = engine_api::ecs::unique_token!();

/// Name of the [`PluginEntry`](engine_api::PluginEntry) that the library of a plugin
/// exports.
///
/// # Arguments
///
/// * `crate_name` - The crate that the library is built from.
pub fn symbol(crate_name: &str) -> String {
    format!("editor_plugin_{crate_name}")
}

/// Makes a type the plugin of its library. The type must implement
/// [`EditorPlugin`](crate::EditorPlugin) and `Default`.
#[macro_export]
macro_rules! export_editor_plugin {
    ($plugin:ty) => {
        // SAFETY: the name contains the crate's, so it is unique even when
        // several plugins are linked in the same executable.
        #[unsafe(export_name = concat!("editor_plugin_", env!("CARGO_CRATE_NAME")))]
        pub static EDITOR_PLUGIN: $crate::engine_api::PluginEntry<dyn $crate::EditorPlugin> =
            $crate::engine_api::PluginEntry {
                build_id: $crate::BUILD_ID,
                create: || ::std::boxed::Box::new(<$plugin as ::core::default::Default>::default()),
            };
    };
}
