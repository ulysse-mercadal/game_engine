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
| `core/ecs` | Entity component system |
