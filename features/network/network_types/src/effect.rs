use engine_api::ecs::Resource;
use std::collections::BTreeMap;
use std::time::Duration;

engine_api::extension_point! {
    /// What a bad connection does to packets. They apply one after the other, by
    /// [`LinkEffect::order`].
    pub LinkEffects("network.effects"): dyn LinkEffect
}

/// A defect of a connection, such as a delay, to see how a game takes it.
pub trait LinkEffect: Send + Sync {
    /// Stable name, a key of [`LinkConditions`].
    fn id(&self) -> &'static str;

    /// The effects with the lowest number come first.
    fn order(&self) -> i32;

    /// Largest amount that makes sense. The smallest one is 0, which changes nothing.
    fn largest(&self) -> f32;

    /// Decides what happens to a packet. It is not called when the amount is 0.
    ///
    /// # Arguments
    ///
    /// * `amount` - How strong the effect is.
    /// * `fate` - What becomes of the packet, after the effects that came before.
    /// * `random` - Where to draw numbers.
    fn apply(&self, amount: f32, fate: &mut Fate, random: &mut Random);
}

/// What becomes of a packet.
#[derive(Debug)]
pub struct Fate {
    /// How long each copy takes. It is lost if there is none.
    pub copies: Vec<Duration>,
    /// In bytes.
    pub size: usize,
    /// The transport hides losses by sending again, as TCP does. What is lost must then be
    /// late instead, and there must be one copy.
    pub is_stream: bool,
    /// How long after now the link is still busy with the packets that came before. An effect
    /// that limits the rate adds the time that this one takes.
    pub busy: Duration,
}

/// Defects of the link of a game, in both directions. The ones that are absent are at 0.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
#[resource(id = "network.conditions")]
pub struct LinkConditions {
    pub amounts: BTreeMap<String, f32>,
}

/// Numbers that look random and are the same each time, so that what happened can be seen
/// again.
#[derive(Clone, Debug)]
pub struct Random(u64);

impl Random {
    /// Starts a list of numbers.
    ///
    /// # Arguments
    ///
    /// * `seed` - Tells which list. The same one always gives the same numbers.
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// From 0 to 1, which is excluded.
    ///
    /// The numbers come from SplitMix64, and are all among those that a `f32` holds
    /// exactly.
    pub fn draw(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^= mixed >> 31;
        (mixed >> 40) as f32 / (1_u32 << 24) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_numbers_are_spread_and_repeat() {
        let mut random = Random::new(3);
        let numbers: Vec<_> = (0..1000).map(|_| random.draw()).collect();
        assert!(numbers.iter().all(|it| (0.0..1.0).contains(it)));
        let average = numbers.iter().sum::<f32>() / 1000.0;
        assert!((0.45..0.55).contains(&average), "{average}");
        let mut again = Random::new(3);
        assert!(numbers.iter().all(|it| *it == again.draw()));
    }
}
