//! What the user can do to a mesh: move, extrude, cut, fill, remove, and choose what to work on.

mod add;
mod bevel;
mod clean;
mod common;
mod cut;
mod delete;
mod dissolve;
mod duplicate;
mod extrude;
mod faces;
mod fill;
mod inset;
mod marks;
mod merge;
mod select;
mod transform;

pub use add::{
    AddCircle, AddCone, AddCube, AddCylinder, AddGrid, AddPlane, AddRoundCube, AddSphere, AddTorus,
};
pub use bevel::{BevelEdges, BevelVertices};
pub use clean::{
    DecimateSelected, DeleteLoose, DissolveDegenerate, DissolveFlat, FillHoles, MakePlanar,
    SplitConcave, SplitNonPlanar,
};
pub use common::{Compare, Elements};
pub use cut::{LoopCut, Subdivide};
pub use delete::{Delete, Removed};
pub use dissolve::Dissolve;
pub use duplicate::{Duplicate, Split};
pub use extrude::{Extrude, ExtrudeFaces};
pub use faces::{Flip, MakeConsistent, Triangulate};
pub use fill::{Bridge, Fill};
pub use inset::Inset;
pub use marks::{Crease, MarkSeam, MarkSharp, Shade};
pub use merge::{Merge, MergeAt, MergeClose};
pub use select::{
    Alternate, Axis, EdgeTrait, FaceTrait, Grow, HideSelected, InvertSelection, SelectAll,
    SelectBorder, SelectByAttribute, SelectByEdges, SelectBySides, SelectFlat, SelectHoles,
    SelectInside, SelectInterior, SelectLinked, SelectLoop, SelectLoose, SelectMirrored,
    SelectNext, SelectNonManifold, SelectPath, SelectPrevious, SelectRandom, SelectSharp,
    SelectSide, SelectSimilarEdges, SelectSimilarFaces, SelectSimilarRegions,
    SelectSimilarVertices, SelectUngrouped, Shown, Shrink, Side, VertexTrait,
};
pub use transform::{Move, PushAlongNormals, Resize, Rotate, SmoothVertices, Spread};

use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use modeling_types::provide_operation;

#[derive(Default)]
struct MeshOperations;

export_plugin!(MeshOperations);

macro_rules! provide_all {
    ($registrar:expr, $($operation:ty),* $(,)?) => {
        $(provide_operation::<$operation>($registrar);)*
    };
}

impl LogicPlugin for MeshOperations {
    fn manifest(&self) -> Manifest {
        Manifest::new("mesh_operations", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_all!(
            registrar,
            AddCircle,
            AddCone,
            AddCube,
            AddCylinder,
            AddGrid,
            AddPlane,
            AddRoundCube,
            AddSphere,
            AddTorus,
            Alternate,
            BevelEdges,
            BevelVertices,
            Bridge,
            Crease,
            DecimateSelected,
            Delete,
            DeleteLoose,
            Dissolve,
            DissolveDegenerate,
            DissolveFlat,
            Duplicate,
            Extrude,
            ExtrudeFaces,
            Fill,
            FillHoles,
            Flip,
            Grow,
            HideSelected,
            Inset,
            InvertSelection,
            LoopCut,
            MakeConsistent,
            MakePlanar,
            MarkSeam,
            MarkSharp,
            Merge,
            MergeClose,
            Move,
            PushAlongNormals,
            Resize,
            Rotate,
            SelectAll,
            SelectBorder,
            SelectByAttribute,
            SelectByEdges,
            SelectBySides,
            SelectFlat,
            SelectHoles,
            SelectInside,
            SelectInterior,
            SelectLinked,
            SelectLoop,
            SelectLoose,
            SelectMirrored,
            SelectNext,
            SelectNonManifold,
            SelectPath,
            SelectPrevious,
            SelectRandom,
            SelectSharp,
            SelectSide,
            SelectSimilarEdges,
            SelectSimilarFaces,
            SelectSimilarRegions,
            SelectSimilarVertices,
            SelectUngrouped,
            Shade,
            Shown,
            Shrink,
            SmoothVertices,
            Split,
            SplitConcave,
            SplitNonPlanar,
            Subdivide,
            Triangulate,
        );
    }
}
