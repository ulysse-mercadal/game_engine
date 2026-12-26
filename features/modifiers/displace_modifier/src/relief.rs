use edit_mesh_types::{Domain, EditMesh};
use glam::{UVec2, Vec2};
use import_types::LightMap;
use mesh_tools_types::uv_map;
use modeling_types::{ModifierError, Places};

/// An image that was read, to read it only once.
#[derive(Debug)]
pub struct Relief {
    /// Says which file it comes from.
    key: Option<u64>,
    /// `None` if the file is not an image.
    lights: Option<LightMap>,
}

impl Relief {
    /// Reads an image.
    ///
    /// # Arguments
    ///
    /// * `key` - Says which file it is.
    /// * `file` - What is in the file.
    pub(crate) fn new(key: Option<u64>, file: &[u8]) -> Self {
        let lights = LightMap::decode(file).ok();
        Self { key, lights }
    }

    /// Whether it still is what is in a file.
    ///
    /// # Arguments
    ///
    /// * `places` - Has the file.
    /// * `path` - The path of the file.
    pub(crate) fn is_from(&self, places: &Places, path: &str) -> bool {
        self.key == places.file_key(path)
    }

    /// The height at each vertex, from 0 for black to 1 for white. The image is laid by the texture coordinates
    /// that the mesh is drawn with, and repeated. A vertex on a seam gets the mean of its places in the image,
    /// for the surface not to open. One without a place gets `alone`.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `alone` - The height for the vertices without a place.
    ///
    /// # Errors
    ///
    /// Fails if the file is not an image, or if the mesh has no texture coordinates.
    pub(crate) fn heights(&self, mesh: &EditMesh, alone: f32) -> Result<Vec<f32>, ModifierError> {
        let lights = self.lights.as_ref();
        let lights = lights.ok_or_else(|| ModifierError::new("the image cannot be read"))?;
        let uvs = mesh.values::<Vec2>(Domain::Corner, &uv_map(mesh, ""));
        let uvs = uvs.ok_or_else(|| ModifierError::new("the mesh has no texture coordinates"))?;
        let mut sums = vec![(0.0, 0.0); mesh.count(Domain::Vertex)];
        for (corner, uv) in (0..).zip(uvs).filter(|(_, uv)| uv.is_finite()) {
            let (sum, count) = &mut sums[mesh.corner_vertex(corner) as usize];
            *sum += height(lights, *uv);
            *count += 1.0;
        }
        let heights = sums.into_iter().map(|(sum, count)| match count > 0.0 {
            true => sum / count,
            false => alone,
        });
        Ok(heights.collect())
    }
}

/// How light an image is at a place, from 0 to 1, mixed between its four closest pixels.
///
/// # Arguments
///
/// * `lights` - The image.
/// * `uv` - The place, from the top left. The image is repeated outside of 0 to 1.
fn height(lights: &LightMap, uv: Vec2) -> f32 {
    let size = UVec2::from(lights.size());
    let place = uv.fract_gl() * size.as_vec2() - 0.5;
    let start = place.floor();
    let share = place - start;
    let light = |across: f32, down: f32| {
        let pixel = (start + Vec2::new(across, down)).rem_euclid(size.as_vec2());
        let pixel = pixel.as_uvec2().min(size - 1);
        lights.light(pixel.x, pixel.y)
    };
    let row = |down| light(0.0, down) * (1.0 - share.x) + light(1.0, down) * share.x;
    row(0.0) * (1.0 - share.y) + row(1.0) * share.y
}
