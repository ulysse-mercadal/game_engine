use crate::Mix;
use glam::{Vec2, Vec3, Vec4};
use serde::{Deserialize, Serialize};
use std::fmt::{self, Display, Formatter};
use std::sync::Arc;

/// Attributes that have a meaning for the engine. Tools can add others.
pub mod names {
    /// The first letter of the names of what only helps to edit a mesh, such as what is
    /// selected. The mesh looks the same whatever they are.
    pub const FOR_TOOLS: char = '.';
    /// Edges, `bool`: texture coordinates are cut there when they are unfolded.
    pub const SEAM: &str = "seam";
    /// Edges, `bool`: light never goes smoothly from one side to the other.
    pub const SHARP: &str = "sharp";
    /// Edges and vertices, `f32` from 0 to 1: how much subdivision keeps them sharp.
    pub const CREASE: &str = "crease";
    /// Edges, `f32` from 0 to 1: how much bevels take them.
    pub const BEVEL_WEIGHT: &str = "bevel_weight";
    /// Vertices, `f32` above zero: how thick the skin around them is, for those that have one of 1. It
    /// is 1 too where the value is 0.
    pub const THICKNESS: &str = "thickness";
    /// Faces, `bool`: light goes smoothly to the neighbors that are smooth too.
    pub const SMOOTH: &str = "smooth";
    /// Corners: the two opposite ones that the cut of a face with four sides goes through when it is
    /// drawn. Without two of them, it goes where it is best.
    pub const DIAGONAL: &str = "diagonal";
    /// Corners, `Vec3`: where light sees that the surface looks, when the user chose it. It is from
    /// the direction that the shape gives, to follow the shape when it changes: use
    /// [`EditMesh::set_normals`](crate::EditMesh::set_normals).
    pub const NORMAL: &str = "normal";
    /// Faces, `i32` from -1 to 1: how much they count for the light, beside those around.
    pub const STRENGTH: &str = "strength";
    /// Faces, `i32`: position in [`EditMesh::materials`](crate::EditMesh::materials).
    pub const MATERIAL: &str = "material";
    /// Vertices, edges and faces, `bool`: what tools work on.
    pub const SELECTED: &str = ".selected";
    /// Vertices, edges and faces, `i32` above zero for those that the user picked one by one: the
    /// last one has the largest number.
    pub const PICKED: &str = ".picked";
    /// Vertices, edges and faces, `bool`: what the user put away to work on the rest.
    pub const HIDDEN: &str = ".hidden";
    /// Vertices, `f32` from 0 to 1: how much they are kept from being sculpted.
    pub const MASK: &str = ".mask";
    /// Faces, `i32` above zero for those that are in a group: which one, for tools to work on it alone.
    pub const GROUP: &str = ".group";
    /// Vertices or corners, `Vec4`: a color over the material, as light. The last number says how much it covers the material,
    /// from 0 to 1, and the others are already multiplied by it: a value of zero leaves the material as it is.
    pub const COLOR: &str = "color";
    /// The usual name for the first texture coordinates: corners, `Vec2`.
    pub const UV: &str = "uv";
}

/// What an attribute has one value for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Domain {
    Vertex,
    Edge,
    Face,
    /// A vertex as one face sees it: two faces can have different values for the same vertex,
    /// as texture coordinates need.
    Corner,
}

impl Display for Domain {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Vertex => "vertices",
            Self::Edge => "edges",
            Self::Face => "faces",
            Self::Corner => "corners",
        })
    }
}

/// Named values of a mesh, one for each vertex, edge, face or corner.
#[derive(Clone, Debug, PartialEq)]
pub struct Attribute {
    pub name: String,
    pub domain: Domain,
    pub values: Arc<Values>,
}

/// A type that attributes can have.
pub trait AttributeValue: Copy + Default + Send + Sync + 'static {
    /// The values, or `None` if they have another type.
    ///
    /// # Arguments
    ///
    /// * `values` - The values of an attribute.
    fn read(values: &Values) -> Option<&[Self]>;

    /// The values to change them, or `None` if they have another type.
    ///
    /// # Arguments
    ///
    /// * `values` - The values of an attribute.
    fn write(values: &mut Values) -> Option<&mut [Self]>;

    /// Puts values of this type in an attribute.
    ///
    /// # Arguments
    ///
    /// * `values` - The values.
    fn store(values: Vec<Self>) -> Values;

    /// The value of what is made from several elements.
    ///
    /// # Arguments
    ///
    /// * `values` - The values of all the elements that `mix` can use.
    /// * `mix` - The elements and how much each one counts.
    fn mix(values: &[Self], mix: &Mix) -> Self;
}

macro_rules! values {
    ($($name:ident($type:ty) $mix:expr),* $(,)?) => {
        #[derive(Clone, Debug, PartialEq)]
        pub enum Values {
            $($name(Vec<$type>)),*
        }

        impl Values {
            /// How many values there are.
            pub fn len(&self) -> usize {
                match self {
                    $(Self::$name(values) => values.len()),*
                }
            }

            /// How much memory they take.
            pub(crate) fn bytes(&self) -> usize {
                match self {
                    $(Self::$name(values) => size_of_val(values.as_slice())),*
                }
            }

            /// Values of this type for elements that follow each other.
            ///
            /// # Arguments
            ///
            /// * `parts` - Those of each part, with how many elements it has. They get the
            ///   default value without any, or if the type is another one.
            pub(crate) fn joined(&self, parts: [(Option<Arc<Self>>, usize); 2]) -> Self {
                match self {
                    $(Self::$name(_) => {
                        let parts = parts.into_iter().flat_map(|(values, count)| {
                            match values.as_deref() {
                                Some(Self::$name(values)) => values.clone(),
                                _ => vec![<$type>::default(); count],
                            }
                        });
                        Self::$name(parts.collect())
                    }),*
                }
            }

            /// The values of other elements. Those that come from nowhere get the default one.
            ///
            /// # Arguments
            ///
            /// * `places` - Where each value comes from.
            pub(crate) fn picked(&self, places: &[Option<usize>]) -> Self {
                match self {
                    $(Self::$name(values) => {
                        let picked = places.iter().map(|place| {
                            place.map_or(<$type>::default(), |place| values[place])
                        });
                        Self::$name(picked.collect())
                    }),*
                }
            }

            /// Whether two elements have the same value.
            ///
            /// # Arguments
            ///
            /// * `one` - The number of an element.
            /// * `other` - The number of another one.
            ///
            /// # Panics
            ///
            /// Panics if one of the two elements is not there.
            pub fn is_same(&self, one: u32, other: u32) -> bool {
                match self {
                    $(Self::$name(values) => values[one as usize] == values[other as usize]),*
                }
            }

            /// Whether an element has another value than the one that it gets from nobody.
            ///
            /// # Arguments
            ///
            /// * `element` - Its number.
            ///
            /// # Panics
            ///
            /// Panics if it is not there.
            pub fn has_value(&self, element: u32) -> bool {
                match self {
                    $(Self::$name(values) => values[element as usize] != <$type>::default()),*
                }
            }

            /// Values of the same type for new elements. Those made from nothing get the
            /// default value.
            ///
            /// # Arguments
            ///
            /// * `mixes` - What each new element is made from.
            pub(crate) fn mixed(&self, mixes: &[Mix]) -> Self {
                match self {
                    $(Self::$name(values) => {
                        let mixed = mixes.iter().map(|mix| <$type>::mix(values, mix));
                        Self::$name(mixed.collect())
                    }),*
                }
            }
        }

        $(impl AttributeValue for $type {
            fn read(values: &Values) -> Option<&[Self]> {
                match values {
                    Values::$name(values) => Some(values),
                    _ => None,
                }
            }

            fn write(values: &mut Values) -> Option<&mut [Self]> {
                match values {
                    Values::$name(values) => Some(values),
                    _ => None,
                }
            }

            fn store(values: Vec<Self>) -> Values {
                Values::$name(values)
            }

            fn mix(values: &[Self], mix: &Mix) -> Self {
                $mix(values, mix)
            }
        })*
    };
}

values! {
    Bool(bool) heaviest,
    Int(i32) heaviest,
    Float(f32) |values: &[f32], mix: &Mix| mix.sum(|index| values[index]),
    Vec2(Vec2) |values: &[Vec2], mix: &Mix| mix.sum(|index| values[index]),
    Vec3(Vec3) |values: &[Vec3], mix: &Mix| mix.sum(|index| values[index]),
    Vec4(Vec4) |values: &[Vec4], mix: &Mix| mix.sum(|index| values[index]),
}

impl Values {
    /// Whether there are no values.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// There is nothing between two choices, so the one that counts the most wins.
///
/// # Arguments
///
/// * `values` - The values of all the elements that `mix` can use.
/// * `mix` - The elements and how much each one counts.
fn heaviest<T: Copy + Default>(values: &[T], mix: &Mix) -> T {
    mix.heaviest().map_or(T::default(), |index| values[index])
}
