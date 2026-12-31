use crate::target::Space;
use crate::trail::Method;
use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use editor_api::ui_kit::tr;
use editor_api::{ActionError, WorldView};
use engine_api::ecs::Resource;
use engine_api::{Assets, Task, Tasks};
use glam::{Affine3A, Mat3, Vec2, Vec3};
use import_types::ColorMap;
use sculpt_editor_types::SculptBrushKind;
use sculpt_types::{Laying, Mark, Pattern, Reach, SculptCamera, TextureLook, top_for};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

/// An image that changes what a brush does in each place.
#[derive(Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Default)]
pub struct BrushTexture {
    /// The path of the image in the project. Empty for none.
    pub image: String,
    pub look: TextureLook,
}

/// How the user sees the world.
#[derive(Reflect, Clone, Copy, Debug, PartialEq)]
#[reflect(Default)]
pub struct View {
    /// Where they look from.
    pub from: Vec3,
    /// Where they look, in the middle of the screen.
    pub ahead: Vec3,
    /// What is up on their screen.
    pub up: Vec3,
    /// Without perspective: what is far looks as large as what is close.
    pub is_flat: bool,
}

impl Default for View {
    fn default() -> Self {
        Self {
            from: Vec3::ZERO,
            ahead: Vec3::NEG_Z,
            up: Vec3::Y,
            is_flat: false,
        }
    }
}

/// The images of the brushes, that are read in the background. It is in the session.
#[derive(Resource, Default)]
#[resource(id = "sculpt.images")]
pub struct BrushImages {
    /// The revision of the files that they come from.
    revision: u64,
    /// By path.
    all: HashMap<String, Reading>,
}

/// An image that is being read, or that was.
enum Reading {
    Running(Task<Result<Pattern, ActionError>>),
    Done(Option<Pattern>),
}

/// What there is for the path of an image.
#[derive(Clone)]
pub enum Found {
    /// The brush has no image.
    Nothing,
    /// The image is being read.
    Soon,
    /// The file is not there, or is not an image.
    Broken,
    Ready(Pattern),
}

impl Found {
    /// Whether the image cannot be read.
    pub fn is_broken(&self) -> bool {
        matches!(self, Self::Broken)
    }
}

impl BrushTexture {
    /// How the image is laid by a brush. Only some of them can go where its colors say, and only if it is laid from one
    /// side.
    ///
    /// # Arguments
    ///
    /// * `kind` - The brush.
    pub fn look(&self, kind: &SculptBrushKind) -> TextureLook {
        TextureLook {
            follows: self.look.follows && kind.reach != Reach::Start,
            is_relief: self.look.is_relief && has_relief(self.look.laying, kind),
            ..self.look
        }
    }

    /// Where the image is on the disk. `None` without one.
    ///
    /// # Arguments
    ///
    /// * `world` - Has the folder of the project.
    ///
    /// # Errors
    ///
    /// If the file does not exist.
    pub fn file(&self, world: WorldView) -> Result<Option<PathBuf>, ActionError> {
        let file = file_of(world, &self.image);
        let is_there = file.as_ref().is_some_and(|file| file.is_file());
        if !self.image.is_empty() && !is_there {
            return Err(ActionError::new(tr("The file does not exist")));
        }
        Ok(file)
    }
}

impl View {
    /// What someone sees who looks at a place, with the top of the scene up.
    ///
    /// # Arguments
    ///
    /// * `from` - Where they are.
    /// * `to` - The place.
    pub fn toward(from: Vec3, to: Vec3) -> Self {
        let ahead = (to - from).normalize_or(Vec3::NEG_Z);
        Self {
            from,
            ahead,
            up: top_for(-ahead),
            is_flat: false,
        }
    }

    /// The axes of the screen: to the right, up, and toward the user.
    pub fn axes(&self) -> Mat3 {
        let back = -self.ahead.normalize_or(Vec3::NEG_Z);
        let right = self.up.cross(back).try_normalize();
        let right = right.unwrap_or_else(|| back.any_orthonormal_vector());
        Mat3::from_cols(right, back.cross(right), back)
    }

    /// The same view in the space of a mesh.
    ///
    /// # Arguments
    ///
    /// * `space` - Where the mesh is.
    pub fn camera(&self, space: &Space) -> SculptCamera {
        let to_eye = Affine3A::from_mat3_translation(self.axes(), self.from).inverse();
        SculptCamera {
            to_eye: to_eye * space.to_world,
            is_flat: self.is_flat,
        }
    }
}

impl BrushImages {
    /// Looks for an image, and starts to read it if nobody did.
    ///
    /// # Arguments
    ///
    /// * `world` - Has the folder of the project.
    /// * `path` - The path of the image. Empty for none.
    pub fn find(&mut self, world: WorldView, path: &str) -> Found {
        if path.is_empty() {
            return Found::Nothing;
        }
        let revision = world.resource::<Assets>().map(|it| it.files_revision());
        let revision = revision.unwrap_or_default();
        if self.revision != revision {
            self.revision = revision;
            self.all.clear();
        }
        if !self.all.contains_key(path) {
            let Some((file, tasks)) = file_of(world, path).zip(world.resource::<Tasks>()) else {
                return Found::Broken;
            };
            let task = tasks.start(move || read(file));
            self.all.insert(path.to_owned(), Reading::Running(task));
        }
        self.all
            .get_mut(path)
            .map_or(Found::Nothing, Reading::found)
    }

    /// Lets go of the images that no brush in the hand of the user has.
    ///
    /// # Arguments
    ///
    /// * `used` - The paths of the others.
    pub fn keep(&mut self, used: &[String]) {
        self.all.retain(|path, _| used.contains(path));
    }
}

impl Reading {
    /// What there is now.
    fn found(&mut self) -> Found {
        if let Self::Running(task) = self {
            let Some(result) = task.take() else {
                return Found::Soon;
            };
            *self = Self::Done(result.ok().and_then(Result::ok));
        }
        match self {
            Self::Done(Some(pattern)) => Found::Ready(pattern.clone()),
            _ => Found::Broken,
        }
    }
}

/// Whether the image of a brush changes what it does. A face is in a group or not, whatever the image is.
///
/// # Arguments
///
/// * `kind` - The brush.
pub fn reads_texture(kind: &SculptBrushKind) -> bool {
    !matches!(kind.mark, Some(Mark::Group))
}

/// Whether an image can go where a brush goes. A brush that touches the surface once does not go anywhere yet.
///
/// # Arguments
///
/// * `kind` - The brush.
/// * `method` - How it follows the mouse.
pub fn can_follow(kind: &SculptBrushKind, method: Method) -> bool {
    kind.reach != Reach::Start && !method.is_single()
}

/// Whether the colors of an image can say where a brush goes.
///
/// # Arguments
///
/// * `laying` - How the image is laid.
/// * `kind` - The brush.
pub fn has_relief(laying: Laying, kind: &SculptBrushKind) -> bool {
    kind.reads_relief && laying != Laying::Object
}

/// Where the file of an image is. `None` without one.
///
/// # Arguments
///
/// * `world` - Has the folder of the project.
/// * `path` - The path of the image in it.
fn file_of(world: WorldView, path: &str) -> Option<PathBuf> {
    let assets = world.resource::<Assets>()?;
    (!path.is_empty()).then(|| assets.folder.join(path))
}

/// Reads an image.
///
/// # Arguments
///
/// * `file` - Where it is.
///
/// # Errors
///
/// If it is not there, or is not an image.
pub fn read(file: PathBuf) -> Result<Pattern, ActionError> {
    let content = std::fs::read(file).ok();
    let colors = content.and_then(|content| ColorMap::decode(&content).ok());
    let colors = colors.ok_or_else(|| ActionError::new(tr("The image cannot be read.")))?;
    Ok(Arc::new(move |place| {
        colors.mixed(Vec2::new(place.x, 1.0 - place.y))
    }))
}
