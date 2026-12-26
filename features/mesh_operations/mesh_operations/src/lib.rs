//! What the user can do to a mesh: move, extrude, cut, fill, remove, and choose what to work on.

mod add;
mod align;
mod bevel;
mod bisect;
mod bridge;
mod build;
mod clean;
mod common;
mod connect_path;
mod cut;
mod deform;
mod delete;
mod dissolve;
mod drawing;
mod duplicate;
mod even;
mod extrude;
mod faces;
mod fill;
mod hull;
mod inset;
mod intersect;
mod into_face;
mod knife;
mod loops;
mod marks;
mod merge;
mod normals;
mod offset_loops;
mod other_side;
mod patchwork;
mod plane;
mod pull;
mod remesh;
mod ring;
mod rip;
mod select;
mod set_attribute;
mod slice;
mod slide;
mod sort;
mod sweep;
mod symmetry;
mod transform;
mod vertex_groups;

pub use add::{
    AddCircle, AddCone, AddCube, AddCylinder, AddGrid, AddIcosphere, AddKnot, AddPlane,
    AddRoundCube, AddSphere, AddTorus, Placement,
};
pub use align::{SnapPoint, SnapTo, SnapToGrid, Warp};
pub use bevel::{BevelEdges, BevelVertices, BevelWidth};
pub use bisect::{Bisect, SeenFrom};
pub use bridge::Bridge;
pub use build::{BuildFace, PlaceVertex, RemoveElement};
pub use clean::{
    DecimateSelected, DeleteLoose, DissolveDegenerate, DissolveFlat, FillHoles, MakePlanar,
    SplitConcave, SplitNonPlanar,
};
pub use common::{Compare, DrawnLine, Elements};
pub use connect_path::ConnectPath;
pub use cut::{LoopCut, Subdivide};
pub use deform::{PushPull, Randomize, Shear, ToSphere};
pub use delete::{Delete, Removed};
pub use dissolve::Dissolve;
pub use duplicate::{Duplicate, Split};
pub use even::EvenDetail;
pub use extrude::{Extrude, ExtrudeEdges, ExtrudeFaces, ExtrudeVertices};
pub use faces::{
    Beautify, ChangeDiagonal, ConnectPairs, Flip, GridFill, MakeConsistent, Poke, ReverseUvs,
    RotateEdge, RotateUvs, SolidifyFaces, SplitByEdges, TrianglesToQuads, Triangulate, Unsubdivide,
    WireframeFaces,
};
pub use fill::Fill;
pub use hull::ConvexHull;
pub use inset::Inset;
pub use intersect::{CombineVolumes, Intersect};
pub use knife::Knife;
pub use loops::{
    CurveLoops, Flatten, FlattenAlong, FollowLines, LineSpread, RelaxLoops, SpaceLoops, ToCircle,
};
pub use marks::{
    BevelWeight, ChangeThickness, Crease, CreaseVertices, MarkSeam, MarkSharp, MarkSharpByAngle,
    Shade,
};
pub use merge::{Merge, MergeAt, MergeClose};
pub use normals::{
    AverageNormals, MergeNormals, NormalsFromFaces, PointNormals, PointWay, ResetNormals,
    RotateNormals, SelectByStrength, SetFaceStrength, SetNormals, SmoothNormals, SplitNormals,
};
pub use offset_loops::OffsetLoops;
pub use other_side::Symmetry;
pub use pull::{ExtrudeAlongNormals, ExtrudeManifold, ExtrudeTo};
pub use remesh::{RemeshQuads, RemeshVoxels};
pub use ring::SubdivideRing;
pub use rip::{Rip, RipExtend};
pub use select::{
    Alternate, Axis, EdgeTrait, FaceTrait, Grow, HideSelected, InvertSelection, SelectAll,
    SelectBorder, SelectByAttribute, SelectByEdges, SelectBySides, SelectFlat, SelectHoles,
    SelectInside, SelectInterior, SelectLinked, SelectLoop, SelectLoose, SelectMirrored,
    SelectNext, SelectNonManifold, SelectPath, SelectPrevious, SelectRandom, SelectSharp,
    SelectSide, SelectSimilarEdges, SelectSimilarFaces, SelectSimilarRegions,
    SelectSimilarVertices, SelectUngrouped, Shown, Shrink, Side, VertexTrait,
};
pub use set_attribute::{Given, SetAttribute};
pub use slide::{SlideEdges, SlideVertices};
pub use sort::{Order, Sort};
pub use sweep::{ExtrudeRepeat, Spin};
pub use symmetry::{Half, Meeting, MirrorPlace, MirrorSelected, SnapToSymmetry, Symmetrize};
pub use transform::{
    Move, PushAlongNormals, Resize, Rotate, SmoothInPlace, SmoothVertices, Spread,
};
pub use vertex_groups::{AssignGroup, LeaveGroup};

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
            AddIcosphere,
            AddKnot,
            AddPlane,
            AddRoundCube,
            AddSphere,
            AddTorus,
            Alternate,
            AssignGroup,
            AverageNormals,
            Beautify,
            BevelEdges,
            BevelVertices,
            BevelWeight,
            Bisect,
            Bridge,
            BuildFace,
            ChangeDiagonal,
            CombineVolumes,
            ConnectPairs,
            ConnectPath,
            ConvexHull,
            ChangeThickness,
            Crease,
            CreaseVertices,
            CurveLoops,
            DecimateSelected,
            Delete,
            DeleteLoose,
            Dissolve,
            DissolveDegenerate,
            DissolveFlat,
            Duplicate,
            EvenDetail,
            Extrude,
            ExtrudeEdges,
            ExtrudeVertices,
            ExtrudeAlongNormals,
            ExtrudeFaces,
            ExtrudeManifold,
            ExtrudeRepeat,
            ExtrudeTo,
            Fill,
            FillHoles,
            Flatten,
            Flip,
            FollowLines,
            GridFill,
            Grow,
            HideSelected,
            Inset,
            Intersect,
            InvertSelection,
            Knife,
            LeaveGroup,
            LoopCut,
            MakeConsistent,
            MakePlanar,
            MarkSeam,
            MarkSharp,
            MarkSharpByAngle,
            Merge,
            MergeClose,
            MergeNormals,
            MirrorSelected,
            Move,
            NormalsFromFaces,
            OffsetLoops,
            PlaceVertex,
            PointNormals,
            Poke,
            PushAlongNormals,
            PushPull,
            Randomize,
            RelaxLoops,
            RemeshQuads,
            RemeshVoxels,
            RemoveElement,
            ResetNormals,
            Resize,
            ReverseUvs,
            Rip,
            RipExtend,
            Rotate,
            RotateEdge,
            RotateNormals,
            RotateUvs,
            SelectAll,
            SelectBorder,
            SelectByAttribute,
            SelectByEdges,
            SelectBySides,
            SelectByStrength,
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
            SetAttribute,
            SetFaceStrength,
            SetNormals,
            Shade,
            Shear,
            Shown,
            Shrink,
            SlideEdges,
            SlideVertices,
            SmoothInPlace,
            SmoothNormals,
            SmoothVertices,
            SnapTo,
            SnapToGrid,
            SnapToSymmetry,
            SolidifyFaces,
            Sort,
            SpaceLoops,
            Spin,
            Split,
            SplitByEdges,
            SplitConcave,
            SplitNonPlanar,
            SplitNormals,
            Subdivide,
            SubdivideRing,
            Symmetrize,
            ToCircle,
            ToSphere,
            TrianglesToQuads,
            Triangulate,
            Unsubdivide,
            Warp,
            WireframeFaces,
        );
    }
}
