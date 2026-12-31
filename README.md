# game_engine

Modular 3D game engine written in Rust, with a Blender-like editor as the goal.
Every feature is split in two plugins: the logic, and the panel that edits it.

## Build

Requires CMake 3.25+, Ninja, [rustup](https://rustup.rs) 1.28+ and the system
linker (gcc or clang on Linux, Xcode command line tools on macOS, MSVC Build
Tools on Windows). The Rust toolchain and every dependency are pinned and
fetched automatically.

On Linux, reading gamepads needs `pkg-config` and the development files of `libudev`:
`systemd-devel` on Fedora, `libudev-dev` on Debian and Ubuntu.

```sh
cmake --preset dev
cmake --build --preset dev
ctest --preset dev
```

Use the `release` preset for an optimized build. Once `dev` is configured,
`cmake --build --preset lint` checks the format, the lints and the documentation.

The rules for the code are in [CODING_STYLE.md](CODING_STYLE.md), and `cargo run -p coding_style -- .`
lists what does not follow them.

## Branches

- `main`: stable releases
- `dev`: next release, every feature lands here first
- `feature/*`: one branch per feature, merged into `dev` through a pull request

## Checks

GitHub runs every check on each pull request, so nothing has to be run by hand before a merge.
`CI passed` is green once all the others are.

| Check | What it does |
| --- | --- |
| Lint | Format, Clippy, and the links of the documentation |
| Linux, Windows | Builds the engine and runs all the tests, which include the coding style and who depends on whom |
| macOS (compile only) | Compiles for macOS. The tests run there once in `dev`, and before `main` |
| Miri | Looks for undefined behavior in the ECS, when it changes |

GitHub sometimes has no macOS machine left and gives up after 15 minutes. "Re-run failed jobs" on
the page of the run asks for another one.

Each push to `dev` saves what it builds, and the next runs only build what changed since.

## Packages

Once the checks of a push are green, GitHub builds the engine for each system and publishes it in the
[releases](https://github.com/ulysse-mercadal/game_engine/releases).

| Push to | What it publishes |
| --- | --- |
| `dev` | The next candidate, such as `0.2.0-rc.1` then `0.2.0-rc.2`, as a pre-release |
| `main` | The version, such as `0.2.0` |

The version is the one of `Cargo.toml` until it is released. Then the minor number goes up by itself, and
writing a higher version in `Cargo.toml` chooses another one.

| System | File | To install it |
| --- | --- | --- |
| Linux | `.AppImage` | Make it executable, then open it |
| Linux | `.flatpak` | `flatpak install --user <file>` |
| Windows | `.zip` | Extract it, then open `editor.exe`. Windows warns that it does not know who made it |
| macOS, with an Apple chip | `.dmg` | Drag it in `Applications`, then run `xattr -dr com.apple.quarantine "/Applications/Game Engine.app"`, because Apple did not check it |

An installed editor opens its own copy of the project in `assets`, in the folder of the user:
`~/.local/share/game_engine/first_game` on Linux, `~/Library/Application Support` on macOS and `%APPDATA%` on
Windows. A Flatpak has it in `~/.var/app`. A new version updates the files that the user did not change.

`packaging` has what makes the files, and `cmake --install build/release --prefix <folder>` gives an installed engine
without a package.

## Layout

| Path | Content |
| --- | --- |
| `contracts/engine_api` | What logic plugins are written against |
| `contracts/render_api` | What plugins that draw are written against |
| `contracts/editor_api` | What the panels of the editor are written against |
| `contracts/ui_kit` | Colors, fonts, icons and controls that every panel uses |
| `core/ecs` | Entity component system |
| `core/engine` | World, schedule and plugin lifecycle |
| `core/gamepads` | Reads the gamepads for the programs that run a game |
| `core/plugin_host` | Loads plugins from shared libraries and hot reloads them |
| `core/project` | A game on the disk: its plugins, its scene and its pipeline |
| `core/render` | Checks and runs render pipelines |
| `editor` | The editor, and its window |
| `player` | Runs a game without the editor |
| `features` | Plugins of the engine, one folder per feature |
| `tests` | Tests that need several built plugins, and tools for tests |
| `tools` | Programs for developers |
| `packaging` | What makes the files that users install |

## Plugins

A plugin is a `cdylib` crate that implements `LogicPlugin` and ends with
`export_plugin!(MyPlugin)`. It only depends on `engine_api`, on `_types` crates and
on approved external libraries, never on another plugin. What two plugins share
goes in a `_types` crate. What passes read on the GPU goes apart, in a `_render_types`
crate, so that the code of a game does not depend on the renderer. `tests/architecture`
checks which crate depends on which.

`engine_api::ecs` holds what plugins may use of the ECS. The calls that run a world, such
as flushing or snapshots, are in `ecs::Host`, for crates that depend on `ecs` directly.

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

Systems also run while a scene is edited, for objects to follow what the user does. The
rules of a game are for `only_in_game()` systems, which wait for the game to start. What
it counts, such as a score, is a `game_resource`: it starts from its first value again
with each game. What the player does is in the resource `Input`.

`tests/plugin_fixtures` has a complete example: a parent plugin with an extension
point, and a child that fills it.

## Editor

```sh
build/dev/cargo/debug/editor
```

It opens the project in `assets`, or another folder given as an argument. A project is a
folder with a file `project.json`, which lists its plugins, its pipeline and its start
scene. Plugins that only the editor needs, such as the grid, are in `editor_logic`. `--backend vulkan`, `metal`, `dx12` or `gl` chooses the graphics API. On Linux,
the window needs the library `xkbcommon-x11` under X11.

- In the view, hold the middle or right button to turn, with shift to slide, and scroll to
  get closer. Click an object to select it, and press F to go to it.
- Hold control to select several objects. What is changed in the properties changes for all
  of them.
- Press W, E or R to move, turn or resize what is selected, and Q to only select. The
  magnet of the toolbar makes changes go step by step.
- Press Z over the view to choose how it is drawn: lit, solid, wireframe, normals and others. The list
  `Render` of the view has them too, and the list `Display` hides the grid or the gizmos.
- Choose a plan, from the front, the right or the top, in the list of cameras of the view.
- Press Ctrl+D to duplicate what is selected, Ctrl+G to put it in a group, and H to hide
  it. The box at the top of the properties turns an object off, for every system.
- Choose the layer of an object below its name. Everything below it follows, and cameras and
  lights can be limited to some layers.
- Start the game with the button in the middle of the toolbar. The scene comes back as it
  was when the game is stopped, and what was changed in between is lost. Assets that the
  game replaces, such as a material, stay as it left them. The game gets the
  keyboard until you press Escape, and again when you click in the view.
- Drag an object on another one in the hierarchy to make it its child, and press F2 to
  rename it.
- Drag a number to change it, slower with shift. Double-click it to write a value or an
  operation, such as `8 * 1.5`.
- Drag a file of the panel `Assets` in the view, on an object of the hierarchy or on a field.
  Double-click it to add it to the scene, or to open it if it is a scene. `Import` copies
  files of the disk in the project, with those they need. So does dropping them on the
  window, except under Wayland.
- Animate in the workspace `Animation`, with the gestures and the keys of Blender. Press I to
  add keys where the selected objects are, or choose any other property in the list at the top
  of the timeline. Then G moves the keys, S scales them, Shift+D duplicates them, T chooses the
  interpolation and V the handles. The right button of the mouse opens the list of everything
  else, and the tab `Curves` shows the values. Space plays the animation.
- Go from one workspace to another with the button at the start of the toolbar, or with Ctrl+Page Up and
  Ctrl+Page Down. Each one has the panels that its task needs, arranged as you left them.
- Give a material to an object in the panel `Material`. A material that comes with a model is
  copied in a file of the project to be changed.
- Paint textures in the workspace `Texture`, on the model or on the image beside it. Select an
  object, choose what to paint, such as its color or its roughness, and hold the left button.
  See [Painting](#painting) for the keys.
- Say where the image goes on a mesh that can be edited in the workspace `UV`. See
  [Texture coordinates](#texture-coordinates).
- Drag tabs to arrange the panels. The layout is kept for the next time, and so are the
  theme, the font and the language, which are in the menu `View`.
- Plugins that are built again are reloaded while the editor runs.

The other shortcuts are in the menu `Help`. On macOS, the menus are in the bar of the system.

Scenes are files `.scene` of the project. They keep every entity with its components, by
id, except what a component marks `#[reflect(ignore)]` and those that are `transient`. A
file only changes where the scene did, so versions of it can be compared.

### Painting

| Key | What it does |
| --- | --- |
| F, then move and click | Size of the brush |
| Shift+F, then move and click | Strength of the brush |
| `[` and `]` | Smaller and larger brush |
| X | Swap the two colors |
| Shift+X | Take the color under the mouse |
| Ctrl while painting | Paint with the other color. With the clone brush, choose what to copy |
| Shift while painting | Blur |
| Escape while painting | Take the stroke back |
| Alt and the left button, middle or right button | Turn around the model, or slide the image |
| Home over the image | Show the whole image |

A stroke is a single change to undo. The brush can copy what it does on the other side of the
model, and spare what is hidden. Colors go past the borders of what the model shows, by the
number of pixels of `Margin`, for seams not to be seen.

Materials are files `.material`, and textures are images of the project. What was painted is
written when the scene is saved. A file that another program changes meanwhile is read again,
unless it was also changed here.

A mesh that can be edited has several materials if its faces need them. The panel `Material`
adds and removes them, and gives one to the selected faces. The brush paints the images of the
one that is chosen.

### Sculpting

The workspace `Sculpture` works on the selected mesh, which must be editable. While it is open, the mesh is shown
without its modifiers, except the one that has levels of details, and without the pose of its bones.

| Key | What it does |
| --- | --- |
| F, then move and click | Size of the brush |
| Shift+F, then move and click | Strength of the brush |
| `[` and `]` | Smaller and larger brush |
| Ctrl while sculpting | Do the opposite, such as dig instead of raise |
| Shift while sculpting | Smooth |
| Escape while sculpting | Take the stroke back |
| B | Protect what is in a box, or go back to the brush |
| X, Shift+X | Swap the two colors, or take the one under the mouse |
| Alt and the left button, middle or right button | Turn around the model, or slide the image |

There are 63 brushes, in seven families: those that add volume, those that smooth and flatten, those that pull, those
that protect or group, those that move or change the faces and keep the shape, those that paint colors, and those that
move the surface as cloth.
Each one remembers its own settings, but they share their size unless the user wants another one for each. A size is
in points of the screen or in meters of the scene.

A stroke is a single change to undo. The brush touches the surface at an even spacing, each time that the mouse moves,
again and again as an airbrush, along a straight line, or once with a place or a size that the mouse chooses. It can
follow the mouse from behind for a smooth line. A pen makes it weaker, smaller or softer. The window gives its pressure
on Windows only: elsewhere a pen works as a mouse.

The brush can do the same on the other side of the origin of the mesh, several times around an axis, or again and again
along one. Locked axes keep the surface from moving along them.

An image of the project can be the texture of a brush: what is dark is weaker. It goes with the brush, or stays on the
screen or on the object. The brush that draws can also go where the colors say, for a relief with overhangs.

A mask protects vertices from the brushes, in part or fully, and the view shows them darker. Its own brush paints it,
and smooths it with Shift.

A face group is a part of the mesh that has a color, and it changes nothing to the shape. A stroke of its brush makes a
new group, or goes on with the one where it starts if Ctrl is held. The groups can also come from the mask, from what is
selected, or from what separates the faces: seams, creases, materials, or the way they look. A group can be put away, so
that the brushes and the mouse go through it.

The menus over the view and the tab `Mask` change the whole mesh at once:

| Key | Command |
| --- | --- |
| Ctrl+I, Alt+M | Invert the mask, or remove it |
| Ctrl+W, Ctrl+Alt+W | Grow or shrink the group below the mouse |
| H, Shift+H | Hide the group below the mouse, or the others |
| Alt+H | Show everything |
| Page Up, Page Down | Show more, or less |
| Shift+A, Shift+Alt+A | Grow a mask from the mouse, along the surface or up to the ridges |
| Shift+W, Shift+Alt+W | Grow a new group from the mouse, or the group below it |

What is protected can also be sliced off, with or without a face over the holes, or go in another object: moved there, or
copied with a thickness. A group can be copied or sliced off the same way. It can also become fair: its surface gets as
smooth as its border allows, or keeps the slopes of this border too.

What grows follows the mouse along the surface until a click, and Escape gives it up. The tool `Spread over` does the same
while the button is down, and has the settings: the opposite, or together with the mask that is there. A plugin adds a
way to grow with the extension point `SculptSpreads`.

A mask can also be made from the color under the mouse, with a tolerance. The menu `Color` covers what the mask leaves
free with the first color, or uncovers it.

The tab `Mesh` makes the faces again. Ctrl+R gives a surface of small squares that are all the same
size, for more detail everywhere or after a shape was stretched. The mask, the groups and the colors of the vertices
follow. `Remesh with quads` gives about as many faces of four sides as wanted instead, along the shape and its sharp
edges, the same on both sides of a mirror if there is one. Another command makes one side the reflection of the other.

`Dynamic detail`, in the same tab, lets the brushes cut the faces that are too large below them and merge those that are
too small, so that a detail always has enough faces. Their size is measured on the screen, in the scene or as a part of
the brush. The brush `Density` only changes the faces, and another command gives the same size to all of them. The brushes
that smooth, or that hold the surface as it was at the start, keep the faces.

`Multiresolution` keeps details on several levels without cutting the faces of the mesh itself. `Subdivide` adds a
level, and the brushes then work on the one that the user chose: a change on a coarse level carries the finer ones.
Alt+1 and Alt+2 go to the level below or above, and Ctrl+0 to Ctrl+5 to a given one, which is added if it is not there.
The menu of the block deletes the higher levels, applies them to the mesh, or finds back the large faces of a mesh that
was cut before. What is painted stays on the levels. It is a modifier, so the scene can show another level than the one
that is sculpted. The faces cannot change until it is applied, and it comes before the modifiers that
add faces. Two brushes and a filter erase the details of the levels, or drag them along.

A plugin adds a block to this tab with the extension point `SculptSections`. Any modifier can let the user sculpt what it
makes: it gives the mesh in `Modifier::to_sculpt`, and keeps what they did in `Modifier::sculpted`. With
`Modifier::without_details`, it says what is left once these details are erased.

The tools of the toolbar work on a part of the view, all through the mesh: they protect it, hide it, put it in a group,
cut it off, or flatten what is beside a line. The user draws a box, a lasso, a line or a polygon:

| Key | While drawing |
| --- | --- |
| Ctrl, held first | Do the opposite, such as free instead of protect |
| Space | Move the whole outline |
| F | Take the other side of a line |
| Ctrl | Turn a line step by step |
| Enter, Backspace | Close a polygon, or take its last point back |
| Escape | Give it up |

The tool `Cut` can also add the volume that is drawn, or join it without mixing the two surfaces. It goes through the
whole mesh or only around the place where the user starts, straight from the view or from the surface. The mesh must be
closed, except to join a volume.

A plugin adds such a tool with the extension point `SculptAreaTools`, and the ones that come with the editor are in
`sculpt_areas_editor`.

The tool `Filter` changes the shape of the whole mesh: it smooths, evens the faces, inflates, or brings out the details.
Dragging to the right makes it stronger, dragging to the left does the opposite for the filters that have one, and
Escape gives it up. It leaves what is protected or hidden. The tool `Color filter` does the same with the colors: it
lays one, mixes them, or changes their hue, their saturation, their contrast and the like. The tool `Cloth filter` moves
the mesh as cloth, held by what is protected: it falls, takes air, gets larger, or goes to the pivot. A plugin adds one with
the extension point `SculptFilters`, and the ones that come with the editor are in `sculpt_filters_editor`.

The last tools of the toolbar move, turn and resize what the mask leaves free, with the same handles as the objects of a
scene. With a mirror, the other side does the same. Ctrl goes step by step. The pivot is in the middle of what is free,
on the border of the mask, at the origin of the object, or where the user presses with Shift and the right button. A
plugin adds a place with the extension point `SculptPivots`.

The block `Automatic protection` of the brush keeps a part of the surface for as long as a stroke lasts, without a mask:
only the part of the mesh or the group where the stroke starts, the borders, the hollows or the bumps, or what looks
elsewhere. A plugin adds a protection with the extension point `SculptGuards`, and the ones that come with the editor
are in `sculpt_guards_editor`.

What the commands change stays with the mesh. A plugin adds a command with the extension point `SculptCommands`, and
the ones that come with the editor are in `sculpt_commands_editor`.

A plugin adds a brush with the extension point `SculptBrushes` of `sculpt_editor_types`: a function that says how far a
vertex goes. The ones that come with the editor are in `sculpt_brushes_editor`. A brush with a `Cloth` moves the surface
as cloth: what it touches takes the rest along, which folds in place of stretching. The user chooses the mass, the
damping, how much it remembers its shape, and how far from the brush it moves. A brush with a `GoalMaker` finds where
each vertex should be before the stroke: `Project on the objects` lays the surface on the visible objects around it.

A dense mesh is cut in pieces of `SculptSurface`, so a stroke takes a time that depends on the size of the brush.
Only what moved goes to the graphics card, and the mesh is written once, at the end of the stroke. A stroke that changes
the faces works on a `FineSurface`, made of triangles that can come and go, until it ends.

### Texture coordinates

The panel `UV` shows the faces of the mesh over its image, where each one takes its colors. It
shows those that are selected on the model, or all of them if none is. The menu `UV` unfolds
the faces along the seams, projects the image on them, and packs the islands so that they do
not cover each other. Mark the seams on the model first, as the cuts to lay it flat.

The tools of the workspace `Modeling` are in the view beside it, to choose faces and mark seams.
The box in a corner of the view changes the settings of what was just done, such as the margin
between the islands.

| Key over the image | What it does |
| --- | --- |
| 1, 2, 3 and 4 | Select points, edges, faces or whole islands |
| Click, or drag a rectangle | Select. Shift adds, and Ctrl with a rectangle takes away |
| A, Alt+A and Ctrl+I | Select everything, nothing, or the rest |
| L and Shift+L | Select the island under the mouse, or leave it out |
| G, R and S | Move, turn and resize, until a click. Escape gives up |
| X or Y meanwhile | Along this axis only |
| A number meanwhile | By exactly this much. Ctrl goes by steps |
| V | Stitch the selected edges to the faces that they touch on the model |
| M | Join the points into one |
| P and Alt+P | Pin points, which stay in place when their faces are unfolded, and free them |

### Editable meshes

`edit_mesh_types` has the mesh that the tools of the editor change, `EditMesh`. Faces have
any number of sides, and vertices, edges, faces and corners have named attributes: texture
coordinates are a `Vec2` for each corner of a face, and seams a `bool` for each edge. Weights
for bones are in named groups, that follow the bones with the same names. A tool that makes a new mesh says which elements each new one
comes from, with a `Mix`, and every attribute follows, those of other plugins included.

They are saved in files `.mesh`, and an object uses one with the component `EditableMesh`.
What is drawn is computed from it.

Saving a scene also writes what is drawn once the modifiers are applied, in a file `.meshes`
next to the scene. Games read it instead of computing it. Each mesh there is found by what it
was computed from, so a file that is out of date only makes the game compute what changed.

### Modeling

The workspace `Modeling` makes meshes. Its shortcuts work while the mouse is over the view.

- The button `Add` of the panel `Tools`, or Shift+A, opens a window with every shape. A click adds one
  at the center. With the tool `Draw a shape`, the user draws it in the view: its base, then its height. Tab goes
  from the objects to the mesh of the one that is selected, and back. An object with an imported mesh gets a copy of it to edit.
- 1, 2 and 3 choose vertices, edges or faces. Select them with a click, with a box by
  dragging or after B, with a lasso by dragging with Ctrl and the right button, or with a
  brush after C. With Shift too, the lasso removes. Alt and a click select a loop.
- Ctrl and a click take the shortest path from the last element, which is white. With Shift too,
  everything between both. Alt with + or - goes to the next or the previous element of the
  same path, and Shift+G selects what is similar.
- X opens the menu of what to delete, dissolve or collapse, M the one that merges vertices.
  `Mesh > Clean up` repairs a mesh: loose or flat parts, bent or hollow faces, holes.
- G, R and S move, turn and resize. E extrudes, I insets, Ctrl+B bevels and Ctrl+R cuts a
  loop. The mouse gives the amount, or type a number. X, Y and Z keep to an axis, and
  so does the middle button, to the one that the mouse follows. G, R and S also go from one to the other. A click or
  Enter accepts, a right click or Escape cancels. The vertices that E makes stay then, where they started.
- The mouse never stops at the side of the view while something follows it: it goes on from the other side.
- F3 finds a tool or an operation by its name. The line at the bottom of the window tells what the mouse and the
  keys do now, and how many elements there are.
- J links the selected vertices by a cut across the faces. V rips the surface open towards the
  mouse, Alt+V fills the hole too, and Alt+D pulls a new vertex along an edge.
- Ctrl+G opens the menu of the groups of vertices, and Alt+N the one of the normals: turn faces
  over, and choose where light sees that they look.
- Shift and the right button put the 3D cursor under the mouse, and the tool `3D cursor` does it
  with the left one. To slide the view, use shift and the middle button. Shift+S opens the menu that
  puts the selection or the cursor on something, makes circles and flattens. `Edge > Loops` evens or
  bends lines of edges.
- The toolbar has what every move follows, and an arrow next to a button opens its options. The magnet stops
  moves on steps, vertices, edges or faces, and Ctrl does the opposite while it is held. The symmetry moves
  the other side of the mesh too. O makes what is around the selection follow it, and the wheel changes how far.
  The two lists choose the axes, and the point that things turn and grow around, or each around its own. The keys
  comma and point open them under the mouse.
- The numeric keypad turns the view: 1, 3 and 7 look from the front, the right and the top, 5 takes the perspective
  away and the point goes to what is selected. / only shows what is selected, until it is pressed again. Ctrl+C and
  Ctrl+V copy objects.
- T leaves only the icons of the tools, and N hides the column on the right.
- The list `Display`, over the view, also chooses what is seen of the mesh: the edges
  with a mark, the normals, and the lengths, angles and areas of what is selected.
- `Flaw to show`, in the same list, colors what may be wrong: overhangs and thin walls for a 3D printer, faces that cross,
  that are bent or turned inside, tight folds, and also the weights of a group. Each check is a plugin.
- G twice slides the selected edges, or the vertices, along the surface, and Shift+V slides vertices.
  Shift+Alt+S rounds the selection to a sphere, and Ctrl+Shift+Alt+S leans it.
- `Mesh > Cut at the cursor` cuts the selection along a plane. Its settings turn the plane,
  take one side away and close the shape.
- With whole objects, Ctrl+J joins them in the last one and P divides them. Ctrl+A puts their place in
  the mesh, Alt with G, R or S puts it back to zero, and Ctrl+M mirrors them. Alt+D duplicates an
  object that keeps the same mesh. The list `Object` has the rest: origin, modifiers.
- `Shade`, at the top of the lists `Object` and `Mesh`, makes the faces flat, or smooths what is between them.
- The panel `Tools` has what the left button of the mouse does in the view: select in several ways, move,
  turn or resize with handles, cut, build faces, measure. An operation that is held as a tool, such as
  `Extrude`, starts each time the mouse is dragged, and has a handle with a plus to pull, or the
  circle of `Resize` for a size. What it gives is written beside the mouse.
  Escape lets the tool go. K takes the knife.
- The panel shows the tools by what they are for, and an arrow at the end of a line opens those that do almost the
  same. The objects of the scene are on the right, above the settings of the tool, the properties and the modifiers.
- An example of the tool plays in a corner of the view, such as an arrow that pulls a
  face for `Extrude`. A light
  bulb over it opens the rest below. The same help is there when a key starts the tool. The cross closes it, for every
  tool and for the next times, and the list
  `Display` brings it back.
- D draws a note on what is under the mouse, for a single line. Notes are an object of the scene, that
  the game does not show, and `Follow a note` in the menu of Shift+S bends the selected edges along it.
- Ctrl and the right button extrude the selection to the mouse.
- The panel `Tool` has the settings of the tool that is held, such as how many loops it cuts. They stay for the
  next times.
  Some tools have several methods there, such as `Extrude`: the whole selection, each face, along the normals, only the
  edges. Alt+E opens the same list.
- While the mouse moves, keys change these settings too, such as O to inset around the selection. The help of the tool
  has them.
- After an operation, a box in a corner of the view has its settings, such as how many times `Subdivide` cuts
  each edge, and how round the result is. Changing one does the operation again.
- The other operations are in the lists over the view and in the menu of the right click:
  `Edge > Make a screw`, `Face > Fill with a grid`, `Face > Triangles to quads` (Alt+J) and more. Vertices,
  edges and faces have a list each, and the right click has what is most often done to what is selected.

The panel `Modifiers` has a stack of changes that are computed again each time the mesh does,
and that leave it as it is until they are applied. Some follow another object, and remember how it was
when `Bind` was pressed: a cage, a surface, bones. Three commands make what they need:

- `Vertex > Hooks` (Ctrl+H) makes the selected vertices follow an object.
- `Object > Put in a soft cage` puts a cage around the selected objects, whose points deform them.
- `Vertex > Attach objects to the vertices` (Ctrl+P) is the opposite: the other selected objects follow
  one or three vertices, wherever the modifiers take them.

While the mouse is over a modifier in the list that adds them, an example shows what it does.

Each modifier is a plugin, in `features/modifiers`, and so is the set of operations. The
workspace only knows the traits `Modifier` and `Operation` of `modeling_types`. To add a
modifier, write a component that implements `Modifier`, and register it with
`provide_modifier`. Its crate `_editor` gives its name and those of its settings with a
`ModifierLook`. One that needs files gives their paths with
`files`: they are read in the background. One that remembers how another object was also gives a `BoundModifier`, and one
that has buttons below its settings a `ModifierPart`. An
operation is the same with `provide_operation` and `OperationLook`, which also has its menus and its shortcuts.

A shape is an operation of the menu `menus::ADD`: the window that adds a mesh finds it by itself. Its
setting `at` says where it goes. An operation that follows the mouse is also a tool with `held_as`.

A tool of the view implements `MeshTool`, in the extension point `MeshTools` of `modeling_editor_types`.
It only turns what the mouse does into settings, then runs an action. Those that come with the editor are
in `features/mesh_tools`, and the ones of notes in `features/notes`.

### Use it with an AI

An AI can build scenes and use the editor like a person does, with the Model Context
Protocol. Open `Extensions > Connect an AI`, allow the connection, and copy the command
for Claude Code or the settings for another AI. The AI then starts `engine-mcp`, which is
beside the editor and finds it by itself.

It can do what the user does by running the same actions. To keep its context small, it does not
get a tool for each of them: it searches for an action with a few words, reads the settings of
those it needs, then runs several at once. They are undone as one change, and nothing is changed
if one of them fails.

It can also read and change objects, use the menus, the mouse and the keyboard, see the window,
play the game, and read and write the files of the project. What it changes in the scene can be
undone, but not the files it writes. Nothing is listened to until you allow it, and then only
programs of this computer that can read your files can connect. The tools are the variants of
`Call`, in `core/ai_link`.

### Panels

The visible half of a feature is another `cdylib` crate, named `<feature>_editor`. It
implements `EditorPlugin`, ends with `export_editor_plugin!(MyEditor)` and depends on
`editor_api` and on `_types` crates, never on the logic. The editor loads those that
`project.json` lists.

A panel gets the world for reading only. To change it, it sends commands: those of
`engine_api`, which work for every component, or its own. A command returns the one that
takes it back, so every change can be undone. A panel that panics is stopped, and the rest
of the editor goes on.

Panels are drawn with the controls of `editor_api::ui_kit`, so that they look the same and
follow the theme.

The code is in English. What the user reads goes through `ui_kit::tr`, or `tr_with` when it
has values, which look for it in the language of the user. Each crate that shows something
has a file for each language, such as `texts/fr.json`, that `EditorRegistrar::texts` gives to
the editor. The names that a plugin registers are in English too, and the editor translates
them. Tests fail when a text is missing. To add a language, add it to `Language` and write
its files.

What the user can do is an `Action`: a type whose fields are the settings, with a function that
sends the commands. `EditorRegistrar::action` gives it a name, and lines in the menu `Scene` with
their shortcuts. A panel runs it with `Commands::act`. An AI finds it too, and reads the
documentation of the type and of its fields, so tests fail when it is missing. An action never
reads the mouse nor the window: a gesture turns them into settings first. One that other plugins
complete, such as adding a modifier, gives what they bring in `Action::kinds`. See
`scene_editor/src/actions.rs`.

So an operation on a mesh and a modifier need no action of their own: `mesh.operate` and
`modifier.add` offer those of every plugin. They only need the documentation of their type and of
each setting, which a test asks for.

What is too slow for a frame is computed in `Action::prepare`, on another thread. The window goes on
meanwhile, and the scene cannot change except to take the action back. Tests wait for it, unless they
call `Editor::set_patience`.

A gesture runs its action at each frame with `Commands::act_during`, undone at once. If the action
adds to what is there, such as an extrusion, it is shown with `Commands::preview_act` until the user
accepts it, then run with `Commands::act`.

Some panels still send commands themselves. `tests/architecture/direct_changes.txt` counts how many
times in each file, and a test refuses more.

A plugin also tells how its components look: their icon, the names and units of their fields, and lines to draw over
the view. `light_editor` does only that. Components need no panel: the inspector builds
theirs from their type.

A workspace is a set of panels arranged for a task, in the list of the first button of the
toolbar. Each one comes from a plugin, with `EditorRegistrar::workspace`, and can show the panels of others. The one
of the scene has every panel added with `EditorRegistrar::panel`; those added with
`workspace_panel` are only in the workspaces that name them. A workspace that has its own
tools can lend them to another one, see `Workspace::with_tools_of`.

Plugins of the editor complete each other as those of the engine do, with extension
points. `editor_api` has one for the toolbar, and `scene_editor_types` has those of the
view: tools, other pipelines to draw the scene, and pipelines to draw over it. What the
user chooses for several panels, such as the current tool, is in `PanelContext::session`.

`uv_types` has the calculations on texture coordinates: islands, unfolding, projections and
packing. The plugin `uv` makes operations of them, in the extension points of
`modeling_types`, and the menu `UV` shows any operation that asks to be in it.

`paint_editor_types` has those of painting: brushes, blend modes and falloffs. All of the ones
that come with the editor are in `brushes_editor`, so another plugin can bring its own in the
same way. `MaterialSlots`, in `material_editor_types`, lists what a material can have an image
for. A plugin that keeps files with the scene implements `SavesFiles`, which tells what to
write when the user saves.

## Playing

```sh
build/dev/cargo/debug/player
```

It runs the project in `assets`, or another folder given as an argument, without the editor
and what only the editor needs. `--backend` works as for the editor.

A game for several players starts as a server or as a player of it:

```sh
build/dev/cargo/debug/player --host 0.0.0.0:7777
build/dev/cargo/debug/player --join 192.168.1.20:7777
```

## Games for several players

A scene with the component `network.game` has a protocol: a Lua file of the project, that the
server and the players all run. `assets/scenes/network.scene` is an example, where each player
moves an object with the arrow keys.

```lua
transport "udp"
rate(30)

message("move", {
    from = "client",
    ordered = true,
    fields = { { "x", "i8" }, { "z", "i8" } },
})

on_tick("client", function()
    send("move", { x = axis("Left", "Right"), z = axis("Up", "Down") })
end)

on_receive("move", function(values, player)
    log(player .. " goes to " .. values.x)
end)
```

- Messages are binary, and each field takes the bits of its kind. `reliable` sends a message
  again until it arrives, and `ordered` drops those that arrive after a newer one. With `tcp`,
  every message is both.
- `on_start`, `on_tick` and `on_frame` are for `"client"` or `"server"`. `on_join` and
  `on_leave` tell the server about its players.
- A player only talks to the server, which decides what is true. A message that is not from
  the side that can send it is refused.
- `player_object(player)` gives the object that has the component `network.player` with this
  number.
- The script is read again when the file changes, while the game runs. If its messages change
  too, players join again by themselves.
- A script cannot read files, and one that never ends is stopped.

The workspace `Network` of the editor runs a server and up to four players, and shows two of
them side by side. Click in one to give it the keyboard. It edits the protocol as blocks or as
Lua, which are two views of the same file, and lists the messages that go through. Each player
has its own simulated network: delay, jitter, loss, duplicates and bandwidth. `Gap` tells how
far the objects of a player are from those of the server.

Everything there can be extended by a plugin, with the extension points of `network_types`:
transports, kinds of fields, functions for the scripts and defects of the network. Those of
`network_editor_types` tell how they look, and add ready-made blocks. Prediction and rollback have no functions yet.
Neither have objects created during the game, since only those of the scene have a number that
is the same for every player.

## Render pipelines

A frame is drawn by a pipeline: a text file where each node is a pass, and each link
a texture or a buffer. Nothing is hard-coded, plugins bring the kinds of nodes.

```json
{
  "version": 1,
  "parameters": { "bloom": true },
  "nodes": {
    "scene": { "kind": "shader.fullscreen", "settings": { "shader": "scene.wgsl" } },
    "bloom": {
      "kind": "shader.fullscreen",
      "settings": { "shader": "bloom.wgsl" },
      "inputs": { "source": "scene.color", "history": "bloom.color@previous" },
      "when": "bloom",
      "bypass": { "color": "source" }
    }
  },
  "output": "bloom.color"
}
```

- `node.output@previous` reads the image of the previous frame.
- `when` turns a node on and off with a parameter, and `bypass` tells what replaces it.
- `repeat` runs a node several times on its own result.
- `fallbacks` lists other kinds to use when the graphics card cannot run the node.

A pipeline that contains an error is refused as a whole, and the previous one stays
on screen. So is a parameter that would break it. The `shader_pass` plugin turns a WGSL
file into a node whose ports are read from the shader. wgpu runs it on Vulkan, Metal,
DirectX 12 and OpenGL.

`shadow.maps` draws what the lights of the scene see in a single texture, that `forward.lit`
reads. Its setting `size` is the height of this texture, and the width is twice as much:
4096 takes 128 MB on the card, and needs one that has textures of 8192 pixels. Without this node, nothing has a shadow.

### Drawing the scene

`assets/pipelines/forward.json` draws lit meshes. Each part of it is a plugin:

- `scene` computes where things are, and sends the camera, meshes and materials to the
  graphics card.
- `light` does the same for lights.
- `forward` brings the node `forward.lit`, which draws all of that.
- `shader_pass` finishes the image with shaders of the project: `tonemap.wgsl` fits the light in what a screen
  shows, then `smooth_edges.wgsl` removes the stairs of the edges. The parameter `smooth_edges` turns this off.

Passes never read the world. They ask for data by type, and the renderer only runs the
extractors that provide it. Meshes and materials are assets: components hold their name,
and replacing one shows at once.

## Importing models

An entity with the component `Model` gets the content of a file as children. Meshes,
materials and images become assets, read again each time the game starts. Another path
replaces the children, with the changes made to them. The `import`
plugin does it, and each format is another plugin that fills its extension point.
`gltf_import` reads `.gltf` and `.glb` files. Spot lights are not supported yet, and are
reported as warnings.

To see a model with the default pipeline, without a window:

```sh
build/dev/cargo/debug/snapshot model.glb image.png
```

## Animating

The component `Curves` gives the value of properties at each frame. A curve can drive any
number, angle, vector or switch of any component, that the plugin `animation` finds from its
type. In a game, `Playback` plays them, and `Timeline` holds the length and the rate of the
scene.

The ways to go from a key to the next one fill the extension point `Interpolations`, and what
transforms a whole curve, such as noise or cycles, fills `CurveModifiers`. `easing` and
`curve_modifiers` do only that. The editor builds the menus and the fields from them, so a new
one needs nothing else.

The bones and the animations of a glTF file come with its model. A bone is an object like any
other, that a mesh with a `Skin` follows. Add a `ClipPlayer` to the model to choose which
animation it plays: the Animation workspace shows it at the current frame, without changing the
scene. When a game changes its clip, the new one comes little by little. Layers play over it,
for the whole model or from one bone. While Record is on, whatever changes in the scene gets a key at that frame.

The tool `Bones` (B) makes skeletons in the view. Shift+B starts a bone after the selected one, that
follows the mouse until a click. Select a mesh and a bone, then `Attach to the bones` (Ctrl+P):
each vertex follows the bones around it. The object goes below what holds the bones, so that a copy of
both has its own. The modifier `Mirror` exchanges bones such as `Hand.L` and `Hand.R`.
A mesh can be attached again once its bones moved,
and it keeps its weights with `Attach again in this pose`. A bone needs a name that no other one
of its skeleton has.

The workspace `Weights` paints how much each bone pulls the mesh, in the pose that it has. Red is
everything, and blue is nothing. Select the mesh or one of its bones, then choose the bone in the
panel, or with Ctrl and a click on it in the view. The brushes give a weight, add, subtract, blur
and average. With `Normalize`, the other bones share
what is left of each vertex.

| Key over the view | What it does |
| --- | --- |
| F and Shift+F | Change the size and the strength of the brush with the mouse, until a click |
| [ and ] | Make the brush smaller or larger |
| Shift while painting | Blur |
| Shift+X | Take the weight under the mouse |
| Escape while painting | Give up the stroke |

With `Symmetry`, `Hand.R` gets on its side what is painted for `Hand.L`. The mesh must
have the same vertices on both sides of its X axis. The brush changes the mesh as it is before its
modifiers: what they add takes its weights from there. A plugin adds a brush with the extension point
`rig.weight_brushes` of `rig_editor_types`.

## Tests

`ctest --preset dev` runs them all. Tests draw real images without a window. On a Linux machine without a graphics card,
they need a software driver such as `mesa-vulkan-drivers`. After a change that is meant
to alter an image, `ENGINE_UPDATE_IMAGES=1` replaces the references in `tests/images`.
