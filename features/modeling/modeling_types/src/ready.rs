//! What is drawn for the objects of a scene, computed when the scene is saved so that games only
//! have to read it.

use crate::Recipe;
use edit_mesh_types::numbers::{Reader, Writer};
use edit_mesh_types::{EditMesh, EditMeshError, MeshPart};
use engine_api::ecs::World;
use scene_types::{Mesh, Vertex};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

/// Extension of the file, without the dot.
const FILE_EXTENSION: &str = "meshes";
const MAGIC: [u8; 8] = *b"READYMSH";
const VERSION: u32 = 2;
/// Bytes before the list of the meshes: the magic, the version, and how many there are.
const START: usize = 16;
/// Bytes for each mesh in the list: its key and its length.
const ENTRY: usize = 16;
/// Bytes of a key. It is also in front of its mesh: the editor may write the file again after
/// the list was read.
const KEY: usize = 8;

/// Says which mesh and which modifiers something was computed from. Any change that can be seen
/// gives another key, so a file that is out of date is never used by mistake.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ReadyKey(u64);

impl ReadyKey {
    /// The key of a mesh without modifiers. Long for a large one.
    ///
    /// # Arguments
    ///
    /// * `source` - The mesh that is edited.
    pub fn new(source: &EditMesh) -> Self {
        Self(START_OF_HASH)
            .with(env!("CARGO_PKG_VERSION").as_bytes())
            .with(&source.without_tools().to_bytes())
    }

    /// The key once modifiers are applied. Long if they use large meshes.
    ///
    /// # Arguments
    ///
    /// * `steps` - The modifiers, from [`describe`].
    #[must_use]
    pub fn with_steps(self, steps: &Description) -> Self {
        let meshes = steps.meshes.iter();
        let meshes = meshes.map(|mesh| mesh.as_ref().map_or(0, |mesh| Self::new(mesh).0));
        let key = meshes.fold(self.with(steps.text.as_bytes()), |key, mesh| {
            key.with(&mesh.to_le_bytes())
        });
        let files = steps.files.iter().flatten();
        files.fold(key, |key, file| key.with(&file.to_le_bytes()))
    }

    /// Mixes bytes in, with the FNV-1a hash. Unlike the one of the standard library, it never
    /// changes from one version to the next.
    ///
    /// # Arguments
    ///
    /// * `bytes` - What the key has to depend on.
    fn with(self, bytes: &[u8]) -> Self {
        Self(mixed(self.0, bytes))
    }
}

/// The number that the FNV-1a hash starts with.
pub(crate) const START_OF_HASH: u64 = 0xcbf2_9ce4_8422_2325;

/// Mixes bytes in a number, with the FNV-1a hash.
///
/// # Arguments
///
/// * `start` - The number.
/// * `bytes` - The bytes.
pub(crate) fn mixed(start: u64, bytes: &[u8]) -> u64 {
    let mix = |key: u64, byte: &u8| (key ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
    bytes.iter().fold(start, mix)
}

/// Everything about the modifiers of a recipe that changes their result. It is the same in the
/// editor and in a game.
#[derive(Clone, Default)]
pub struct Description {
    /// The settings, with where the other objects are.
    pub(crate) text: String,
    /// Those of the other objects. `None` for the ones that have no mesh.
    pub(crate) meshes: Vec<Option<Arc<EditMesh>>>,
    /// What says what is in the files that they need. `None` for those that cannot be read.
    pub(crate) files: Vec<Option<u64>>,
}

/// Describes the modifiers of a recipe. `None` if one of them cannot be written.
///
/// # Arguments
///
/// * `world` - Where the modifiers are.
/// * `recipe` - The one that uses them.
pub fn describe(world: &World, recipe: &Recipe) -> Option<Description> {
    let mut description = Description::default();
    for step in recipe.steps.iter() {
        step.describe(world, &mut description)?;
    }
    Some(description)
}

/// What is drawn for a mesh once its modifiers are applied.
#[derive(Clone, Debug, PartialEq)]
pub struct ReadyMesh {
    pub mesh: Arc<EditMesh>,
    pub parts: Vec<MeshPart>,
}

impl ReadyMesh {
    /// Writes the triangles, and the mesh unless it looks like the one that is edited.
    ///
    /// # Arguments
    ///
    /// * `source` - The mesh that is edited.
    fn to_bytes(&self, source: &EditMesh) -> Vec<u8> {
        let mesh = match self.mesh.looks_like(source) {
            true => Vec::new(),
            false => self.mesh.to_bytes(),
        };
        let mut numbers = Writer::default();
        numbers.integers([mesh.len() as u32, self.parts.len() as u32].into_iter());
        numbers.0.extend(mesh);
        for part in &self.parts {
            let (vertices, indices) = (part.mesh.vertices(), part.mesh.indices());
            let sizes = [part.material, vertices.len(), indices.len()];
            numbers.integers(sizes.into_iter().map(|size| size as u32));
            numbers.floats(vertices.iter().flat_map(numbers_of));
            numbers.integers(vertices.iter().map(|it| u32::from_le_bytes(it.color)));
            numbers.integers(indices.iter().copied());
            numbers.integers(part.vertices.iter().copied());
            numbers.integers(part.faces.iter().copied());
        }
        numbers.0
    }

    /// Reads what [`ReadyMesh::to_bytes`] wrote.
    ///
    /// # Arguments
    ///
    /// * `bytes` - The content.
    /// * `source` - The mesh that is edited.
    fn from_bytes(bytes: &[u8], source: &Arc<EditMesh>) -> Result<Self, EditMeshError> {
        let mut numbers = Reader(bytes);
        let length = numbers.integer()? as usize;
        let parts = numbers.integer()?;
        let mesh = match numbers.bytes(length)? {
            [] => source.clone(),
            mesh => Arc::new(EditMesh::from_bytes(mesh)?),
        };
        let parts = (0..parts).map(|_| read_part(&mut numbers));
        let parts = parts.collect::<Result<_, _>>()?;
        Ok(Self { mesh, parts })
    }
}

/// The numbers of a vertex, in the order of the file, without its color.
///
/// # Arguments
///
/// * `vertex` - The one to write.
fn numbers_of(vertex: &Vertex) -> impl Iterator<Item = f32> {
    let [x, y, z] = vertex.position;
    let [right, up, back] = vertex.normal;
    let [u, v] = vertex.uv;
    [x, y, z, right, up, back, u, v].into_iter()
}

/// Reads what [`ReadyMesh::to_bytes`] wrote for a part.
///
/// # Arguments
///
/// * `numbers` - What is left of the file.
fn read_part(numbers: &mut Reader) -> Result<MeshPart, EditMeshError> {
    let sizes = numbers.integers(3)?;
    let [material, vertices, indices] = [0, 1, 2].map(|index: usize| sizes[index] as usize);
    let drawn = numbers.vectors::<8>(vertices)?.into_iter();
    let drawn = drawn.zip(numbers.integers(vertices)?);
    let drawn = drawn.map(|([x, y, z, right, up, back, u, v], color)| Vertex {
        position: [x, y, z],
        normal: [right, up, back],
        uv: [u, v],
        color: color.to_le_bytes(),
    });
    let mesh = Mesh::new(drawn.collect(), numbers.integers(indices)?);
    Ok(MeshPart {
        material,
        mesh: mesh.map_err(|error| EditMeshError::Damaged(error.to_string()))?,
        vertices: numbers.integers(vertices)?,
        faces: numbers.integers(indices / 3)?,
        corners: Vec::new(),
    })
}

/// Where the meshes of a scene are.
///
/// # Arguments
///
/// * `scene` - The file of the scene.
pub fn ready_path(scene: &Path) -> PathBuf {
    scene.with_extension(FILE_EXTENSION)
}

/// The content of a file that is about to be written.
#[derive(Default)]
pub struct ReadyMeshes(BTreeMap<ReadyKey, Vec<u8>>);

impl ReadyMeshes {
    /// Whether there is no mesh.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether the mesh with this key is already there.
    ///
    /// # Arguments
    ///
    /// * `key` - The one to look for.
    pub fn has(&self, key: ReadyKey) -> bool {
        self.0.contains_key(&key)
    }

    /// Adds a mesh, without what only helps to edit it.
    ///
    /// # Arguments
    ///
    /// * `key` - What it was computed from.
    /// * `source` - The mesh that is edited.
    /// * `mesh` - The mesh once its modifiers are applied.
    pub fn insert(&mut self, key: ReadyKey, source: &EditMesh, mesh: &EditMesh) {
        let mesh = Arc::new(mesh.without_tools());
        let parts = mesh.parts();
        self.0
            .insert(key, ReadyMesh { mesh, parts }.to_bytes(source));
    }

    /// The file. The list of the meshes comes first, so that one can be read without the others.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut numbers = Writer(MAGIC.to_vec());
        numbers.integers([VERSION, self.0.len() as u32].into_iter());
        for (key, mesh) in &self.0 {
            numbers.0.extend(key.0.to_le_bytes());
            numbers.0.extend(((KEY + mesh.len()) as u64).to_le_bytes());
        }
        for (key, mesh) in &self.0 {
            numbers.0.extend(key.0.to_le_bytes());
            numbers.0.extend(mesh);
        }
        numbers.0
    }
}

/// A file on the disk. Threads can share it, and each mesh is only read when it is needed.
#[derive(Debug)]
pub struct ReadyFile {
    path: PathBuf,
    /// Where each mesh starts, and its length. Read the first time.
    places: OnceLock<BTreeMap<ReadyKey, (u64, u64)>>,
}

impl ReadyFile {
    /// It does not have to exist.
    ///
    /// # Arguments
    ///
    /// * `path` - The whole path of the file.
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            places: OnceLock::new(),
        }
    }

    /// Reads a mesh. `None` if it has to be computed: it is not there, or it cannot be read.
    ///
    /// # Arguments
    ///
    /// * `key` - What it was computed from.
    /// * `source` - The mesh that is edited.
    pub fn read(&self, key: ReadyKey, source: &Arc<EditMesh>) -> Option<ReadyMesh> {
        let (start, length) = *self.places().get(&key)?;
        let mut file = File::open(&self.path).ok()?;
        file.seek(SeekFrom::Start(start)).ok()?;
        let mut bytes = Vec::new();
        file.take(length).read_to_end(&mut bytes).ok()?;
        let mesh = bytes.strip_prefix(&key.0.to_le_bytes())?;
        ReadyMesh::from_bytes(mesh, source).ok()
    }

    /// Whether nothing can be read from it, because it is not there for example.
    pub fn is_empty(&self) -> bool {
        self.places().is_empty()
    }

    /// Where each mesh is.
    fn places(&self) -> &BTreeMap<ReadyKey, (u64, u64)> {
        let read = || read_places(&self.path).unwrap_or_default();
        self.places.get_or_init(read)
    }
}

/// Reads the list at the start of a file. `None` if it is not one that is known.
///
/// # Arguments
///
/// * `path` - The whole path of the file.
fn read_places(path: &Path) -> Option<BTreeMap<ReadyKey, (u64, u64)>> {
    let mut file = File::open(path).ok()?;
    let mut start = [0; START];
    file.read_exact(&mut start).ok()?;
    let mut numbers = Reader(start.strip_prefix(&MAGIC)?);
    if numbers.integer().ok()? != VERSION {
        return None;
    }
    let size = numbers.integer().ok()? as usize * ENTRY;
    let mut list = Vec::new();
    file.take(size as u64).read_to_end(&mut list).ok()?;
    let mut next = (START + size) as u64;
    let places = list.as_chunks::<8>().0.as_chunks::<2>().0.iter();
    let places = places.map(|entry| {
        let [key, length] = entry.map(u64::from_le_bytes);
        let place = (next, length);
        next = next.saturating_add(length);
        (ReadyKey(key), place)
    });
    Some(places.collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use edit_mesh_types::{Domain, names};
    use glam::{Vec3, Vec4};

    /// A mesh with a single face, that is painted.
    ///
    /// # Arguments
    ///
    /// * `x` - Where its first vertex is.
    fn triangle(x: f32) -> EditMesh {
        let positions = [Vec3::ZERO, Vec3::X, Vec3::Y].map(|it| it + Vec3::X * x);
        let mut mesh = EditMesh::new(positions.to_vec(), &[vec![0, 1, 2]], &[]).unwrap();
        let colors = vec![Vec4::ZERO, Vec4::W, Vec4::ONE];
        mesh.set_values(Domain::Vertex, names::COLOR, colors)
            .unwrap();
        mesh
    }

    /// The key of [`triangle`] without modifiers.
    ///
    /// # Arguments
    ///
    /// * `x` - Where its first vertex is.
    fn key(x: f32) -> ReadyKey {
        ReadyKey::new(&triangle(x))
    }

    fn written() -> (tempfile::TempDir, ReadyFile) {
        let folder = tempfile::tempdir().unwrap();
        let mut meshes = ReadyMeshes::default();
        for (x, result) in [(1.0, 1.0), (2.0, 8.0)] {
            meshes.insert(key(x), &triangle(x), &triangle(result));
        }
        let path = folder.path().join("test.meshes");
        std::fs::write(&path, meshes.to_bytes()).unwrap();
        (folder, ReadyFile::new(path))
    }

    #[test]
    fn a_mesh_comes_back_as_it_was() {
        let (_folder, file) = written();
        for (x, result) in [(1.0, 1.0), (2.0, 8.0)] {
            let source = Arc::new(triangle(x));
            let ready = file.read(key(x), &source).unwrap();
            assert_eq!(*ready.mesh, triangle(result));
            assert_eq!(ready.parts, triangle(result).parts());
            assert_eq!(Arc::ptr_eq(&ready.mesh, &source), x == result);
        }
        assert!(file.read(key(3.0), &Arc::default()).is_none());
    }

    #[test]
    fn modifiers_change_the_key() {
        assert_eq!(key(1.0), key(1.0));
        let steps = |text: &str, mesh: Option<EditMesh>| Description {
            text: text.to_owned(),
            meshes: vec![mesh.map(Arc::new)],
            files: Vec::new(),
        };
        let all = [
            Description::default(),
            steps("a", None),
            steps("b", None),
            steps("a", Some(triangle(1.0))),
            steps("a", Some(triangle(2.0))),
            Description {
                files: vec![Some(1)],
                ..steps("a", None)
            },
        ];
        let mut keys = all.map(|steps| key(1.0).with_steps(&steps)).to_vec();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), 6);
    }

    #[test]
    fn a_file_that_is_written_again_gives_no_other_mesh() {
        let (_folder, file) = written();
        assert!(file.read(key(1.0), &Arc::default()).is_some());
        let mut meshes = ReadyMeshes::default();
        meshes.insert(key(3.0), &triangle(3.0), &triangle(3.0));
        meshes.insert(key(4.0), &triangle(4.0), &triangle(9.0));
        std::fs::write(&file.path, meshes.to_bytes()).unwrap();
        for x in [1.0, 2.0] {
            assert!(file.read(key(x), &Arc::default()).is_none());
        }
    }

    #[test]
    fn a_damaged_file_is_left_aside() {
        let (_folder, file) = written();
        let bytes = std::fs::read(&file.path).unwrap();
        for length in [0, 4, START, START + ENTRY, START + 2 * ENTRY + 30] {
            std::fs::write(&file.path, &bytes[..length]).unwrap();
            let file = ReadyFile::new(file.path.clone());
            assert!(
                file.read(key(1.0), &Arc::default()).is_none(),
                "{length} bytes"
            );
        }
    }
}
