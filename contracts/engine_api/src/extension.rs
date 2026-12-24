use ecs::Resource;
use std::any::Any;
use std::collections::HashMap;

/// Interface that a plugin opens to others, such as "a file format to import".
///
/// It is declared in the `_types` crate of the parent plugin. Plugins that fill
/// it depend on that crate, and the parent never knows about them.
pub trait ExtensionPoint: 'static {
    const ID: &'static str;
    /// Usually a trait object, such as `dyn Importer`.
    type Item: ?Sized + Send + Sync + 'static;
}

/// Everything plugged into extension points. The parent plugin reads it as a
/// resource.
#[derive(Resource, Default)]
#[resource(id = "engine.extensions")]
pub struct Extensions {
    points: HashMap<&'static str, Vec<Provided>>,
}

struct Provided {
    plugin: &'static str,
    /// A `Box<P::Item>`, boxed again because the item may be unsized.
    item: Box<dyn Any + Send + Sync>,
}

impl Extensions {
    /// Items plugged into `P`, in the order plugins were activated.
    pub fn get<P: ExtensionPoint>(&self) -> impl Iterator<Item = &P::Item> + '_ {
        let provided = self.points.get(P::ID).map_or(&[][..], Vec::as_slice);
        provided
            .iter()
            .filter_map(|provided| provided.item.downcast_ref::<Box<P::Item>>())
            .map(|item| &**item)
    }

    pub fn provide<P: ExtensionPoint>(&mut self, plugin: &'static str, item: Box<P::Item>) {
        let item = Box::new(item);
        let point = self.points.entry(P::ID).or_default();
        point.push(Provided { plugin, item });
    }

    /// Unplugs everything a plugin brought.
    pub fn remove_plugin(&mut self, plugin: &str) {
        for provided in self.points.values_mut() {
            provided.retain(|provided| provided.plugin != plugin);
        }
    }
}
