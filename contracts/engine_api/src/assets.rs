use ecs::{Resource, Schema, drop_safely};
use std::any::Any;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Data that many entities share, such as a mesh. Declare it with
/// [`asset!`](crate::asset).
pub trait Asset: Send + Sync + 'static {
    /// Stable name of the type, prefixed by the plugin.
    const KIND: &'static str;
    /// Changes each time the crate of the type is compiled, see [`Schema`].
    const SCHEMA: Schema;

    /// What [edits](Assets::edit) keep as long as they only change parts of the asset. If one leaves another
    /// `Arc`, the asset was replaced whole and gets a new [origin](Assets::origin). `None` if that never
    /// happens, or if those who follow the edits see it on their own.
    fn whole(&self) -> Option<Arc<()>> {
        None
    }
}

/// Declares an [`Asset`].
///
/// ```
/// pub struct Sound(pub Vec<f32>);
///
/// engine_api::asset!(Sound, "audio.sound");
/// ```
///
/// A last argument names a field of type `Arc<()>` that [`Asset::whole`] gives.
#[macro_export]
macro_rules! asset {
    ($name:ident, $kind:literal $(, $whole:ident)?) => {
        impl $crate::Asset for $name {
            const KIND: &'static str = $kind;
            const SCHEMA: $crate::ecs::Schema =
                $crate::ecs::Schema::new($crate::ecs::unique_token!());
            $(
                fn whole(&self) -> Option<std::sync::Arc<()>> {
                    Some(self.$whole.clone())
                }
            )?
        }
    };
}

/// Every asset in memory, by type and by name.
///
/// It belongs to the engine, so assets survive when the plugin that uses them is
/// reloaded. Components only hold the name of an asset, which is what scenes save.
#[derive(Resource)]
#[resource(id = "engine.assets")]
pub struct Assets {
    entries: HashMap<&'static str, HashMap<String, Entry>>,
    /// Where the files of the game are. Paths written in scenes start from there.
    pub folder: PathBuf,
    /// The file of the scene that a game runs, from the folder. Next to it can be what was
    /// computed ahead of time for this scene. `None` in the editor, where everything can change.
    pub scene: Option<PathBuf>,
    files_revision: u64,
}

impl Default for Assets {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
            folder: PathBuf::from("assets"),
            scene: None,
            files_revision: 0,
        }
    }
}

/// Not generic, so that a single counter exists however many plugins use it.
fn next_revision() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}

struct Entry {
    schema: Schema,
    revision: u64,
    /// The first revision, that edits keep unless they replace the asset whole.
    origin: u64,
    value: Box<dyn Any + Send + Sync>,
}

impl Assets {
    /// Adds an asset, or replaces the one with the same type and name.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the asset.
    /// * `asset` - The asset.
    pub fn insert<A: Asset>(&mut self, name: impl Into<String>, asset: A) {
        let revision = next_revision();
        let entry = Entry {
            schema: A::SCHEMA,
            revision,
            origin: revision,
            value: Box::new(asset),
        };
        let assets = self.entries.entry(A::KIND).or_default();
        drop_safely(assets.insert(name.into(), entry));
    }

    /// Changes an asset in place, for one that is long to copy. It gets a new revision,
    /// but keeps its [origin](Self::origin), unless it is [replaced whole](Asset::whole). `None` if it is not there, or if its type
    /// was compiled again since.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the asset.
    /// * `change` - What changes the asset.
    pub fn edit<A: Asset, R>(&mut self, name: &str, change: impl FnOnce(&mut A) -> R) -> Option<R> {
        let entry = self.entries.get_mut(A::KIND)?.get_mut(name)?;
        let current = Some(entry).filter(|entry| entry.schema == A::SCHEMA)?;
        let value: &mut A = current.value.downcast_mut()?;
        current.revision = next_revision();
        let before = value.whole();
        let result = change(value);
        let is_same = match (before, value.whole()) {
            (Some(before), Some(after)) => Arc::ptr_eq(&before, &after),
            (before, after) => before.is_none() && after.is_none(),
        };
        if !is_same {
            current.origin = current.revision;
        }
        Some(result)
    }

    /// The revision that an asset had when it was inserted, or replaced whole by an edit. Those who follow what edits
    /// change only have to start again when it is another one. `None` if it does not
    /// exist, or if its type was compiled again since.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the asset.
    pub fn origin<A: Asset>(&self, name: &str) -> Option<u64> {
        let entry = self.entries.get(A::KIND)?.get(name)?;
        (entry.schema == A::SCHEMA).then_some(entry.origin)
    }

    /// `None` if it does not exist, or if its type was compiled again since.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the asset.
    pub fn get<A: Asset>(&self, name: &str) -> Option<&A> {
        self.get_with_revision(name).map(|(asset, _)| asset)
    }

    /// Every asset of a type with its name, in no order.
    pub fn all<A: Asset>(&self) -> impl Iterator<Item = (&str, &A)> {
        let entries = self.entries.get(A::KIND).into_iter().flatten();
        let current = entries.filter(|(_, entry)| entry.schema == A::SCHEMA);
        current.filter_map(|(name, entry)| Some((name.as_str(), entry.value.downcast_ref()?)))
    }

    /// An asset, with a number that changes each time it is replaced or
    /// [edited](Self::edit). No other asset ever has the same, even in another world.
    /// `None` in the same cases as [`get`](Self::get).
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the asset.
    pub fn get_with_revision<A: Asset>(&self, name: &str) -> Option<(&A, u64)> {
        let entry = self.entries.get(A::KIND)?.get(name)?;
        let current = Some(entry).filter(|entry| entry.schema == A::SCHEMA)?;
        Some((current.value.downcast_ref()?, current.revision))
    }

    /// The names of every asset of a type, sorted.
    pub fn names<A: Asset>(&self) -> Vec<&str> {
        let assets = self.entries.get(A::KIND).into_iter().flatten();
        let current = assets.filter(|(_, entry)| entry.schema == A::SCHEMA);
        let mut names: Vec<_> = current.map(|(name, _)| name.as_str()).collect();
        names.sort_unstable();
        names
    }

    /// Tells that files of the folder changed, so what was read from them is old.
    pub fn files_changed(&mut self) {
        self.files_revision = next_revision();
    }

    /// Changes each time files do, see [`files_changed`](Self::files_changed).
    pub fn files_revision(&self) -> u64 {
        self.files_revision
    }

    /// Returns whether it was there.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the asset.
    pub fn remove<A: Asset>(&mut self, name: &str) -> bool {
        let assets = self.entries.get_mut(A::KIND);
        let removed = assets.and_then(|assets| assets.remove(name));
        let was_there = removed.is_some();
        drop_safely(removed);
        was_there
    }
}
