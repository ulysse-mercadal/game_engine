use crate::deferred::DeferredQueue;
use crate::panic::drop_safely;
use crate::schema::Schema;
use crate::type_map::TypeMap;
use crate::world::World;
use std::any::{Any, TypeId, type_name};
use std::ops::Range;

/// Message broadcast to every system that reads this type.
///
/// Implement it with `#[derive(Event)]`.
pub trait Event: Send + Sync + 'static {
    const SCHEMA: Schema;
}

/// Handle to a subscriber or an observer, used to remove it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SubscriptionId(pub(crate) u64);

/// Position of a reader in each event queue.
#[derive(Default)]
pub(crate) struct EventCursors(TypeMap<u64>);

type AnyQueue = Box<dyn ErasedQueue>;
type Callback = Box<dyn Fn(&dyn Any, Range<usize>, &World, &mut DeferredQueue) + Send + Sync>;

/// One queue per event type.
///
/// Events are numbered, and an event stays readable until it has been through a
/// whole frame. Each reader remembers the last number it saw.
#[derive(Default)]
pub(crate) struct Events {
    channels: Vec<Channel>,
    by_type: TypeMap<usize>,
    /// Refuses the events that were not declared.
    pub closed: bool,
}

struct Channel {
    schema: Schema,
    queue: Option<AnyQueue>,
    subscribers: Vec<Subscriber>,
    /// Number of the first event still in the queue.
    start: u64,
    /// Number of the first event emitted since the last [`Events::advance`].
    recent: u64,
    /// Number of the first event not yet given to subscribers.
    undispatched: u64,
}

pub(crate) struct Subscriber {
    pub id: SubscriptionId,
    callback: Callback,
}

impl Events {
    /// Gets ready for this version of the event.
    ///
    /// # Panics
    ///
    /// Panics if events must be declared and this one was not, or if it has subscribers
    /// built against another version of it.
    pub fn declare<E: Event>(&mut self) {
        self.channel_mut::<E>();
    }

    /// Sends an event.
    ///
    /// # Arguments
    ///
    /// * `event` - The event.
    ///
    /// # Panics
    ///
    /// Panics if events must be declared and this one was not, or if it has subscribers
    /// built against another version of it.
    pub fn emit<E: Event>(&mut self, event: E) {
        self.append(&mut vec![event]);
    }

    /// Sends several events at once.
    ///
    /// # Arguments
    ///
    /// * `events` - The events, which are taken out of the list.
    ///
    /// # Panics
    ///
    /// Panics if events must be declared and this one was not, or if it has subscribers
    /// built against another version of it.
    pub fn append<E: Event>(&mut self, events: &mut Vec<E>) {
        let channel = self.channel_mut::<E>();
        let queue = channel
            .queue
            .get_or_insert_with(|| Box::new(Vec::<E>::new()));
        queue
            .as_any_mut()
            .downcast_mut::<Vec<E>>()
            .expect("an event channel only holds its own type")
            .append(events);
    }

    /// Gives the events that were not read yet with these cursors.
    ///
    /// # Arguments
    ///
    /// * `cursors` - Where the reader stopped, which moves to the end.
    ///
    /// # Panics
    ///
    /// Panics if events must be declared, and this one was not.
    pub fn read<E: Event>(&self, cursors: &mut EventCursors) -> &[E] {
        let Some(channel) = self.channel::<E>() else {
            assert!(
                !self.closed,
                "event `{}` was not declared",
                type_name::<E>()
            );
            return &[];
        };
        let cursor = cursors.0.entry(TypeId::of::<E>()).or_default();
        let unread = channel.position(*cursor);
        *cursor = channel.end();
        &channel.events::<E>()[unread..]
    }

    /// Moves cursors to the end of every queue, so that the events sent so far are never
    /// read with them.
    ///
    /// # Arguments
    ///
    /// * `cursors` - Where the reader stopped.
    pub fn skip(&self, cursors: &mut EventCursors) {
        let channels = self.by_type.iter();
        let ends = channels.map(|(event, index)| (*event, self.channels[*index].end()));
        cursors.0.extend(ends);
    }

    /// Adds a function that is called for each event.
    ///
    /// # Arguments
    ///
    /// * `id` - What identifies the subscriber.
    /// * `callback` - The function. It queues its changes to the world.
    ///
    /// # Panics
    ///
    /// Panics if events must be declared and this one was not, or if it has subscribers
    /// built against another version of it.
    pub fn subscribe<E: Event>(
        &mut self,
        id: SubscriptionId,
        callback: impl Fn(&World, &E, &mut DeferredQueue) + Send + Sync + 'static,
    ) {
        let callback: Callback = Box::new(move |queue, range, world, deferred| {
            let events = queue
                .downcast_ref::<Vec<E>>()
                .expect("an event channel only holds its own type");
            for event in &events[range] {
                callback(world, event, deferred);
            }
        });
        let channel = self.channel_mut::<E>();
        channel.subscribers.push(Subscriber { id, callback });
    }

    /// Removes a subscriber, and returns whether it was there.
    ///
    /// # Arguments
    ///
    /// * `id` - What identifies the subscriber.
    pub fn unsubscribe(&mut self, id: SubscriptionId) -> bool {
        let count = self.subscriber_count();
        for channel in &mut self.channels {
            channel.subscribers.retain(|subscriber| subscriber.id != id);
        }
        self.subscriber_count() < count
    }

    /// Calls every subscriber that has events waiting.
    ///
    /// # Arguments
    ///
    /// * `call` - Receives the id of the subscriber, and what runs it.
    pub fn dispatch(
        &self,
        mut call: impl FnMut(SubscriptionId, &mut dyn FnMut(&World, &mut DeferredQueue)),
    ) {
        for channel in &self.channels {
            let Some(queue) = &channel.queue else {
                continue;
            };
            let waiting = channel.position(channel.undispatched)..queue.len();
            if waiting.is_empty() {
                continue;
            }
            for subscriber in &channel.subscribers {
                call(subscriber.id, &mut |world, deferred| {
                    (subscriber.callback)(queue.as_any(), waiting.clone(), world, deferred);
                });
            }
        }
    }

    /// Remembers that the subscribers got every event sent so far.
    pub fn mark_dispatched(&mut self) {
        for channel in &mut self.channels {
            channel.undispatched = channel.end();
        }
    }

    /// Drops the events that already went through a whole frame.
    pub fn advance(&mut self) {
        for channel in &mut self.channels {
            let old = channel.position(channel.recent);
            if let Some(queue) = &mut channel.queue {
                queue.drop_first(old);
            }
            channel.start += old as u64;
            channel.recent = channel.end();
        }
    }

    /// Frees every queue. Numbering goes on, so readers stay valid.
    pub fn clear(&mut self) {
        for channel in &mut self.channels {
            channel.clear();
        }
    }

    /// `None` if the channel holds events of an older version of `E`.
    fn channel<E: Event>(&self) -> Option<&Channel> {
        let index = self.by_type.get(&TypeId::of::<E>())?;
        let channel = &self.channels[*index];
        (channel.schema == E::SCHEMA).then_some(channel)
    }

    fn channel_mut<E: Event>(&mut self) -> &mut Channel {
        assert!(
            !self.closed || self.channel::<E>().is_some(),
            "event `{}` was not declared",
            type_name::<E>()
        );
        let index = *self.by_type.entry(TypeId::of::<E>()).or_insert_with(|| {
            self.channels.push(Channel::new(E::SCHEMA));
            self.channels.len() - 1
        });
        let channel = &mut self.channels[index];
        if channel.schema != E::SCHEMA {
            assert!(
                channel.subscribers.is_empty(),
                "event `{}` has subscribers built against another version of it",
                type_name::<E>()
            );
            channel.clear();
            channel.schema = E::SCHEMA;
        }
        channel
    }

    fn subscriber_count(&self) -> usize {
        self.channels
            .iter()
            .map(|channel| channel.subscribers.len())
            .sum()
    }
}

impl Channel {
    /// Makes an empty channel.
    ///
    /// # Arguments
    ///
    /// * `schema` - Description of the event.
    fn new(schema: Schema) -> Self {
        Self {
            schema,
            queue: None,
            subscribers: Vec::new(),
            start: 0,
            recent: 0,
            undispatched: 0,
        }
    }

    fn clear(&mut self) {
        self.start = self.end();
        self.recent = self.start;
        self.undispatched = self.start;
        if let Some(mut queue) = self.queue.take() {
            queue.drop_first(queue.len());
        }
    }

    fn len(&self) -> usize {
        self.queue.as_ref().map_or(0, |queue| queue.len())
    }

    fn end(&self) -> u64 {
        self.start + self.len() as u64
    }

    /// Index in the queue of the event with this number.
    ///
    /// # Arguments
    ///
    /// * `number` - How many events were sent before it.
    fn position(&self, number: u64) -> usize {
        number.saturating_sub(self.start) as usize
    }

    fn events<E: Event>(&self) -> &[E] {
        let queue = self.queue.as_ref();
        queue
            .and_then(|queue| queue.as_any().downcast_ref::<Vec<E>>())
            .map_or(&[], Vec::as_slice)
    }
}

trait ErasedQueue: Send + Sync {
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
    fn len(&self) -> usize;
    /// Drops the oldest events, one by one: two destructors that panic at once would
    /// abort the process.
    ///
    /// # Arguments
    ///
    /// * `count` - How many to drop.
    fn drop_first(&mut self, count: usize);
}

impl<E: Event> ErasedQueue for Vec<E> {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn len(&self) -> usize {
        self.len()
    }

    fn drop_first(&mut self, count: usize) {
        self.drain(..count).for_each(drop_safely);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq)]
    struct Hit(u32);

    impl Event for Hit {
        const SCHEMA: Schema = Schema::new(1);
    }

    #[test]
    fn each_reader_sees_an_event_once() {
        let mut events = Events::default();
        let (mut a, mut b) = (EventCursors::default(), EventCursors::default());
        events.emit(Hit(1));
        assert_eq!(events.read::<Hit>(&mut a), [Hit(1)]);
        events.emit(Hit(2));
        assert_eq!(events.read::<Hit>(&mut a), [Hit(2)]);
        assert_eq!(events.read::<Hit>(&mut b), [Hit(1), Hit(2)]);
        assert!(events.read::<Hit>(&mut a).is_empty());
    }

    #[test]
    fn events_last_one_full_frame() {
        let mut events = Events::default();
        events.emit(Hit(1));
        events.advance();
        events.emit(Hit(2));
        assert_eq!(
            events.read::<Hit>(&mut EventCursors::default()),
            [Hit(1), Hit(2)]
        );
        events.advance();
        assert_eq!(events.read::<Hit>(&mut EventCursors::default()), [Hit(2)]);
        events.advance();
        assert!(events.read::<Hit>(&mut EventCursors::default()).is_empty());
    }

    #[test]
    fn cursors_survive_a_clear() {
        let mut events = Events::default();
        let mut cursor = EventCursors::default();
        events.emit(Hit(1));
        events.read::<Hit>(&mut cursor);
        events.clear();
        events.emit(Hit(2));
        assert_eq!(events.read::<Hit>(&mut cursor), [Hit(2)]);
    }
}
