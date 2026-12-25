use editor_api::{Drawing, Thumbnail};
use engine_api::ecs::World;
use engine_api::{Assets, SharedExtension};
use glam::{Affine3A, Vec3};
use import_types::{ImportedModel, Importer, SourceFile};
use light_types::DirectionalLight;
use scene_types::{Camera, GlobalTransform, Mesh, MeshInstance, Transform};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Where the camera is, from the middle of the model.
const FROM: Vec3 = Vec3::new(0.7, 0.5, 1.0);
const SUN: Vec3 = Vec3::new(-0.4, -0.7, -0.6);

/// Draws a model alone.
pub struct ModelPicture {
    pub importer: SharedExtension<dyn Importer>,
    /// The one of the assets.
    pub folder: PathBuf,
    pub path: String,
}

impl Thumbnail for ModelPicture {
    /// If the files that it needs are not known, the model is not complete, which shows
    /// in its picture.
    fn files(&self) -> Vec<PathBuf> {
        let file = self.folder.join(&self.path);
        let related = self.importer.try_call(|importer| importer.related(&file));
        let related = related.ok().and_then(Result::ok).unwrap_or_default();
        let folder = file.parent().unwrap_or(Path::new("")).to_owned();
        let related = related.into_iter().map(|path| folder.join(path));
        let related: Vec<_> = related.filter(|path| path.exists()).collect();
        [file].into_iter().chain(related).collect()
    }

    fn draw(&self) -> Result<Drawing, String> {
        let file = SourceFile::new(self.folder.clone(), &self.path);
        let model = self.importer.try_call(|importer| importer.import(&file))?;
        let model = model.map_err(|error| error.to_string())?;
        let objects = objects(&model);
        let (center, radius) = bounds(&model, &objects).ok_or("there is nothing to draw")?;
        let (camera, place) = Camera::around(center, radius, FROM, 1.0);
        let fill = move |world: &mut World| fill(world, model, objects, camera, place);
        Ok(Drawing::Scene(Box::new(fill)))
    }
}

type Object = (MeshInstance, Affine3A);

/// Every mesh, with its final place.
///
/// # Arguments
///
/// * `model` - The model.
fn objects(model: &ImportedModel) -> Vec<Object> {
    let mut places: Vec<Affine3A> = Vec::with_capacity(model.nodes.len());
    let mut objects = Vec::new();
    for node in &model.nodes {
        let parent = node.parent.and_then(|parent| places.get(parent));
        let parent = parent.copied().unwrap_or(Affine3A::IDENTITY);
        let place = parent * node.transform.affine();
        places.push(place);
        objects.extend(node.meshes.iter().map(|mesh| (mesh.clone(), place)));
    }
    objects
}

/// Center and radius of a sphere around the model.
///
/// # Arguments
///
/// * `model` - The model.
/// * `objects` - Its meshes, with their places.
fn bounds(model: &ImportedModel, objects: &[Object]) -> Option<(Vec3, f32)> {
    let meshes: HashMap<_, _> = model.meshes.iter().map(|(name, it)| (name, it)).collect();
    let corners = objects.iter().flat_map(|(object, place)| {
        let mesh = meshes.get(&object.mesh).and_then(|mesh| Mesh::bounds(mesh));
        let corners = mesh.map(|[low, high]| {
            let corner = move |index: u32| {
                let is_high = [1, 2, 4].map(|bit| index & bit != 0);
                Vec3::select(is_high.into(), high, low)
            };
            (0..8).map(move |index| place.transform_point3(corner(index)))
        });
        corners.into_iter().flatten()
    });
    let corners = corners.map(|corner| (corner, corner));
    let (low, high) = corners.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))?;
    let radius = low.distance(high) / 2.0;
    (radius > 0.0 && radius.is_finite()).then(|| (low.midpoint(high), radius))
}

/// Puts the model in an empty world, with a camera and a light. The errors of `spawn` are
/// ignored, since an empty world has room for a few objects.
///
/// # Arguments
///
/// * `world` - The world.
/// * `model` - The model.
/// * `objects` - Its meshes, with their places.
/// * `camera` - The camera.
/// * `place` - Where the camera is.
fn fill(
    world: &mut World,
    model: ImportedModel,
    objects: Vec<Object>,
    camera: Camera,
    place: Transform,
) {
    if let Some(mut assets) = world.resource_mut::<Assets>() {
        let (images, materials) = (model.images.into_iter(), model.materials.into_iter());
        images.for_each(|(name, image)| assets.insert(name, image));
        materials.for_each(|(name, material)| assets.insert(name, material));
        let meshes = model.meshes.into_iter();
        meshes.for_each(|(name, mesh)| assets.insert(name, mesh));
    }
    let placed = |affine| GlobalTransform { affine };
    let sun = Transform::default().looking_at(SUN).affine();
    _ = world.spawn((camera, placed(place.affine())));
    _ = world.spawn((DirectionalLight::default(), placed(sun)));
    for (mesh, place) in objects {
        _ = world.spawn((mesh, placed(place)));
    }
}
