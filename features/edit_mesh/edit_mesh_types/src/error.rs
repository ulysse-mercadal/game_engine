use crate::Domain;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum EditMeshError {
    #[error("the {element} {index} uses the vertex {vertex}, which does not exist")]
    UnknownVertex {
        element: &'static str,
        index: usize,
        vertex: u32,
    },
    #[error("the edge {0} links a vertex to itself, or two vertices that are already linked")]
    WrongEdge(usize),
    #[error("the face {0} needs at least three vertices, all different")]
    WrongFace(usize),
    #[error("`{name}` has {count} values for {expected} {domain}")]
    WrongCount {
        name: String,
        domain: Domain,
        count: usize,
        expected: usize,
    },
    #[error("the vertex {0} has a weight for a group that does not exist")]
    UnknownGroup(usize),
    #[error("the details are not for a mesh with {0} corners")]
    OtherRelief(usize),
    #[error("it is not a mesh of the editor")]
    NotAMesh,
    #[error("it was made by a more recent version of the editor")]
    TooRecent,
    #[error("the file is damaged: {0}")]
    Damaged(String),
}
