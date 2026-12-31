//! Which lines each menu has, in what order.
//!
//! The menus put together what several plugins bring. A line that no plugin brings is left out, and one that is not
//! here is at the end of its menu.

use Part::{In, Line, List, Menu, Separator, Tool};
use editor_api::ui_kit::Icon;
use modeling_editor_types::{OperationMenu, menus};

/// A part of a menu.
#[derive(Clone, Copy, Debug)]
pub enum Part {
    /// The line with this name, in English.
    Line(&'static str),
    /// The same, for a name that several menus have: the first is the id of the menu.
    In(&'static str, &'static str),
    /// Holds the tool with this id.
    Tool(&'static str),
    /// Opens the menu with this id.
    Menu(&'static str, Icon),
    /// Opens some lines that are only together here.
    List(&'static str, Icon, &'static [Self]),
    Separator,
}

impl Part {
    /// The part itself, and all that is in its lists.
    pub fn all(&self) -> Vec<&Self> {
        let inside = match self {
            List(_, _, parts) => parts.iter().flat_map(Self::all).collect(),
            _ => Vec::new(),
        };
        std::iter::once(self).chain(inside).collect()
    }
}

/// The id of what separates a mesh into objects, which another plugin brings.
const SEPARATE: &str = "object_tools.separate";
const ORIGIN: &str = "object_tools.origin";
const APPLY: &str = "object_tools.apply";
const MIRROR_OBJECTS: &str = "object_tools.mirror";

/// What adds a modifier to the selected object.
pub const MODIFIER: OperationMenu =
    OperationMenu::new("modeling.modifier", "Modifier", 40).inside(&menus::OBJECT);
pub const DEFORM: OperationMenu =
    OperationMenu::new("modeling.modifier_deform", "Deform", 10).inside(&MODIFIER);
pub const GENERATE: OperationMenu =
    OperationMenu::new("modeling.modifier_generate", "Generate", 11).inside(&MODIFIER);
pub const MODIFIER_DATA: OperationMenu =
    OperationMenu::new("modeling.modifier_data", "Data", 12).inside(&MODIFIER);
/// Moves, turns and resizes.
pub const TRANSFORM_OBJECTS: OperationMenu =
    OperationMenu::new("modeling.transform_objects", "Transform", 10).inside(&menus::OBJECT);
/// What is below what.
pub const PARENT: OperationMenu =
    OperationMenu::new("modeling.parent", "Parent", 30).inside(&menus::OBJECT);
pub const SHOW_OBJECTS: OperationMenu =
    OperationMenu::new("modeling.show_objects", "Show and hide", 60).inside(&menus::OBJECT);

/// The right button of the mouse on the vertices of a mesh.
pub const ON_VERTICES: &[Part] = &[
    Line("Subdivide"),
    Separator,
    Line("Extrude"),
    Line("Bevel vertices"),
    Separator,
    Line("New edge or face"),
    Line("Connect by a path"),
    Separator,
    Line("Push or pull"),
    Line("Push along the normals"),
    Line("Shear"),
    Line("Slide the vertices"),
    Line("Randomize"),
    Line("Smooth the vertices"),
    Line("Smooth without shrinking"),
    Line("Crease the vertices"),
    Separator,
    Menu(menus::MIRROR.id, Icon::Symmetry),
    Menu(menus::ALIGN.id, Icon::Grid),
    Separator,
    Menu(menus::MERGE.id, Icon::Merge),
    Line("Rip"),
    Line("Split"),
    Menu(SEPARATE, Icon::Detach),
    Separator,
    Line("Dissolve the vertices"),
    Line("Delete the vertices"),
];

/// The right button of the mouse on the edges of a mesh.
pub const ON_EDGES: &[Part] = &[
    Line("Subdivide"),
    Separator,
    Line("Extrude"),
    Line("Bevel edges"),
    Line("Bridge"),
    Line("New edge or face"),
    Separator,
    Line("Loop cut"),
    Line("Cut on both sides"),
    Tool("cut_tools.knife"),
    Tool("cut_tools.bisect"),
    Separator,
    Line("Turn the edge to the right"),
    Line("Slide the edges"),
    Line("Split by the edges"),
    Separator,
    Menu(menus::MARKS.id, Icon::Edge),
    List(
        "Loops",
        Icon::Circle,
        &[
            In(menus::SELECT_LOOPS.id, "Edge loops"),
            Line("Edge rings"),
            Separator,
            Line("To a circle"),
            Line("Flatten"),
            Line("Space the loops evenly"),
            Line("Relax the loops"),
        ],
    ),
    Separator,
    Line("Undo a subdivision"),
    Line("Split"),
    Menu(SEPARATE, Icon::Detach),
    Separator,
    Line("Dissolve the edges"),
    Line("Delete the edges"),
];

/// The right button of the mouse on the faces of a mesh.
pub const ON_FACES: &[Part] = &[
    Line("Subdivide"),
    Separator,
    Line("Extrude"),
    Line("Extrude along the normals"),
    Line("Extrude each face"),
    Line("Inset"),
    Line("Cut from the center"),
    Line("Bridge"),
    Line("Give a thickness"),
    Separator,
    Line("Convert to triangles"),
    Line("Triangles to quads"),
    List(
        "Normals",
        Icon::AlongNormals,
        &[Line("Flip"), Line("Turn outside"), Line("Turn inside")],
    ),
    Line("Unfold the UVs"),
    Separator,
    In(menus::FACE.id, "Smooth shading"),
    Line("Flat shading"),
    Separator,
    Line("Undo a subdivision"),
    Line("Split"),
    Menu(SEPARATE, Icon::Detach),
    Separator,
    Line("Dissolve the faces"),
    Line("Delete the faces"),
];

/// The right button of the mouse on whole objects.
pub const ON_OBJECTS: &[Part] = &[
    Line("Edit the mesh"),
    Separator,
    Line("Smooth everywhere"),
    Line("Smooth by angle"),
    Line("Flat faces"),
    Separator,
    Line("Move"),
    Line("Rotate"),
    Line("Resize"),
    Menu(MIRROR_OBJECTS, Icon::Symmetry),
    Menu(menus::ALIGN_OBJECTS.id, Icon::Grid),
    Separator,
    Menu(ORIGIN, Icon::Pivot),
    Menu(APPLY, Icon::Check),
    Menu(MODIFIER.id, Icon::Modifier),
    Line("Convert to a mesh"),
    Line("Join"),
    Menu(PARENT.id, Icon::Link),
    Line("Change the layer…"),
    Separator,
    Line("Copy"),
    Line("Paste"),
    Line("Duplicate"),
    Line("Duplicate with the same mesh"),
    Line("Rename…"),
    Separator,
    Line("Isolate the selection"),
    Line("Hide the selection"),
    Separator,
    Line("Delete"),
];

/// What the menu of the view hides and shows.
pub const SIGHT: &[Part] = &[
    Line("Hide the selection"),
    Line("Hide the rest"),
    Line("Show what is hidden"),
];

/// The right button of the mouse while no object is selected.
pub const ON_NOTHING: &[Part] = &[
    Line("Add a shape…"),
    Line("Paste"),
    Separator,
    In(menus::SELECT.id, "Everything"),
    Line("Show what is hidden"),
    Separator,
    Line("Look at everything"),
    List(
        "Look from",
        Icon::Camera,
        &[
            Line("From the front"),
            Line("From the right"),
            Line("From the top"),
        ],
    ),
];

/// The places of the cursor and of what is selected.
const ALIGNED: &[Part] = &[
    Line("Selection to the grid"),
    Line("Selection to the cursor"),
    Line("Selection to the cursor, together"),
    Line("Selection to the active one"),
    Separator,
    Line("Cursor to the selection"),
    Line("Cursor to the center of the world"),
    Line("Cursor to the grid"),
    Line("Cursor to the active one"),
];

/// The parts of each menu, by its id.
pub const LAYOUTS: &[(&str, &[Part])] = &[
    (
        menus::SELECT.id,
        &[
            In(menus::SELECT.id, "Everything"),
            In(menus::SELECT.id, "Nothing"),
            In(menus::SELECT.id, "Invert"),
            Separator,
            Line("Symmetric"),
            In(menus::SELECT_SOME.id, "At random"),
            Line("One out of two"),
            Separator,
            Line("More"),
            Line("Less"),
            Line("Next"),
            Line("Previous"),
            Separator,
            Menu(menus::SIMILAR.id, Icon::Select),
            Menu(menus::SELECT_BY.id, Icon::Warning),
            List(
                "Linked ones",
                Icon::Link,
                &[
                    Line("Linked"),
                    Line("Linked under the mouse"),
                    Line("Flat faces around"),
                    Line("Shortest path"),
                ],
            ),
            Menu(menus::SELECT_LOOPS.id, Icon::LoopCut),
            Separator,
            Line("Sharp edges"),
            Line("On one side of the last one"),
        ],
    ),
    (
        menus::SELECT_BY.id,
        &[
            Line("Incorrect geometry"),
            Line("Loose elements"),
            Line("Faces inside"),
            Line("Faces with more than 4 sides"),
            Line("Triangles"),
            Line("Poles"),
            Separator,
            Line("Faces by number of sides"),
            Line("Vertices by number of edges"),
            Line("By attribute"),
            Line("Vertices without a group"),
            Line("Similar regions"),
        ],
    ),
    (
        menus::SELECT_LOOPS.id,
        &[
            In(menus::SELECT_LOOPS.id, "Edge loops"),
            Line("Edge rings"),
            Line("Edges of the holes"),
            Separator,
            Line("Inside of the loop"),
            Line("Edge of the selection"),
        ],
    ),
    (
        menus::OBJECT.id,
        &[
            Menu(TRANSFORM_OBJECTS.id, Icon::Transform),
            Menu(ORIGIN, Icon::Pivot),
            Menu(MIRROR_OBJECTS, Icon::Symmetry),
            Menu("object_tools.reset", Icon::Reset),
            Menu(APPLY, Icon::Check),
            Menu(menus::ALIGN_OBJECTS.id, Icon::Grid),
            Separator,
            Line("Duplicate"),
            Line("Duplicate with the same mesh"),
            Line("Join"),
            Separator,
            Line("Copy"),
            Line("Paste"),
            Separator,
            Menu(PARENT.id, Icon::Link),
            Line("Make a group"),
            Line("Change the layer…"),
            Menu(MODIFIER.id, Icon::Modifier),
            Line("Put in a soft cage"),
            Separator,
            Line("Smooth everywhere"),
            Line("Smooth by angle"),
            Line("Flat faces"),
            Separator,
            Line("Convert to a mesh"),
            Line("By loose parts"),
            Line("By material"),
            Menu(SHOW_OBJECTS.id, Icon::Visible),
            Separator,
            Line("Rename…"),
            Line("Delete"),
        ],
    ),
    (
        TRANSFORM_OBJECTS.id,
        &[Line("Move"), Line("Rotate"), Line("Resize")],
    ),
    (menus::ALIGN_OBJECTS.id, ALIGNED),
    (
        ORIGIN,
        &[
            Line("Mesh to the origin"),
            Line("Origin to the middle"),
            Line("Origin to the cursor"),
            Line("Origin to the center of mass"),
        ],
    ),
    (
        APPLY,
        &[
            In(APPLY, "Place"),
            In(APPLY, "Rotation"),
            In(APPLY, "Size"),
            In(APPLY, "Rotation and size"),
            Separator,
            In(APPLY, "Everything"),
        ],
    ),
    (
        PARENT.id,
        &[Line("Below the last one"), Line("Out of the parent")],
    ),
    (
        MODIFIER.id,
        &[
            Menu(DEFORM.id, Icon::Twist),
            Menu(GENERATE.id, Icon::Modifier),
            Menu(MODIFIER_DATA.id, Icon::Stats),
            Separator,
            Line("Copy the modifiers"),
        ],
    ),
    (
        SHOW_OBJECTS.id,
        &[
            Line("Show what is hidden"),
            Line("Hide the selection"),
            Line("Hide the rest"),
        ],
    ),
    (
        menus::MESH.id,
        &[
            Menu(menus::TRANSFORM.id, Icon::Transform),
            Menu(menus::MIRROR.id, Icon::Symmetry),
            Menu(menus::ALIGN.id, Icon::Grid),
            Separator,
            Line("Duplicate"),
            Menu(menus::EXTRUDE.id, Icon::Extrude),
            Separator,
            Menu(menus::MERGE.id, Icon::Merge),
            List(
                "Split",
                Icon::Detach,
                &[Line("Split"), Line("Split by the edges")],
            ),
            Menu(SEPARATE, Icon::Detach),
            Separator,
            Line("Cut at the cursor"),
            Line("Cut along the outline of the other objects"),
            Line("Convex hull"),
            Line("Same detail everywhere"),
            Separator,
            Line("Make symmetric"),
            Line("Repair the symmetry"),
            Separator,
            Menu(menus::NORMALS.id, Icon::AlongNormals),
            Menu(menus::DATA.id, Icon::Settings),
            Separator,
            Menu(menus::SHOW.id, Icon::Visible),
            Menu(menus::CLEAN.id, Icon::Eraser),
            Separator,
            Menu(menus::DELETE.id, Icon::Delete),
        ],
    ),
    (
        menus::TRANSFORM.id,
        &[
            Line("Move"),
            Line("Rotate"),
            Line("Resize"),
            Separator,
            Line("To a sphere"),
            Line("Shear"),
            Line("Bend around the cursor"),
            Line("Push or pull"),
            Line("Push along the normals"),
        ],
    ),
    (menus::ALIGN.id, ALIGNED),
    (
        menus::EXTRUDE.id,
        &[
            Line("Extrude"),
            Line("Extrude along the normals"),
            Line("Extrude each face"),
            Line("Extrude without extra edges"),
            Line("Extrude and keep the original faces"),
            Line("Extrude the edges only"),
            Line("Extrude the vertices only"),
            Separator,
            Line("Extrude to the cursor"),
            Line("Repeat the extrusion"),
            Separator,
            Line("Make a screw"),
        ],
    ),
    (
        menus::MERGE.id,
        &[
            Line("At the center"),
            Line("At the cursor"),
            Line("At the first one"),
            Line("At the last one"),
            Separator,
            Line("Close ones"),
            Line("Each part"),
        ],
    ),
    (
        SEPARATE,
        &[
            Line("What is selected"),
            Line("By loose parts"),
            In(SEPARATE, "By material"),
        ],
    ),
    (
        menus::NORMALS.id,
        &[
            Line("Flip"),
            Line("Turn outside"),
            Line("Turn inside"),
            Separator,
            Menu(menus::SET_NORMALS.id, Icon::AlongNormals),
            Line("Smooth the normals"),
            Line("Follow the shape again"),
            Separator,
            In(menus::FACE.id, "Smooth shading"),
            Line("Flat shading"),
            Line("Sharp edges by angle"),
        ],
    ),
    (
        menus::DATA.id,
        &[
            Line("Set an attribute"),
            Menu(menus::SORT.id, Icon::Settings),
            Menu(menus::GROUPS.id, Icon::Group),
            Menu("modeling.hooks", Icon::Link),
        ],
    ),
    (
        menus::SHOW.id,
        &[
            Line("Show what is hidden"),
            Line("Hide the selection"),
            Line("Hide the rest"),
        ],
    ),
    (
        menus::CLEAN.id,
        &[
            Line("Delete what is alone"),
            Separator,
            Line("Reduce the number of faces"),
            Line("Dissolve what has no size"),
            Line("Limited dissolve"),
            Line("Make the faces flat"),
            Separator,
            Line("Cut the bent faces"),
            Line("Cut the hollow faces"),
            Line("Close ones"),
            Line("Fill the holes"),
        ],
    ),
    (
        menus::DELETE.id,
        &[
            Line("Delete the vertices"),
            Line("Delete the edges"),
            Line("Delete the faces"),
            Separator,
            Line("Only keep the vertices"),
            Line("Only keep the edges"),
            Separator,
            Line("Dissolve the vertices"),
            Line("Dissolve the edges"),
            Line("Dissolve the faces"),
            Separator,
            Line("Limited dissolve"),
            Separator,
            Line("Each part"),
            In(menus::DELETE.id, "Edge loops"),
        ],
    ),
    (
        menus::VERTEX.id,
        &[
            Line("Extrude"),
            Line("Bevel vertices"),
            Separator,
            Line("New edge or face"),
            Line("Connect by a path"),
            Line("Connect two by two"),
            Separator,
            Line("Rip"),
            Line("Rip and fill"),
            Line("Rip and extend"),
            Separator,
            Line("Slide the vertices"),
            Line("Smooth the vertices"),
            Line("Smooth without shrinking"),
            Line("Randomize"),
            Separator,
            Menu(menus::MERGE.id, Icon::Merge),
            Separator,
            Line("Crease the vertices"),
            Menu(menus::GROUPS.id, Icon::Group),
            Menu("modeling.hooks", Icon::Link),
            Line("Attach objects to the vertices"),
            Line("Change the thickness of the skin"),
        ],
    ),
    (
        menus::EDGE.id,
        &[
            Line("Extrude"),
            Line("Bevel edges"),
            Line("Bridge"),
            Line("Make a screw"),
            Separator,
            Line("Subdivide"),
            Line("Subdivide the ring"),
            Line("Undo a subdivision"),
            Separator,
            Line("Turn the edge to the right"),
            Line("Turn the edge to the left"),
            Separator,
            Line("Slide the edges"),
            Line("Loop cut"),
            Line("Cut on both sides"),
            Separator,
            In(menus::MARKS.id, "Bevel weight"),
            In(menus::MARKS.id, "Crease"),
            Separator,
            Line("Mark as seam"),
            Line("Remove the seam"),
            Separator,
            Line("Mark as sharp"),
            Line("Remove the sharp mark"),
            Line("Sharp edges by angle"),
            Separator,
            Menu(menus::LOOPS.id, Icon::Circle),
        ],
    ),
    (
        menus::MARKS.id,
        &[
            Line("Mark as seam"),
            Line("Remove the seam"),
            Separator,
            Line("Mark as sharp"),
            Line("Remove the sharp mark"),
            Line("Sharp edges by angle"),
            Separator,
            In(menus::MARKS.id, "Crease"),
            In(menus::MARKS.id, "Bevel weight"),
        ],
    ),
    (
        menus::LOOPS.id,
        &[
            Line("To a circle"),
            Line("Flatten"),
            Line("Space the loops evenly"),
            Line("Relax the loops"),
            Line("Curve between two loops"),
        ],
    ),
    (
        menus::FACE.id,
        &[
            Line("Extrude"),
            Line("Extrude along the normals"),
            Line("Extrude each face"),
            Separator,
            Line("Inset"),
            Line("Cut from the center"),
            Line("Convert to triangles"),
            Line("Triangles to quads"),
            Line("Change the diagonal"),
            Line("Give a thickness"),
            Line("Wireframe"),
            Separator,
            Line("New edge or face"),
            Line("Fill with a grid"),
            Line("Make the triangles even"),
            Separator,
            Line("Cut where faces cross"),
            Line("Boolean operation"),
            Separator,
            Line("Split by the edges"),
            Separator,
            In(menus::FACE.id, "Smooth shading"),
            Line("Flat shading"),
            Separator,
            Line("Turn the UVs"),
        ],
    ),
    (
        menus::UV.id,
        &[
            Line("Unfold the UVs"),
            Line("Unfold with even sizes"),
            Line("Cut and project"),
            Line("Project from a box"),
            Line("Project from a cylinder"),
            Line("Project from a sphere"),
            Line("Project from the front"),
            Line("Whole image on each face"),
            Separator,
            Line("Pack the islands"),
            Line("Even the sizes of islands"),
            Separator,
            Line("Mark as seam"),
            Line("Remove the seam"),
            Line("Seams around the islands"),
            Separator,
            Line("Turn the UVs"),
            Line("Reverse the UVs"),
        ],
    ),
];

/// The icons of the lines that plugins bring without one.
const ICONS: &[(Icon, &[&str])] = &[
    (
        Icon::Grid,
        &[
            "Subdivide",
            "Subdivide the ring",
            "Undo a subdivision",
            "Selection to the grid",
            "Cursor to the grid",
            "One out of two",
            "Reduce the number of faces",
            "Wireframe",
            "Fill with a grid",
            "Same detail everywhere",
        ],
    ),
    (Icon::Bevel, &["Bevel vertices", "Bevel weight"]),
    (
        Icon::Fill,
        &[
            "New edge or face",
            "Fill the holes",
            "Make the triangles even",
        ],
    ),
    (
        Icon::Link,
        &[
            "Connect by a path",
            "Connect two by two",
            "Bridge",
            "Linked",
            "Linked under the mouse",
            "Shortest path",
        ],
    ),
    (
        Icon::Smooth,
        &["Smooth without shrinking", "Relax the loops"],
    ),
    (Icon::Crease, &["Crease the vertices", "Crease"]),
    (Icon::MirrorX, &["Along X"]),
    (Icon::MirrorY, &["Along Y"]),
    (Icon::MirrorZ, &["Along Z"]),
    (
        Icon::Cursor,
        &[
            "Selection to the cursor",
            "Selection to the cursor, together",
            "Origin to the cursor",
            "Extrude to the cursor",
            "Cut at the cursor",
        ],
    ),
    (
        Icon::Pivot,
        &[
            "Selection to the active one",
            "Mesh to the origin",
            "Origin to the middle",
            "Origin to the center of mass",
            "On one side of the last one",
        ],
    ),
    (
        Icon::Merge,
        &[
            "At the center",
            "At the cursor",
            "At the first one",
            "At the last one",
            "Close ones",
            "Each part",
            "Dissolve the vertices",
            "Dissolve the edges",
            "Dissolve the faces",
            "Limited dissolve",
            "Join",
        ],
    ),
    (Icon::Rip, &["Rip and fill"]),
    (
        Icon::Detach,
        &[
            "Split",
            "Split by the edges",
            "What is selected",
            "By loose parts",
            "By material",
        ],
    ),
    (
        Icon::Delete,
        &[
            "Delete the vertices",
            "Delete the edges",
            "Delete the faces",
            "Only keep the vertices",
            "Only keep the edges",
        ],
    ),
    (
        Icon::Rotate,
        &["Turn the edge to the right", "Turn the edge to the left"],
    ),
    (
        Icon::Edge,
        &[
            "Mark as seam",
            "Remove the seam",
            "Mark as sharp",
            "Remove the sharp mark",
            "Sharp edges by angle",
            "Sharp edges",
            "Edges of the holes",
            "Edge of the selection",
        ],
    ),
    (Icon::LoopCut, &["Edge loops"]),
    (Icon::Border, &["Edge rings"]),
    (Icon::Circle, &["To a circle"]),
    (
        Icon::Flatten,
        &["Flatten", "Flat faces around", "Make the faces flat"],
    ),
    (Icon::SlideVertex, &["Space the loops evenly"]),
    (Icon::Curve, &["Curve between two loops"]),
    (
        Icon::AlongNormals,
        &[
            "Extrude along the normals",
            "Turn outside",
            "Turn inside",
            "Smooth the normals",
            "Follow the shape again",
        ],
    ),
    (
        Icon::Extrude,
        &[
            "Extrude each face",
            "Extrude without extra edges",
            "Extrude and keep the original faces",
            "Extrude the edges only",
            "Extrude the vertices only",
            "Repeat the extrusion",
        ],
    ),
    (
        Icon::Icosphere,
        &[
            "Cut from the center",
            "Flat shading",
            "Flat faces",
            "Convex hull",
        ],
    ),
    (
        Icon::TwoPlanes,
        &[
            "Give a thickness",
            "Cut where faces cross",
            "Boolean operation",
        ],
    ),
    (
        Icon::Plane,
        &[
            "Convert to triangles",
            "Triangles to quads",
            "Change the diagonal",
            "Triangles",
            "Cut the bent faces",
            "Cut the hollow faces",
        ],
    ),
    (Icon::Swap, &["Flip", "Invert"]),
    (
        Icon::Texture,
        &[
            "Unfold the UVs",
            "Unfold with even sizes",
            "Cut and project",
            "Project from a box",
            "Project from a cylinder",
            "Project from a sphere",
            "Project from the front",
            "Whole image on each face",
            "Pack the islands",
            "Even the sizes of islands",
            "Seams around the islands",
            "Turn the UVs",
            "Reverse the UVs",
        ],
    ),
    (
        Icon::Sphere,
        &["Smooth shading", "Smooth everywhere", "Smooth by angle"],
    ),
    (
        Icon::Check,
        &["Place", "Rotation", "Size", "Rotation and size"],
    ),
    (Icon::Modifier, &["Copy the modifiers"]),
    (Icon::Mesh, &["Convert to a mesh"]),
    (Icon::Spin, &["Make a screw"]),
    (Icon::Twist, &["Bend around the cursor"]),
    (Icon::Knife, &["Cut along the outline of the other objects"]),
    (
        Icon::Symmetry,
        &["Make symmetric", "Repair the symmetry", "Symmetric"],
    ),
    (Icon::Settings, &["Set an attribute"]),
    (Icon::Visible, &["Show what is hidden"]),
    (Icon::Hidden, &["Hide the selection", "Hide the rest"]),
    (
        Icon::Eraser,
        &["Delete what is alone", "Dissolve what has no size"],
    ),
    (Icon::Select, &["Everything"]),
    (Icon::Close, &["Nothing"]),
    (Icon::Randomize, &["At random"]),
    (Icon::Add, &["More", "Next"]),
    (Icon::Remove, &["Less", "Previous"]),
    (Icon::Warning, &["Incorrect geometry"]),
    (
        Icon::Vertex,
        &["Loose elements", "Poles", "Vertices by number of edges"],
    ),
    (
        Icon::Face,
        &[
            "Faces inside",
            "Faces with more than 4 sides",
            "Faces by number of sides",
            "Similar regions",
            "Inside of the loop",
        ],
    ),
    (Icon::Group, &["Vertices without a group"]),
    (Icon::Stats, &["By attribute"]),
];

/// The icon of all the lines of a menu, for those that do not have one.
const ICONS_OF_MENUS: &[(&str, Icon)] = &[
    ("object_tools.reset", Icon::Reset),
    (APPLY, Icon::Check),
    (menus::SIMILAR.id, Icon::Select),
];

/// The icon of a line that has none. `None` if it is not known.
///
/// # Arguments
///
/// * `label` - What the user reads, in English.
/// * `menu` - The menu that has it.
pub fn icon_of(label: &str, menu: Option<&OperationMenu>) -> Option<Icon> {
    let of_menu = |(id, _): &&(&str, Icon)| menu.is_some_and(|menu| menu.id == *id);
    if let Some((_, icon)) = ICONS_OF_MENUS.iter().find(of_menu) {
        return Some(*icon);
    }
    let mut known = ICONS.iter();
    let (icon, _) = known.find(|(_, labels)| labels.contains(&label))?;
    Some(*icon)
}

/// Every part of every menu.
pub fn all_parts() -> impl Iterator<Item = &'static Part> {
    let on_click = [ON_VERTICES, ON_EDGES, ON_FACES, ON_OBJECTS, ON_NOTHING];
    let menus = LAYOUTS.iter().map(|(_, parts)| *parts);
    menus.chain(on_click).flatten().flat_map(Part::all)
}

/// The parts of a menu, if they are known.
///
/// # Arguments
///
/// * `menu` - The id of the menu.
pub fn parts_of(menu: &str) -> &'static [Part] {
    let mut layouts = LAYOUTS.iter();
    layouts
        .find(|(id, _)| *id == menu)
        .map_or(&[], |(_, it)| it)
}
