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

    fn icon(&self) -> Icon;

    /// Names of the files end with one of these, in lower case and without the dot.
    fn extensions(&self, world: WorldView) -> Vec<String>;

    /// The object that a file becomes in the scene, without its place. `None` for a file
    /// that is not an object. `path` starts from the folder of the assets.
    fn spawn(&self, path: &str) -> Option<Spawn> {
        _ = path;
        None
    }

    /// Whether [`open`](Self::open) does something.
    fn can_open(&self) -> bool {
        false
    }

    /// Opens a file, such as a scene.
    fn open(&self, path: &str, commands: &mut Commands) {
        _ = (path, commands);
    }

    /// What draws a small picture of a file. Without one, the user sees the icon.
    fn thumbnail(&self, world: WorldView, path: &str) -> Option<Box<dyn Thumbnail>> {
        _ = (world, path);
        None
    }

    /// Paths of the files that this one needs, from its own folder. They are copied along
    /// with it. `file` can be anywhere on the disk.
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
    pub fn includes(&self, path: &str) -> bool {
        let extension = extension_of(path);
        self.extensions.contains(&extension)
    }
}

/// Every kind, in the order of their names.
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
pub fn kind_of<'a>(kinds: &'a [KindInfo], path: &str) -> Option<&'a KindInfo> {
    kinds.iter().find(|kind| kind.includes(path))
}

/// See [`AssetKind::spawn`].
pub fn spawn(extensions: &Extensions, world: WorldView, path: &str) -> Option<Spawn> {
    with_kind(extensions, world, path, |kind| kind.spawn(path)).flatten()
}

/// See [`AssetKind::can_open`].
pub fn can_open(extensions: &Extensions, world: WorldView, path: &str) -> bool {
    with_kind(extensions, world, path, |kind| kind.can_open()).unwrap_or(false)
}

/// See [`AssetKind::open`].
pub fn open(extensions: &Extensions, world: WorldView, path: &str, commands: &mut Commands) {
    with_kind(extensions, world, path, |kind| kind.open(path, commands));
}

/// The picture of a file, to call at each frame where it is shown. See
/// [`AssetKind::thumbnail`].
pub fn picture(ctx: &mut PanelContext, path: &str) -> Option<TextureId> {
    let (extensions, world) = (ctx.extensions, ctx.world);
    ctx.thumbnails.get(path, || {
        with_kind(extensions, world, path, |kind| kind.thumbnail(world, path)).flatten()
    })
}

/// See [`AssetKind::related`].
pub fn related(
    extensions: &Extensions,
    world: WorldView,
    file: &Path,
) -> Result<Vec<String>, String> {
    let path = file.to_string_lossy();
    let related = with_kind(extensions, world, &path, |kind| kind.related(world, file));
    related.unwrap_or_else(|| Ok(Vec::new()))
}

/// `None` if no kind has this file.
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

fn extension_of(path: &str) -> String {
    let extension = Path::new(path).extension().unwrap_or_default();
    extension.to_string_lossy().to_lowercase()
}
