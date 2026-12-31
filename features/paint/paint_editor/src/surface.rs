//! The model that is painted, as the view shows it.

use crate::settings::PaintSettings;
use crate::target::Target;
use editor_api::{Lens, Viewpoint, WorldView};
use engine_api::ecs::Entity;
use engine_api::{Assets, Extensions};
use glam::{Affine3A, UVec2, Vec2, Vec3};
use paint_types::{
    Canvas, Corner, Cover, FlatCanvas, Look, ModelCanvas, Rules, Seams, Triangle, UvTriangle,
};
use scene_editor_types::{MeshShapes, Projection};
use scene_types::{DrawnMeshes, GlobalTransform, Image, Material, Mesh, MeshInstance};
use std::borrow::Cow;
use std::collections::BTreeSet;
use std::sync::Arc;

/// What takes time to compute, kept until something changes.
#[derive(Default)]
pub struct Surfaces {
    model: Option<(ModelKey, Vec<ModelCanvas>)>,
    seams: Option<(SeamsKey, Arc<Seams>)>,
    flat: Option<FlatCanvas>,
}

/// Where the models are, with what gives them their shape.
#[derive(Clone, Copy)]
pub struct Scene<'a> {
    pub world: WorldView<'a>,
    pub extensions: &'a Extensions,
}

impl Scene<'_> {
    /// How the pose of an object changes one of its meshes now. `None` if it does not.
    ///
    /// # Arguments
    ///
    /// * `object` - The object.
    /// * `name` - The name of the mesh.
    fn pose(&self, object: Entity, name: &str) -> Option<u64> {
        let assets = self.world.resource::<Assets>()?;
        let mesh = assets.get::<Mesh>(name)?;
        let mut shapes = self.extensions.get::<MeshShapes>();
        shapes.find_map(|it| it.call(|it| it.pose(self.world, object, name, mesh))?)
    }

    /// The meshes of an object that are loaded, as its pose shows them.
    ///
    /// # Arguments
    ///
    /// * `assets` - The files of the project that are loaded.
    /// * `object` - The object.
    /// * `names` - The names of the meshes.
    fn meshes<'a>(
        &self,
        assets: &'a Assets,
        object: Entity,
        names: &'a [String],
    ) -> impl Iterator<Item = Cow<'a, Mesh>> {
        names.iter().filter_map(move |name| {
            let mesh = assets.get::<Mesh>(name)?;
            let mut shapes = self.extensions.get::<MeshShapes>();
            let bent =
                shapes.find_map(|it| it.call(|it| it.shape(self.world, object, name, mesh))?);
            Some(bent.map_or(Cow::Borrowed(mesh), Cow::Owned))
        })
    }
}

#[derive(Clone, PartialEq)]
struct ModelKey {
    /// Revisions of the meshes that are painted, and of the others.
    meshes: [Vec<u64>; 2],
    /// See [`Scene::pose`].
    poses: Vec<Option<u64>>,
    place: Affine3A,
    eye: Viewpoint,
    look: Look,
    cover: Cover,
    rules: Rules,
    symmetry: [bool; 3],
}

#[derive(Clone, PartialEq)]
struct SeamsKey {
    /// Revisions of the meshes that show the image, on any object.
    meshes: Vec<u64>,
    cover: Cover,
    margin: u32,
}

impl Surfaces {
    /// Keeps the image as it is shown flat, for the brush.
    ///
    /// # Arguments
    ///
    /// * `canvas` - Where the image is on the screen.
    pub fn flat(&mut self, canvas: FlatCanvas) -> &dyn Canvas {
        self.flat.insert(canvas)
    }

    /// One for the model, and one for each side that is painted along. None if there is no
    /// model to paint.
    ///
    /// # Arguments
    ///
    /// * `scene` - Where the model is.
    /// * `projection` - Where the points of the world are on the screen.
    /// * `target` - What is painted.
    /// * `settings` - What the user chose to paint with.
    pub fn model(
        &mut self,
        scene: Scene,
        projection: &Projection,
        target: &Target,
        settings: &PaintSettings,
    ) -> &[ModelCanvas] {
        let Some(key) = ModelKey::new(scene, projection, target, settings) else {
            return &[];
        };
        if self.model.as_ref().is_none_or(|(known, _)| *known != key) {
            let canvases = key.build(scene, target);
            self.model = Some((key, canvases));
        }
        self.model.as_ref().map_or(&[], |(_, canvases)| canvases)
    }

    /// What follows the pixels that the model shows. The pixels that other objects show follow
    /// nothing. It is only computed again when one of these meshes changed.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `target` - What is painted.
    /// * `margin` - How far it goes, in pixels.
    pub fn seams(&mut self, world: WorldView, target: &Target, margin: u32) -> Arc<Seams> {
        let names = meshes_showing(world, target);
        let find = || {
            let assets = world.resource::<Assets>()?;
            Some(SeamsKey {
                meshes: revisions(&assets, &names),
                cover: cover(&assets, target)?,
                margin,
            })
        };
        let Some(key) = find().filter(|key| key.margin > 0) else {
            return Arc::default();
        };
        if let Some((known, seams)) = &self.seams
            && *known == key
        {
            return seams.clone();
        }
        let assets = world.resource::<Assets>();
        let assets = assets.as_deref();
        let meshes = assets.map(|assets| meshes(assets, &names));
        let triangles = meshes.into_iter().flatten().flat_map(uv_triangles);
        let seams = Arc::new(Seams::new(key.cover, triangles, margin));
        self.seams = Some((key, seams.clone()));
        seams
    }
}

/// The names of the meshes that show the image that is painted: those of the target, and those of
/// every object with a material that has this image.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `target` - What is painted.
fn meshes_showing(world: WorldView, target: &Target) -> Vec<String> {
    let mut names: BTreeSet<_> = target.meshes.iter().cloned().collect();
    let (Some(assets), Ok(image)) = (world.resource::<Assets>(), &target.image) else {
        return names.into_iter().collect();
    };
    let shows = |(name, material): (&str, &Material)| {
        let images = &material.images;
        let images = [
            &images.color,
            &images.roughness_metallic,
            &images.normal,
            &images.occlusion,
            &images.emission,
        ];
        images
            .contains(&&Some(image.clone()))
            .then(|| name.to_owned())
    };
    let materials: BTreeSet<_> = assets.all::<Material>().filter_map(shows).collect();
    let own = world.query::<&MeshInstance>();
    let computed = world.query::<&DrawnMeshes>();
    let all = own.iter().chain(computed.iter().flat_map(|it| &it.0));
    let all = all.filter(|it| materials.contains(&it.material));
    names.extend(all.map(|it| it.mesh.clone()));
    names.into_iter().collect()
}

/// The meshes that are loaded.
///
/// # Arguments
///
/// * `assets` - The files of the project that are loaded.
/// * `names` - The meshes to find.
fn meshes<'a>(assets: &'a Assets, names: &'a [String]) -> impl Iterator<Item = &'a Mesh> {
    names.iter().filter_map(|name| assets.get(name))
}

/// How many times each mesh changed.
///
/// # Arguments
///
/// * `assets` - The files of the project that are loaded.
/// * `names` - The meshes to look at.
fn revisions(assets: &Assets, names: &[String]) -> Vec<u64> {
    let known = |name: &String| Some(assets.get_with_revision::<Mesh>(name)?.1);
    names.iter().filter_map(known).collect()
}

/// The size of the image that is painted, and how it goes on. `None` until it is read.
///
/// # Arguments
///
/// * `assets` - The files of the project that are loaded.
/// * `target` - What is painted.
fn cover(assets: &Assets, target: &Target) -> Option<Cover> {
    let image = assets.get::<Image>(target.image.as_ref().ok()?)?;
    Some(Cover {
        size: UVec2::from(image.size()),
        wrap: image.wrap,
    })
}

/// Where the triangles of a mesh are in its images.
///
/// # Arguments
///
/// * `mesh` - The mesh.
pub fn uv_triangles(mesh: &Mesh) -> impl Iterator<Item = UvTriangle> {
    let corners = mesh.indices().chunks_exact(3);
    corners.map(|corners| {
        let corner = |index: usize| Vec2::from(mesh.vertices()[corners[index] as usize].uv);
        UvTriangle([corner(0), corner(1), corner(2)])
    })
}

/// Whether the mesh says where its images go.
///
/// # Arguments
///
/// * `mesh` - The mesh.
pub fn has_uvs(mesh: &Mesh) -> bool {
    let mut triangles = uv_triangles(mesh);
    triangles.any(|UvTriangle([a, b, c])| (b - a).perp_dot(c - a) != 0.0)
}

impl ModelKey {
    /// What the model that is shown depends on. `None` if there is no image to paint. The back is
    /// only painted if the material shows it.
    ///
    /// # Arguments
    ///
    /// * `scene` - Where the model is.
    /// * `projection` - Where the points of the world are on the screen.
    /// * `target` - What is painted.
    /// * `settings` - What the user chose to paint with.
    fn new(
        scene: Scene,
        projection: &Projection,
        target: &Target,
        settings: &PaintSettings,
    ) -> Option<Self> {
        let world = scene.world;
        let assets = world.resource::<Assets>()?;
        let meshes = [&target.meshes, &target.others].map(|names| revisions(&assets, names));
        if meshes[0].is_empty() {
            return None;
        }
        let names = target.meshes.iter().chain(&target.others);
        let poses = names.map(|name| scene.pose(target.object, name));
        let area = projection.area();
        let eye = *projection.eye();
        Some(Self {
            meshes,
            poses: poses.collect(),
            place: world.get::<GlobalTransform>(target.object)?.affine,
            look: Look {
                min: Vec2::new(area.min.x, area.min.y),
                size: Vec2::new(area.width(), area.height()),
                scale: projection.scale(),
                is_perspective: matches!(eye.lens, Lens::Perspective { .. }),
                near: eye.near,
            },
            eye,
            cover: cover(&assets, target)?,
            rules: Rules {
                skips_hidden: settings.skips_hidden,
                skips_back: settings.skips_back || !target.material.double_sided,
                fades_sides: settings.fades_sides,
            },
            symmetry: settings.symmetry,
        })
    }

    /// Computes what the brush needs to paint the model.
    ///
    /// # Arguments
    ///
    /// * `scene` - Where the model is.
    /// * `target` - What is painted.
    fn build(&self, scene: Scene, target: &Target) -> Vec<ModelCanvas> {
        let assets = scene.world.resource::<Assets>();
        let Some(assets) = assets.as_deref() else {
            return Vec::new();
        };
        let to_eye = Affine3A::from_mat4(self.eye.to_eye()) * self.place;
        let bent = [&target.meshes, &target.others].map(|names| {
            let meshes = scene.meshes(assets, target.object, names);
            meshes.collect::<Vec<_>>()
        });
        let sides = mirrors(self.symmetry);
        let canvases = sides.map(|side| {
            let to_eye = to_eye * Affine3A::from_scale(side);
            let [painted, others] = bent.each_ref().map(|meshes| {
                let triangles = meshes.iter().flat_map(|mesh| triangles(mesh, to_eye));
                triangles.collect::<Vec<_>>()
            });
            ModelCanvas::new(painted, self.look, self.cover, self.rules).with_others(others)
        });
        canvases.collect()
    }
}

/// The scales that turn a model into each of the sides to paint, itself first.
///
/// # Arguments
///
/// * `symmetry` - Whether to paint the other side too, for each axis.
fn mirrors(symmetry: [bool; 3]) -> impl Iterator<Item = Vec3> {
    let all = (0..8).filter(move |side| (0..3).all(|axis| side >> axis & 1 == 0 || symmetry[axis]));
    all.map(|side| {
        let sign = |axis: usize| if side >> axis & 1 == 0 { 1.0 } else { -1.0 };
        Vec3::new(sign(0), sign(1), sign(2))
    })
}

/// The triangles of a mesh, from the eye. A mirror turns the triangles over, so their corners are
/// put in the other order.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `to_eye` - From the mesh to the eye.
fn triangles(mesh: &Mesh, to_eye: Affine3A) -> Vec<Triangle> {
    let of_normals = to_eye.matrix3.inverse().transpose();
    let corners = mesh.vertices().iter().map(|vertex| Corner {
        place: to_eye.transform_point3(vertex.position.into()),
        normal: (of_normals * Vec3::from(vertex.normal)).normalize_or_zero(),
        uv: vertex.uv.into(),
    });
    let corners: Vec<_> = corners.collect();
    let order = match to_eye.matrix3.determinant() < 0.0 {
        true => [0, 2, 1],
        false => [0, 1, 2],
    };
    let triangles = mesh.indices().chunks_exact(3);
    let triangles = triangles.map(|of| order.map(|corner| corners[of[corner] as usize]));
    triangles.collect()
}

/// The same models, as something to paint on.
///
/// # Arguments
///
/// * `models` - The model, and its other sides.
pub fn as_canvases(models: &[ModelCanvas]) -> Vec<&dyn Canvas> {
    models.iter().map(|model| model as &dyn Canvas).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_api::ecs::World;
    use material_editor_types::{MaterialSlot, SlotPart, parts_of};
    use paint_types::Pixels;
    use scene_types::Vertex;

    const IMAGE: &str = "textures/Atlas.png";
    /// Side of the image, in pixels.
    const SIDE: u32 = 32;

    /// Puts in the scene an object that shows a square of the image.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `name` - The one of its mesh.
    /// * `material` - What it is made of.
    /// * `left` - The first column that it shows, of the 8 that it does.
    fn show(world: &mut World, name: &str, material: &str, left: f32) -> Entity {
        let corners = [[0.0, 0.0], [8.0, 0.0], [8.0, 8.0], [0.0, 8.0]];
        let corners = corners.map(|[x, y]| Vertex {
            position: [x, y, 0.0],
            uv: [(left + x) / SIDE as f32, y / SIDE as f32],
            ..Vertex::default()
        });
        let mesh = Mesh::new(corners.to_vec(), vec![0, 1, 2, 0, 2, 3]).unwrap();
        world.resource_mut::<Assets>().unwrap().insert(name, mesh);
        let instance = MeshInstance {
            mesh: name.to_owned(),
            material: material.to_owned(),
        };
        world.spawn(instance).unwrap()
    }

    /// The object that is painted shows the columns 0 to 7. The two others start at the columns 10
    /// and 20, one with the same material and one with another.
    #[test]
    fn seams_leave_what_other_objects_show() {
        let part = SlotPart {
            label: "Color",
            channels: [true; 4],
            is_color: true,
        };
        let slot = MaterialSlot {
            id: "test.color",
            label: "Color",
            order: 0,
            parts: &[],
            suffix: "color",
            image: |images| &mut images.color,
            blank: |_| [0; 4],
            prepare: |_| {},
        };
        let mut world = World::new();
        let mut assets = Assets::default();
        assets.insert(IMAGE, Image::filled([SIDE; 2], [0; 4]).unwrap());
        let mut material = Material::default();
        material.images.color = Some(IMAGE.to_owned());
        assets.insert("own", material.clone());
        let mut glowing = Material::default();
        glowing.images.emission = Some(IMAGE.to_owned());
        assets.insert("glowing", glowing);
        world.insert_resource(assets);
        let object = show(&mut world, "painted", "own", 0.0);
        let target = Target {
            object,
            user: parts_of(WorldView::new(&world), object).remove(0),
            meshes: vec!["painted".to_owned()],
            others: Vec::new(),
            material,
            slot,
            part,
            image: Ok(IMAGE.to_owned()),
        };
        let mut surfaces = Surfaces::default();
        let mut columns = |world: &World| {
            let seams = surfaces.seams(WorldView::new(world), &target, 4);
            let mut pixels = Pixels::new([SIDE; 2], vec![0; (SIDE * SIDE * 4) as usize]);
            let mut found = BTreeSet::new();
            for index in (0..SIDE * SIDE).filter(|index| index % SIDE < 8) {
                seams.spread(&mut pixels, index, |index| _ = found.insert(index));
            }
            let beside = found.into_iter().filter(|index| index / SIDE < 8);
            let columns: BTreeSet<_> = beside.map(|index| index % SIDE).collect();
            let right = columns.into_iter().filter(|column| *column < 24);
            right.collect::<Vec<_>>()
        };
        assert_eq!(columns(&world), [8, 9, 10, 11]);
        show(&mut world, "same", "own", 10.0);
        assert_eq!(columns(&world), [8]);
        show(&mut world, "plain", "", 8.0);
        assert_eq!(columns(&world), [8]);
        show(&mut world, "other", "glowing", 8.0);
        assert!(columns(&world).is_empty());
    }

    #[test]
    fn each_axis_of_symmetry_doubles_the_sides() {
        let sides = |symmetry| mirrors(symmetry).collect::<Vec<_>>();
        assert_eq!(sides([false; 3]), [Vec3::ONE]);
        assert_eq!(
            sides([false, true, false]),
            [Vec3::ONE, Vec3::new(1.0, -1.0, 1.0)]
        );
        assert_eq!(sides([true; 3]).len(), 8);
    }

    #[test]
    fn a_mirrored_model_still_shows_its_front() {
        let mesh = Mesh::cuboid(Vec3::ONE);
        let to_eye = Affine3A::from_translation(Vec3::NEG_Z * 5.0);
        for side in mirrors([true, true, false]) {
            for [a, b, c] in triangles(&mesh, to_eye * Affine3A::from_scale(side)) {
                let normal = (b.place - a.place).cross(c.place - a.place);
                assert!(normal.dot(a.normal) > 0.0);
            }
        }
    }
}
