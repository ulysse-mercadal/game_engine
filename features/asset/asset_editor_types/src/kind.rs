use editor_api::egui::TextureId;
use editor_api::ui_kit::Icon;
use editor_api::{Commands, PanelContext, Thumbnail, WorldView};
use engine_api::{Extensions, Spawn};
use std::path::Path;

engine_api::extension_point! {
    /// Kinds of files that the panel of the assets knows.
    pub AssetKinds("asset.kinds"): dyn AssetKind
}

/// Files that are used in the same way, such as models.
pub trait AssetKind: Send + Sync {
    /// A stable name, prefixed by the plugin, for
    /// [`FieldKind::File`](editor_api::FieldKind::File).
    fn id(&self) -> &'static str;

    /// What the user reads, in the plural.
    fn label(&self) -> &'static str;

    /// The icon of the files of this kind. The user sees it in place of the picture when
    /// there is none.
    fn icon(&self) -> Icon;

    /// Names of the files end with one of these, in lower case and without the dot.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    fn extensions(&self, world: WorldView) -> Vec<String>;

    /// The object that a file becomes in the scene, without its place. `None` for a
    /// file that is not an object.
    ///
    /// # Arguments
    ///
    /// * `path` - The file, from the folder of the assets.
    fn spawn(&self, path: &str) -> Option<Spawn> {
        _ = path;
        None
    }

    /// Whether [`open`](Self::open) does something.
    fn can_open(&self) -> bool {
        false
    }

    /// Opens a file, such as a scene.
    ///
    /// # Arguments
    ///
    /// * `path` - The file, from the folder of the assets.
    /// * `commands` - What opens it.
    fn open(&self, path: &str, commands: &mut Commands) {
        _ = (path, commands);
    }

    /// What draws a small picture of a file. Without one, the user sees the icon.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `path` - The file, from the folder of the assets.
    fn thumbnail(&self, world: WorldView, path: &str) -> Option<Box<dyn Thumbnail>> {
        _ = (world, path);
        None
    }

    /// Paths of the files that this one needs, from its own folder. They are copied
    /// along with it.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `file` - The file, which can be anywhere on the disk.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be read.
    fn related(&self, world: WorldView, file: &Path) -> Result<Vec<String>, String> {
        _ = (world, file);
        Ok(Vec::new())
    }
}

/// What an [`AssetKind`] says about itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KindInfo {
    pub id: &'static str,
    pub label: &'static str,
    pub icon: Icon,
    pub extensions: Vec<String>,
}

impl KindInfo {
    /// Whether a file is of this kind.
    ///
    /// # Arguments
    ///
    /// * `path` - The file, from the folder of the assets.
    pub fn includes(&self, path: &str) -> bool {
        let extension = extension_of(path);
        self.extensions.contains(&extension)
    }
}

/// Every kind, in the order of their names.
///
/// # Arguments
///
/// * `extensions` - Where the kinds are.
/// * `world` - The scene.
pub fn kinds(extensions: &Extensions, world: WorldView) -> Vec<KindInfo> {
    let kinds = extensions.get::<AssetKinds>().filter_map(|kind| {
        kind.call(|kind| KindInfo {
            id: kind.id(),
            label: kind.label(),
            icon: kind.icon(),
            extensions: kind.extensions(world),
        })
    });
    let mut kinds: Vec<_> = kinds.collect();
    kinds.sort_by_key(|kind| kind.label);
    kinds
}

/// The one of a file.
///
/// # Arguments
///
/// * `kinds` - The kinds to look in.
/// * `path` - The file, from the folder of the assets.
pub fn kind_of<'a>(kinds: &'a [KindInfo], path: &str) -> Option<&'a KindInfo> {
    kinds.iter().find(|kind| kind.includes(path))
}

/// See [`AssetKind::spawn`].
///
/// # Arguments
///
/// * `extensions` - Where the kinds are.
/// * `world` - The scene.
/// * `path` - The file, from the folder of the assets.
pub fn spawn(extensions: &Extensions, world: WorldView, path: &str) -> Option<Spawn> {
    with_kind(extensions, world, path, |kind| kind.spawn(path)).flatten()
}

/// See [`AssetKind::can_open`].
///
/// # Arguments
///
/// * `extensions` - Where the kinds are.
/// * `world` - The scene.
/// * `path` - The file, from the folder of the assets.
pub fn can_open(extensions: &Extensions, world: WorldView, path: &str) -> bool {
    with_kind(extensions, world, path, |kind| kind.can_open()).unwrap_or(false)
}

/// See [`AssetKind::open`].
///
/// # Arguments
///
/// * `extensions` - Where the kinds are.
/// * `world` - The scene.
/// * `path` - The file, from the folder of the assets.
/// * `commands` - What opens it.
pub fn open(extensions: &Extensions, world: WorldView, path: &str, commands: &mut Commands) {
    with_kind(extensions, world, path, |kind| kind.open(path, commands));
}

/// The picture of a file, to call at each frame where it is shown. See
/// [`AssetKind::thumbnail`].
///
/// # Arguments
///
/// * `ctx` - What the panel can read and change.
/// * `path` - The file, from the folder of the assets.
pub fn picture(ctx: &mut PanelContext, path: &str) -> Option<TextureId> {
    let (extensions, world) = (ctx.extensions, ctx.world);
    ctx.thumbnails.get(path, || {
        with_kind(extensions, world, path, |kind| kind.thumbnail(world, path)).flatten()
    })
}

/// See [`AssetKind::related`].
///
/// # Arguments
///
/// * `extensions` - Where the kinds are.
/// * `world` - The scene.
/// * `file` - The file, which can be anywhere on the disk.
///
/// # Errors
///
/// Fails if the file cannot be read.
pub fn related(
    extensions: &Extensions,
    world: WorldView,
    file: &Path,
) -> Result<Vec<String>, String> {
    let path = file.to_string_lossy();
    let related = with_kind(extensions, world, &path, |kind| kind.related(world, file));
    related.unwrap_or_else(|| Ok(Vec::new()))
}

/// Asks something to the kind of a file. `None` if no kind has this file.
///
/// # Arguments
///
/// * `extensions` - Where the kinds are.
/// * `world` - The scene.
/// * `path` - The file. Only its extension matters, so it can start from anywhere.
/// * `run` - What to ask.
fn with_kind<R>(
    extensions: &Extensions,
    world: WorldView,
    path: &str,
    run: impl FnOnce(&dyn AssetKind) -> R,
) -> Option<R> {
    let extension = extension_of(path);
    let is_known = |kind: &dyn AssetKind| kind.extensions(world).contains(&extension);
    let mut kinds = extensions.get::<AssetKinds>();
    let kind = kinds.find(|kind| kind.call(is_known) == Some(true))?;
    kind.call(run)
}

/// What comes after the last dot, in lower case.
///
/// # Arguments
///
/// * `path` - The file, wherever its path starts from.
fn extension_of(path: &str) -> String {
    let extension = Path::new(path).extension().unwrap_or_default();
    extension.to_string_lossy().to_lowercase()
}
