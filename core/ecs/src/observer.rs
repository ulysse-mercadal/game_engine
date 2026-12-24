use crate::deferred::DeferredQueue;
use crate::entity::Entity;
use crate::event::SubscriptionId;
use crate::world::World;

type Callback = Box<dyn Fn(&World, Entity, &mut DeferredQueue) + Send + Sync>;

/// Moment of a component's life an observer reacts to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lifecycle {
    /// Right after the component is attached. Replacing its value does not count.
    /// In a bundle, the components that follow are not there yet.
    Added,
    /// Right before the component goes away, while its value can still be read.
    Removed,
    /// Right after queries start seeing the component again.
    Enabled,
    /// Right after the component is hidden from queries.
    Disabled,
}

pub(crate) struct Observer {
    pub id: SubscriptionId,
    pub moment: Lifecycle,
    pub callback: Callback,
}
