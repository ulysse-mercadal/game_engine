//! The model that is painted, as the view shows it.

use crate::settings::PaintSettings;
use crate::target::Target;
use editor_api::{Lens, Viewpoint, WorldView};
use engine_api::Assets;
use glam::{Affine3A, UVec2, Vec2, Vec3};
use paint_types::{
    Canvas, Corner, Cover, FlatCanvas, Look, ModelCanvas, Rules, Seams, Triangle, UvTriangle,
};
use scene_editor_types::Projection;
use scene_types::{GlobalTransform, Image, Mesh};
use std::sync::Arc;

/// What takes time to compute, kept until something changes.
#[derive(Default)]
pub struct Surfaces {
    model: Option<(ModelKey, Vec<ModelCanvas>)>,
    seams: Option<(SeamsKey, Arc<Seams>)>,
    flat: Option<FlatCanvas>,
}

#[derive(Clone, PartialEq)]
struct ModelKey {
    /// Revisions of the meshes that are painted, and of the others.
    meshes: [Vec<u64>; 2],
    place: Affine3A,
    eye: Viewpoint,
    look: Look,
    cover: Cover,
    rules: Rules,
    symmetry: [bool; 3],
}

#[derive(Clone, PartialEq)]
struct SeamsKey {
    meshes: Vec<u64>,
    cover: Cover,
    margin: u32,
}

impl Surfaces {
    pub fn flat(&mut self, canvas: FlatCanvas) -> &dyn Canvas {
        self.flat.insert(canvas)
    }

    /// One for the model, and one for each side that is painted along. None if there is no
    /// model to paint.
    pub fn model(
        &mut self,
        world: WorldView,
        projection: &Projection,
        target: &Target,
        settings: &PaintSettings,
    ) -> &[ModelCanvas] {
        let Some(key) = ModelKey::new(world, projection, target, settings) else {
            return &[];
        };
        if self.model.as_ref().is_none_or(|(known, _)| *known != key) {
            let canvases = key.build(world, target);
            self.model = Some((key, canvases));
        }
        self.model.as_ref().map_or(&[], |(_, canvases)| canvases)
    }

    pub fn seams(&mut self, world: WorldView, target: &Target, margin: u32) -> Arc<Seams> {
        let find = || {
            let assets = world.resource::<Assets>()?;
            Some(SeamsKey {
                meshes: revisions(&assets, &target.meshes),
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
        let meshes = assets.map(|assets| meshes(assets, &target.meshes));
        let triangles = meshes.into_iter().flatten().flat_map(uv_triangles);
        let seams = Arc::new(Seams::new(key.cover, triangles, margin));
        self.seams = Some((key, seams.clone()));
        seams
    }
}

fn meshes<'a>(assets: &'a Assets, names: &'a [String]) -> impl Iterator<Item = &'a Mesh> {
    names.iter().filter_map(|name| assets.get(name))
}

fn revisions(assets: &Assets, names: &[String]) -> Vec<u64> {
    let known = |name: &String| Some(assets.get_with_revision::<Mesh>(name)?.1);
    names.iter().filter_map(known).collect()
}

fn cover(assets: &Assets, target: &Target) -> Option<Cover> {
    let image = assets.get::<Image>(target.image.as_ref().ok()?)?;
    Some(Cover {
        size: UVec2::from(image.size()),
        wrap: image.wrap,
    })
}

/// Where the triangles of a mesh are in its images.
pub fn uv_triangles(mesh: &Mesh) -> impl Iterator<Item = UvTriangle> {
    let corners = mesh.indices().chunks_exact(3);
    corners.map(|corners| {
        let corner = |index: usize| Vec2::from(mesh.vertices()[corners[index] as usize].uv);
        UvTriangle([corner(0), corner(1), corner(2)])
    })
}

/// Whether the mesh says where its images go.
pub fn has_uvs(mesh: &Mesh) -> bool {
    let mut triangles = uv_triangles(mesh);
    triangles.any(|UvTriangle([a, b, c])| (b - a).perp_dot(c - a) != 0.0)
}

impl ModelKey {
    fn new(
        world: WorldView,
        projection: &Projection,
        target: &Target,
        settings: &PaintSettings,
    ) -> Option<Self> {
        let assets = world.resource::<Assets>()?;
        let meshes = [&target.meshes, &target.others].map(|names| revisions(&assets, names));
        if meshes[0].is_empty() {
            return None;
        }
        let area = projection.area();
        let eye = *projection.eye();
        Some(Self {
            meshes,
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
                // Nobody sees the back otherwise.
                skips_back: settings.skips_back || !target.material.double_sided,
                fades_sides: settings.fades_sides,
            },
            symmetry: settings.symmetry,
        })
    }

    fn build(&self, world: WorldView, target: &Target) -> Vec<ModelCanvas> {
        let assets = world.resource::<Assets>();
        let Some(assets) = assets.as_deref() else {
            return Vec::new();
        };
        let to_eye = Affine3A::from_mat4(self.eye.to_eye()) * self.place;
        let sides = mirrors(self.symmetry);
        let canvases = sides.map(|side| {
            let to_eye = to_eye * Affine3A::from_scale(side);
            let triangles = |names| meshes(assets, names).flat_map(|it| triangles(it, to_eye));
            let painted = triangles(&target.meshes).collect();
            ModelCanvas::new(painted, self.look, self.cover, self.rules)
                .with_others(triangles(&target.others))
        });
        canvases.collect()
    }
}

/// The scales that turn a model into each of the sides to paint, itself first.
fn mirrors(symmetry: [bool; 3]) -> impl Iterator<Item = Vec3> {
    let all = (0..8).filter(move |side| (0..3).all(|axis| side >> axis & 1 == 0 || symmetry[axis]));
    all.map(|side| {
        let sign = |axis: usize| if side >> axis & 1 == 0 { 1.0 } else { -1.0 };
        Vec3::new(sign(0), sign(1), sign(2))
    })
}

fn triangles(mesh: &Mesh, to_eye: Affine3A) -> Vec<Triangle> {
    let of_normals = to_eye.matrix3.inverse().transpose();
    let corners = mesh.vertices().iter().map(|vertex| Corner {
        place: to_eye.transform_point3(vertex.position.into()),
        normal: (of_normals * Vec3::from(vertex.normal)).normalize_or_zero(),
        uv: vertex.uv.into(),
    });
    let corners: Vec<_> = corners.collect();
    // A mirror turns the triangles over.
    let order = match to_eye.matrix3.determinant() < 0.0 {
        true => [0, 2, 1],
        false => [0, 1, 2],
    };
    let triangles = mesh.indices().chunks_exact(3);
    let triangles = triangles.map(|of| order.map(|corner| corners[of[corner] as usize]));
    triangles.collect()
}

pub fn as_canvases(models: &[ModelCanvas]) -> Vec<&dyn Canvas> {
    models.iter().map(|model| model as &dyn Canvas).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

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
