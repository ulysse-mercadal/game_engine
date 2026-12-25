# Coding style

In the spirit of the Epitech style, for Rust: short functions that do one thing, code that
reads without comments, and everything documented. There is no header at the top of files,
and no fixed limit on the length of lines and functions.

A rule marked ✔ is checked by the tests (see [Checking](#checking)). The others are for reviews.

## Functions

- A function does one thing, that its name tells. When a part of it needs an explanation, it
  becomes a function with a name.
- ✔ At most 3 conditions and loops inside each other. Return early, or split.
- A function with many arguments probably lacks a type. Group those that go together.
- Functions that change something and functions that answer a question are apart.

## Documentation

- ✔ Every public function has a `///` that says what it does. So does every private function
  that takes arguments.
- ✔ Every argument is described in a section `# Arguments`, in the order of the declaration.
  `self` is left out. This is the `@param` of other languages.
- ✔ A public function that returns a `Result` says when it fails in a section `# Errors`.
- A function that can panic says when in `# Panics`. An `unsafe` function says what its caller
  must ensure in `# Safety`.
- What a function returns is in its first sentence.
- The methods of a trait are documented in the trait, not in each implementation.
- Say what the type does not: the unit, the range, what happens to an empty list. Not "the
  name" for `name`, but the name of what.

````rust
/// Moves an object, and returns where it is now.
///
/// # Arguments
///
/// * `object` - What to move, with its children.
/// * `offset` - How far, in meters.
///
/// # Errors
///
/// Fails if the object is locked.
pub fn translate(object: &mut Object, offset: Vec3) -> Result<Vec3, Locked> {
````

## Comments

- ✔ No comment in the code. A better name or a smaller function replaces the ones that say
  what the code does. The ones that say why go in the documentation of the function.
- ✔ The only exception is `// SAFETY:` in front of `unsafe`, which Clippy asks for.

## Shaders

- ✔ The rules are almost the same in WGSL: `///` above every function, even without
  arguments, no comment inside, and at most 3 conditions and loops inside each other.
- The arguments of `@vertex`, `@fragment` and `@compute` functions are not described: no
  function of the shader gives them, they come from the pipeline.

## Names

- `snake_case` for functions, variables and files, `CamelCase` for types, `UPPER_CASE` for
  constants.
- Whole words, in English. A boolean reads as a question: `is_visible`, `has_shadow`.
- A number with a meaning is a constant with a name.

## Files

- A file is about one thing. When it needs sections, it becomes a folder.
- What is private stays private: `pub` only for what other crates use, `pub(crate)` for the
  rest.
- No global state that changes. Data goes through arguments, or through the world of the ECS.
- Nothing about one plugin is written in another one, or in the engine.

## Format

`cargo fmt` decides, and Clippy has no warning. `cmake --build --preset lint` checks both.

## Checking

```sh
cargo run -p coding_style -- features/light core/ecs/src/event.rs
```

It lists what to change in these files and folders. The tests check every Rust file and every
shader of the project.
