//! Pretends to be a plugin left over from another version of the engine.

use engine_api::PluginEntry;

// SAFETY: the name is the one of this crate, so nothing else defines it.
#[unsafe(export_name = "engine_plugin_fixture_other_build")]
pub static ENGINE_PLUGIN: PluginEntry = PluginEntry {
    build_id: engine_api::BUILD_ID ^ 1,
    create: || unreachable!("the host checks the build id first"),
};
