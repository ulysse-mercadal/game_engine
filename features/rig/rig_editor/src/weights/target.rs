use super::settings::WeightSettings;
use edit_mesh_types::{EditMesh, EditableMesh, StoredMesh};
use editor_api::WorldView;
use editor_api::egui::Pos2;
use editor_api::ui_kit::tr;
use engine_api::Assets;
use engine_api::ecs::{ChildOf, Entity};
use glam::Affine3A;
use scene_editor_types::Projection;
use scene_types::GlobalTransform;
use skeleton_types::{Binding, Bone, Links, Skeleton, SkeletonBone, Skin, bone_ends, find_around};
use std::collections::HashMap;
use std::sync::Arc;

/// How far from a bone a click can be, in points.
const REACH: f32 = 10.0;

/// The mesh that the user paints, and the bone that gets the weights.
pub struct Target {
    pub object: Entity,
    /// The one of the mesh.
    pub path: String,
    pub mesh: Arc<EditMesh>,
    /// All those that the mesh is attached to.
    pub bones: Vec<SkeletonBone>,
    /// The name of the one that is painted.
    pub bone: String,
}

/// Why nothing can be painted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Missing {
    /// Nothing that is selected has to do with bones.
    Object,
    /// The mesh of this object comes from a file, which the user cannot change.
    Editable(Entity),
    /// The mesh is not read yet.
    Mesh,
}

impl Missing {
    /// What the user can do about it.
    pub fn help(self) -> &'static str {
        match self {
            Self::Object => tr("Select a mesh attached to bones, or one of its bones."),
            Self::Editable(_) => tr("This mesh comes from a file. Make it editable to paint it."),
            Self::Mesh => tr("The mesh is not read yet."),
        }
    }
}

impl Target {
    /// What the user paints: the selected mesh, or the last one if one of its bones is selected.
    /// The settings remember it.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `selected` - The last thing that the user selected.
    /// * `settings` - What was painted before.
    ///
    /// # Errors
    ///
    /// If nothing can be painted.
    pub fn find(
        world: WorldView,
        selected: Option<Entity>,
        settings: &mut WeightSettings,
    ) -> Result<Self, Missing> {
        let selected = selected.ok_or(Missing::Object)?;
        let object = attached(world, selected, settings.object).ok_or(Missing::Object)?;
        settings.object = Some(object);
        let mesh = world.get::<EditableMesh>(object);
        let path = mesh.ok_or(Missing::Editable(object))?.path.clone();
        let bones = bones_of(world, object).ok_or(Missing::Object)?;
        let is_known = |name: &String| bones.iter().any(|bone| bone.name == *name);
        let bone = world.get::<Bone>(selected).map(|bone| bone.name.clone());
        let bone = bone.filter(is_known);
        let bone = bone.or_else(|| Some(settings.bone.clone()).filter(is_known));
        let first = || bones.first().map(|bone| bone.name.clone());
        settings.bone = bone.or_else(first).ok_or(Missing::Object)?;
        let assets = world.resource::<Assets>().ok_or(Missing::Mesh)?;
        let mesh = assets.get::<StoredMesh>(&path).ok_or(Missing::Mesh)?;
        Ok(Self {
            object,
            mesh: mesh.0.clone(),
            path,
            bone: settings.bone.clone(),
            bones,
        })
    }

    /// Where the mesh is in the world, and the move of each bone in its space. `None` if it is
    /// flat.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    pub fn pose(&self, world: WorldView) -> Option<(Affine3A, HashMap<String, Affine3A>)> {
        let place = |entity| Some(world.get::<GlobalTransform>(entity)?.affine);
        let mesh = place(self.object)?;
        let names = self.bones.iter().map(|bone| bone.name.as_str());
        let found = find_around(&View(world), self.object, names).into_iter();
        let skeleton = Skeleton {
            bones: self.bones.clone(),
        };
        let moves = skeleton.moves(&mesh, found.map(|bone| place(bone?)))?;
        let names = self.bones.iter().map(|bone| bone.name.clone());
        Some((mesh, names.zip(moves).collect()))
    }

    /// The entity of a bone of the mesh, if it is still there.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `name` - The one of the bone.
    pub fn entity_of(&self, world: WorldView, name: &str) -> Option<Entity> {
        let found = find_around(&View(world), self.object, std::iter::once(name));
        found.into_iter().next().flatten()
    }

    /// The bone of the mesh that is drawn at a place of the screen.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `projection` - Where points are on the screen.
    /// * `place` - Where the mouse is.
    pub fn bone_at(
        &self,
        world: WorldView,
        projection: &Projection,
        place: Pos2,
    ) -> Option<Entity> {
        let links = View(world);
        let position = |entity| Some(world.get::<GlobalTransform>(entity)?.position());
        let names = self.bones.iter().map(|bone| bone.name.as_str());
        let bones = find_around(&links, self.object, names)
            .into_iter()
            .flatten();
        let near = bones.filter_map(|bone| {
            let start = position(bone)?;
            let ends = bone_ends(&links, position, bone).into_iter();
            let lines = ends.filter_map(|end| projection.line([start, end]));
            let closest = lines
                .map(|line| distance(line, place))
                .min_by(f32::total_cmp)?;
            (closest <= REACH).then_some((closest, bone))
        });
        let closest = near.min_by(|(a, _), (b, _)| a.total_cmp(b));
        closest.map(|(_, bone)| bone)
    }
}

/// How far a point is from a line that has two ends.
///
/// # Arguments
///
/// * `line` - Its two ends.
/// * `point` - Where to measure from.
fn distance(line: [Pos2; 2], point: Pos2) -> f32 {
    let [a, b] = line;
    let side = b - a;
    let along = (point - a).dot(side) / side.length_sq().max(f32::MIN_POSITIVE);
    a.lerp(b, along.clamp(0.0, 1.0)).distance(point)
}

/// The object with a mesh that something selected is about.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `selected` - A mesh, or a bone.
/// * `last` - The one that was painted before, which comes first if several follow the bone.
fn attached(world: WorldView, selected: Entity, last: Option<Entity>) -> Option<Entity> {
    if world.get::<Skin>(selected).is_some() {
        return Some(selected);
    }
    world.get::<Bone>(selected)?;
    let all = world.query::<(Entity, &Skin)>();
    let all = all.iter().map(|(entity, _)| entity);
    let is_pulled = |object: &Entity| {
        let bones = bones_of(world, *object).unwrap_or_default();
        let names = bones.iter().map(|bone| bone.name.as_str());
        find_around(&View(world), *object, names).contains(&Some(selected))
    };
    let last = last.filter(|last| world.get::<Skin>(*last).is_some());
    last.into_iter().chain(all).find(is_pulled)
}

/// The bones that an object is attached to.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `object` - What has the mesh.
fn bones_of(world: WorldView, object: Entity) -> Option<Vec<SkeletonBone>> {
    let skin = world.get::<Skin>(object)?;
    if let Some(binding) = world.get::<Binding>(object) {
        return Some(binding.bones.clone());
    }
    let assets = world.resource::<Assets>()?;
    Some(assets.get::<Skeleton>(&skin.skeleton)?.bones.clone())
}

/// To find bones from the editor.
struct View<'a>(WorldView<'a>);

impl Links for View<'_> {
    fn parent(&self, entity: Entity) -> Option<Entity> {
        self.0.get::<ChildOf>(entity).map(|link| link.0)
    }

    fn children(&self, entity: Entity) -> &[Entity] {
        self.0.sources::<ChildOf>(entity)
    }

    fn bone<R>(&self, entity: Entity, read: impl FnOnce(&str) -> R) -> Option<R> {
        self.0.get::<Bone>(entity).map(|bone| read(&bone.name))
    }
}
