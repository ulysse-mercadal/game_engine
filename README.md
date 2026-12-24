# game_engine

Modular 3D game engine written in Rust, with a Blender-like editor as the goal.
Every feature is split in two plugins: the logic, and the panel that edits it.

## Build

Requires CMake 3.25+, Ninja and [rustup](https://rustup.rs). The Rust toolchain
and every dependency are pinned and fetched automatically.

```sh
cmake --preset dev
cmake --build --preset dev
ctest --preset dev
```

Format and lint checks run with `cmake --build --preset lint`.

## Branches

- `main`: stable releases
- `dev`: next release, every feature lands here first
- `feature/*`: one branch per feature, merged into `dev` through a pull request

## Layout

| Path | Content |
| --- | --- |
| `core/ecs` | Entity component system |
