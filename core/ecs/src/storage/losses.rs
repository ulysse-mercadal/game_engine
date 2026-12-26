use crate::Entity;
use crate::tick::Tick;
use std::collections::VecDeque;

/// How many are remembered. After more than that, it is faster to look at everything again.
const REMEMBERED: usize = 4096;

/// The entities whose component queries stopped seeing.
#[derive(Default)]
pub struct Losses {
    last: Tick,
    /// The oldest first.
    recent: VecDeque<(Tick, Entity)>,
    /// When the last one that is not remembered happened.
    forgotten: Tick,
}

impl Losses {
    /// Remembers a loss.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    /// * `tick` - The current moment.
    pub fn add(&mut self, entity: Entity, tick: Tick) {
        self.last = tick;
        if self.recent.len() == REMEMBERED
            && let Some((tick, _)) = self.recent.pop_front()
        {
            self.forgotten = tick;
        }
        self.recent.push_back((tick, entity));
    }

    /// Losses of entities that nobody knows, which count as many.
    ///
    /// # Arguments
    ///
    /// * `tick` - When they happened.
    pub fn unknown(tick: Tick) -> Self {
        Self {
            last: tick,
            forgotten: tick,
            ..Self::default()
        }
    }

    /// When the last one happened.
    pub fn last(&self) -> Tick {
        self.last
    }

    /// The entities that lost the component after a moment. `None` if there were too many to remember them all.
    ///
    /// # Arguments
    ///
    /// * `tick` - The moment.
    pub fn after(&self, tick: Tick) -> Option<impl Iterator<Item = Entity>> {
        let recent = self.recent.iter().rev();
        let after = recent.take_while(move |(when, _)| *when > tick);
        (self.forgotten <= tick).then(|| after.map(|(_, entity)| *entity))
    }
}
