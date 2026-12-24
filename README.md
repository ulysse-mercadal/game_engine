# game_engine

Modular 3D game engine written in Rust, with a Blender-like editor as the goal.
Every feature is split in two plugins: the logic, and the panel that edits it.

## Build

Requires CMake 3.25+, Ninja, [rustup](https://rustup.rs) 1.28+ and the system
linker (gcc or clang on Linux, Xcode command line tools on macOS, MSVC Build
Tools on Windows). The Rust toolchain and every dependency are pinned and
fetched automatically.

```sh
cmake --preset dev
cmake --build --preset dev
ctest --preset dev
```

Use the `release` preset for an optimized build. Once `dev` is configured,
`cmake --build --preset lint` checks format and lints.

## Branches

- `main`: stable releases
- `dev`: next release, every feature lands here first
- `feature/*`: one branch per feature, merged into `dev` through a pull request

## Layout

| Path | Content |
| --- | --- |
| `contracts/engine_api` | What logic plugins are written against |
| `core/ecs` | Entity component system |
| `core/engine` | World, schedule and plugin lifecycle |
| `core/plugin_host` | Loads plugins from shared libraries and hot reloads them |
| `tests` | Tests that need several built plugins |

## Plugins

A plugin is a `dylib` crate that implements `LogicPlugin` and ends with
`export_plugin!(MyPlugin)`. It only depends on `engine_api`, on `_types` crates and
on approved external libraries, never on another plugin. What two plugins share
goes in a `_types` crate.

A plugin declares in `register` everything it uses: components, resources, events
and extension points. The engine relies on it to refuse plugins built against
different versions of a type, which happens when a build stops halfway. The access
of a system already declares what it reads and writes. Adding a component, sending
an event or inserting a resource that was not declared stops the plugin with an
error.

Entities are linked with components too, such as `ChildOf(parent)`. The ECS keeps the
list of children, refuses cycles and removes the children along with their parent. A
plugin can define its own relations.

A tree of entities can be saved as a prefab and spawned many times. Instances follow
the changes of their prefab, except for the fields that were changed on them.

When a plugin is reloaded, its components keep their data, except the fields
marked `#[reflect(ignore)]`. Its resources start again from their initial value.

`tests/plugin_fixtures` has a complete example: a parent plugin with an extension
point, and a child that fills it.
