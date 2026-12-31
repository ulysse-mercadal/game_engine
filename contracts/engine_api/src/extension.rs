use ecs::{Definition, Resource, Schema, catch_panic, drop_safely};
use std::any::Any;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

/// Interface that a plugin opens to others, such as "a file format to import".
///
/// Declare it with [`extension_point!`](crate::extension_point) in the `_types`
/// crate of the parent plugin. Plugins that fill it depend on that crate, and the
/// parent never knows about them.
pub trait ExtensionPoint: 'static {
    const ID: &'static str;
    /// Calling an item through another version of its trait would crash, so this
    /// must change each time the crate is compiled. The macro takes care of it.
    const SCHEMA: Schema;
    /// Usually a trait object, such as `dyn Importer`.
    type Item: ?Sized + Send + Sync + 'static;

    /// What identifies this version of the extension point.
    fn definition() -> Definition {
        Definition::new("extension point", Self::ID, Self::SCHEMA)
    }
}

/// Declares an [`ExtensionPoint`].
///
/// ```
/// pub trait Importer: Send + Sync {
///     fn extension(&self) -> &str;
/// }
///
/// engine_api::extension_point! {
///     /// File formats that can be imported.
///     pub Importers("import.formats"): dyn Importer
/// }
/// ```
#[macro_export]
macro_rules! extension_point {
    ($(#[$attribute:meta])* $visibility:vis $name:ident($id:literal): $item:ty) => {
        $(#[$attribute])*
        $visibility struct $name;

        impl $crate::ExtensionPoint for $name {
            const ID: &'static str = $id;
            const SCHEMA: $crate::ecs::Schema =
                $crate::ecs::Schema::new($crate::ecs::unique_token!());
            type Item = $item;
        }
    };
}

/// Everything plugged into extension points. The parent plugin reads it as a
/// resource. Copies share the same items.
#[derive(Resource, Clone, Default)]
#[resource(id = "engine.extensions")]
pub struct Extensions {
    points: HashMap<&'static str, Vec<Provided>>,
    revisions: HashMap<&'static str, u64>,
}

/// Messages of an item that panicked. It goes away with the item, so what an old version of a
/// plugin still does on another thread is not blamed on the new one.
type Failures = Arc<Mutex<Vec<String>>>;

#[derive(Clone)]
struct Provided {
    plugin: &'static str,
    schema: Schema,
    /// A `Box<P::Item>`, boxed again because the item may be unsized.
    item: Arc<dyn Any + Send + Sync>,
    failures: Failures,
}

/// An item that panicked while the parent plugin was using it.
#[derive(Clone, Debug)]
pub struct ExtensionFailure {
    /// The plugin that brought the item.
    pub plugin: &'static str,
    pub message: String,
}

/// An item plugged into an extension point by a plugin.
pub struct Extension<'a, T: ?Sized> {
    item: &'a T,
    provided: &'a Provided,
}

/// An [`Extension`] for another thread. It stays usable once its plugin is gone, but what
/// it gives is then of no use.
pub struct SharedExtension<T: ?Sized> {
    item: Arc<Box<T>>,
    failures: Failures,
}

impl<'a, T: ?Sized> Extension<'a, T> {
    /// Id of the plugin that brought it.
    pub fn plugin(&self) -> &'static str {
        self.provided.plugin
    }

    /// Uses the item. Returns `None` if it panics, in which case the plugin that
    /// brought it is stopped at the end of the frame, and not the caller. So `run`
    /// should only call the item: its own mistakes would be blamed on that plugin.
    ///
    /// # Arguments
    ///
    /// * `run` - What to do with the item.
    pub fn call<R>(&self, run: impl FnOnce(&'a T) -> R) -> Option<R> {
        call(self.item, &self.provided.failures, run)
    }
}

impl<T: ?Sized + Send + Sync + 'static> Extension<'_, T> {
    /// For another thread to use the item.
    pub fn share(&self) -> SharedExtension<T> {
        let item = self.provided.item.clone().downcast();
        SharedExtension {
            item: item.unwrap_or_else(|_| unreachable!("it was read as the same type")),
            failures: self.provided.failures.clone(),
        }
    }
}

impl<T: ?Sized> SharedExtension<T> {
    /// Whether both are the very same item. The one that a plugin brings once it is reloaded
    /// is another one, whose code and types may have changed.
    ///
    /// # Arguments
    ///
    /// * `other` - The one to compare with.
    pub fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.item, &other.item)
    }

    /// See [`Extension::call`].
    ///
    /// # Arguments
    ///
    /// * `run` - What to do with the item.
    pub fn call<R>(&self, run: impl FnOnce(&T) -> R) -> Option<R> {
        call(&**self.item, &self.failures, run)
    }

    /// Uses the item for something that the user did not ask for: if it panics, its plugin
    /// goes on.
    ///
    /// # Arguments
    ///
    /// * `run` - What to do with the item.
    ///
    /// # Errors
    ///
    /// Gives the message of the panic, if there is one.
    pub fn try_call<R>(&self, run: impl FnOnce(&T) -> R) -> Result<R, String> {
        catch_panic(|| run(&**self.item))
    }
}

/// Uses an item. `None` if it panics, and the message is then added to the failures of
/// the item.
///
/// # Arguments
///
/// * `item` - The item.
/// * `failures` - The failures of the item.
/// * `run` - What to do with the item.
fn call<T, R>(item: T, failures: &Failures, run: impl FnOnce(T) -> R) -> Option<R> {
    let result = catch_panic(|| run(item));
    let mut failures = failures.lock().unwrap_or_else(PoisonError::into_inner);
    result.map_err(|message| failures.push(message)).ok()
}

impl Extensions {
    /// Items plugged into `P`, sorted by the id of their plugin.
    ///
    /// # Panics
    ///
    /// Panics while iterating, on an item that was built against another version of
    /// `P`. The engine never lets this happen if the caller declared the point with
    /// [`LogicRegistrar::extension_point`](crate::LogicRegistrar::extension_point).
    pub fn get<P: ExtensionPoint>(&self) -> impl Iterator<Item = Extension<'_, P::Item>> + '_ {
        let provided = self.points.get(P::ID).map_or(&[][..], Vec::as_slice);
        provided.iter().map(|provided| Extension {
            item: provided.item::<P>(),
            provided,
        })
    }

    /// Changes each time an item is plugged into `P` or removed, for those who keep
    /// what they got from the items.
    pub fn revision<P: ExtensionPoint>(&self) -> u64 {
        self.revisions.get(P::ID).copied().unwrap_or(0)
    }

    /// Changes each time anything is plugged in or removed.
    pub fn changes(&self) -> u64 {
        self.revisions.values().sum()
    }

    /// Plugs an item. Those of a point are sorted by plugin.
    ///
    /// # Arguments
    ///
    /// * `plugin` - Id of the plugin.
    /// * `item` - The item.
    pub fn provide<P: ExtensionPoint>(&mut self, plugin: &'static str, item: Box<P::Item>) {
        let provided = Provided {
            plugin,
            schema: P::SCHEMA,
            item: Arc::new(item),
            failures: Failures::default(),
        };
        let point = self.points.entry(P::ID).or_default();
        let position = point.partition_point(|other| other.plugin <= plugin);
        point.insert(position, provided);
        *self.revisions.entry(P::ID).or_default() += 1;
    }

    /// Unplugs everything a plugin brought. For the engine.
    ///
    /// # Arguments
    ///
    /// * `plugin` - Id of the plugin.
    pub fn remove_plugin(&mut self, plugin: &str) {
        for (id, point) in &mut self.points {
            let removed = point.extract_if(.., |provided| provided.plugin == plugin);
            for provided in removed {
                drop_safely(provided);
                *self.revisions.entry(id).or_default() += 1;
            }
        }
    }

    /// Failures since the last call. For the engine and the editor, which show them.
    pub fn take_failures(&mut self) -> Vec<ExtensionFailure> {
        let provided = self.points.values().flatten();
        let failures = provided.flat_map(|provided| {
            let failures = provided.failures.lock();
            let messages = std::mem::take(&mut *failures.unwrap_or_else(PoisonError::into_inner));
            let plugin = provided.plugin;
            let messages = messages.into_iter();
            messages.map(move |message| ExtensionFailure { plugin, message })
        });
        failures.collect()
    }
}

impl Provided {
    fn item<P: ExtensionPoint>(&self) -> &P::Item {
        let item = self.item.downcast_ref::<Box<P::Item>>();
        match item {
            Some(item) if self.schema == P::SCHEMA => item,
            _ => panic!(
                "plugin `{}` was built against another version of `{}`",
                self.plugin,
                P::ID
            ),
        }
    }
}
