use bevy_reflect::Reflect;
use engine_api::ecs::{Component, Entity, Query};
use std::collections::{BTreeMap, HashMap};

/// Puts an entity in a layer, with everything below it that has no layer of its own.
/// Cameras and lights can be limited to some layers. Everything else is in the default
/// layer, whose name is empty.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "scene.layer", always_active)]
pub struct Layer(pub String);

/// How many layers a world can have. The next ones count as the last.
pub const MAX_LAYERS: u32 = 32;

/// The layers of a world. Each has a bit, so that passes can compare them.
#[derive(Debug, PartialEq)]
pub struct Layers {
    bits: BTreeMap<String, u32>,
    entities: HashMap<Entity, u32>,
}

impl Layers {
    /// Reads the layers of a world. The bits only depend on the names, so that
    /// everything that reads the same world agrees on them. A child has the layer of
    /// its parent, unless it has its own.
    ///
    /// # Arguments
    ///
    /// * `layers` - The entities that have a layer.
    /// * `children` - Gives the children of an entity.
    pub fn new<'a>(
        layers: &Query<(Entity, &Layer)>,
        children: impl Fn(Entity) -> &'a [Entity],
    ) -> Self {
        let mut bits = BTreeMap::from([(String::new(), 0)]);
        bits.extend(layers.iter().map(|(_, layer)| (layer.0.clone(), 0)));
        for (place, bit) in bits.values_mut().enumerate() {
            *bit = 1 << (place as u32).min(MAX_LAYERS - 1);
        }
        let own = layers
            .iter()
            .map(|(entity, layer)| (entity, bits[&layer.0]));
        let mut entities: HashMap<_, _> = own.collect();
        let mut waiting: Vec<_> = entities.iter().map(|(it, bit)| (*it, *bit)).collect();
        while let Some((parent, bit)) = waiting.pop() {
            for child in children(parent) {
                entities.entry(*child).or_insert_with(|| {
                    waiting.push((*child, bit));
                    bit
                });
            }
        }
        Self { bits, entities }
    }

    /// The bit of the layer of an entity.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    pub fn of(&self, entity: Entity) -> u32 {
        let default = self.bits[""];
        self.entities.get(&entity).copied().unwrap_or(default)
    }

    /// Whether some entities are in another layer than the default one, or were put in it.
    pub fn has_entities(&self) -> bool {
        !self.entities.is_empty()
    }

    /// The entities that are not in the same layer as before. `None` if the layers themselves are not the same: their
    /// bits then mean something else.
    ///
    /// # Arguments
    ///
    /// * `before` - The layers of the same world, some time before.
    pub fn moved_since(&self, before: &Self) -> Option<Vec<Entity>> {
        let differ = |entity: &&Entity| self.entities.get(entity) != before.entities.get(entity);
        let new = self.entities.keys().filter(differ);
        let old = before.entities.keys().filter(differ);
        (self.bits == before.bits).then(|| new.chain(old).copied().collect())
    }

    /// The bits of these layers, or every bit if `names` is empty. A name that no
    /// entity uses adds nothing, so the result is 0 if there are only such names. The
    /// default layer always exists.
    ///
    /// # Arguments
    ///
    /// * `names` - Names of the layers.
    pub fn mask(&self, names: &[String]) -> u32 {
        if names.is_empty() {
            return u32::MAX;
        }
        let bits = names.iter().filter_map(|name| self.bits.get(name));
        bits.fold(0, |mask, bit| mask | bit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_api::ecs::{ChildOf, World};

    /// The layers of a world.
    ///
    /// # Arguments
    ///
    /// * `world` - The world.
    fn layers(world: &World) -> Layers {
        Layers::new(&world.query(), |it| world.sources::<ChildOf>(it))
    }

    /// A layer.
    ///
    /// # Arguments
    ///
    /// * `name` - Its name.
    fn layer(name: &str) -> Layer {
        Layer(name.to_owned())
    }

    #[test]
    fn a_layer_goes_down_to_the_next_one() {
        let mut world = World::new();
        let house = world.spawn(layer("house")).unwrap();
        let wall = world.spawn(ChildOf(house)).unwrap();
        let ghost = world.spawn((layer("ghosts"), ChildOf(wall))).unwrap();
        let sheet = world.spawn(ChildOf(ghost)).unwrap();
        let tree = world.spawn(()).unwrap();
        let layers = layers(&world);
        let sees = |names: &[&str], entity| {
            let names: Vec<_> = names.iter().map(|name| (*name).to_owned()).collect();
            layers.mask(&names) & layers.of(entity) != 0
        };
        for entity in [house, wall] {
            assert!(sees(&["house"], entity) && !sees(&["ghosts", ""], entity));
        }
        for entity in [ghost, sheet] {
            assert!(sees(&["ghosts"], entity) && !sees(&["house", ""], entity));
        }
        assert!(sees(&[""], tree) && !sees(&["house", "ghosts"], tree));
        assert!(sees(&[], tree) && sees(&[], ghost));
        assert!(!sees(&["gone"], tree) && !sees(&["gone"], house));
    }

    #[test]
    fn what_moves_to_another_layer_is_known() {
        let mut world = World::new();
        let house = world.spawn(layer("house")).unwrap();
        let walls = [(); 3].map(|()| world.spawn(ChildOf(house)).unwrap());
        let before = layers(&world);
        assert_eq!(layers(&world).moved_since(&before), Some(Vec::new()));
        world.remove::<ChildOf>(walls[0]);
        let after = layers(&world);
        assert_eq!(after.moved_since(&before), Some(vec![walls[0]]));
        assert_eq!(before.moved_since(&after), Some(vec![walls[0]]));
        world.insert(walls[1], layer("ghosts")).unwrap();
        assert_eq!(layers(&world).moved_since(&before), None);
    }

    #[test]
    fn too_many_layers_share_the_last_bit() {
        let mut world = World::new();
        let all = (10..50).map(|name| layer(&name.to_string()));
        let all: Vec<_> = all.map(|it| world.spawn(it).unwrap()).collect();
        let layers = layers(&world);
        assert_eq!(layers.of(all[0]), 1 << 1);
        assert_eq!(layers.of(all[39]), 1 << 31);
        assert_eq!(layers.of(all[38]), layers.of(all[39]));
    }
}
