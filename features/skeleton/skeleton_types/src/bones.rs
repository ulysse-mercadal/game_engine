use crate::PartialPlace;
use bevy_reflect::Reflect;
use engine_api::ecs::{ChildOf, Component, Entity, World};
use glam::Vec3;
use scene_types::Transform;
use std::collections::HashMap;

/// An object that bends skins or that clips move. They look for its name, which is unique in a
/// model, and stays the same when the user renames the object.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "skeleton.bone", always_active)]
pub struct Bone {
    pub name: String,
}

/// What finding bones needs from a world, whether it is the one of a game or of a panel.
pub trait Links {
    /// What an entity is in, if it is in something.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    fn parent(&self, entity: Entity) -> Option<Entity>;

    /// What an entity contains.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    fn children(&self, entity: Entity) -> &[Entity];

    /// Reads the name of a bone, which is not copied. `None` if the entity is not one.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    /// * `read` - Gets the name.
    fn bone<R>(&self, entity: Entity, read: impl FnOnce(&str) -> R) -> Option<R>;

    /// Whether an entity is a bone.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    fn is_bone(&self, entity: Entity) -> bool {
        self.bone(entity, |_| ()).is_some()
    }
}

impl Links for World {
    fn parent(&self, entity: Entity) -> Option<Entity> {
        self.get::<ChildOf>(entity).map(|link| link.0)
    }

    fn children(&self, entity: Entity) -> &[Entity] {
        self.sources::<ChildOf>(entity)
    }

    fn bone<R>(&self, entity: Entity, read: impl FnOnce(&str) -> R) -> Option<R> {
        self.get::<Bone>(entity).map(|bone| read(&bone.name))
    }
}

/// Every bone below an entity, itself included. The first one wins if several have the same
/// name.
///
/// # Arguments
///
/// * `links` - What the entities contain.
/// * `entity` - The entity.
pub fn find_below(links: &impl Links, entity: Entity) -> HashMap<String, Entity> {
    let mut found = HashMap::new();
    for entity in below(links, entity, None) {
        if let Some(name) = links.bone(entity, str::to_owned) {
            found.entry(name).or_insert(entity);
        }
    }
    found
}

/// Where a bone of a game is without any clip. What clips moved goes back there once none of them
/// moves it anymore.
#[derive(Component, Reflect, Clone, Copy, Debug, Default, PartialEq)]
#[component(id = "skeleton.rest", always_active, transient)]
pub struct Rest {
    /// The parts that no clip moved are out of date: a game can change them.
    place: Transform,
    /// Whether clips moved its position, its rotation and its scale.
    moved: [bool; 3],
}

impl Rest {
    /// The place of a bone without any clip.
    ///
    /// # Arguments
    ///
    /// * `now` - Where the bone is.
    pub fn place(&self, now: &Transform) -> Transform {
        let [translation, rotation, scale] = self.moved;
        let pick = |is_moved: bool| if is_moved { &self.place } else { now };
        Transform {
            translation: pick(translation).translation,
            rotation: pick(rotation).rotation,
            scale: pick(scale).scale,
        }
    }

    /// Moves a bone from its rest. Returns what to remember until the next frame, or `None` if
    /// the bone is at rest.
    ///
    /// # Arguments
    ///
    /// * `shown` - Where clips want it.
    /// * `bone` - Where it is.
    pub fn show(&self, shown: &PartialPlace, bone: &mut Transform) -> Option<Self> {
        let place = self.place(bone);
        *bone = place;
        shown.apply(bone);
        let moved = [
            shown.translation.is_some(),
            shown.rotation.is_some(),
            shown.scale.is_some(),
        ];
        moved.contains(&true).then_some(Self { place, moved })
    }
}

/// The bones with these names that are the closest to an entity, one for each name and
/// in the same order: those of its own model, even if there are copies of it elsewhere.
/// `None` for each one that is not in this model, and for an empty name. As soon as
/// another copy of a bone is found, the search stops: what is still missing is not in
/// this model.
///
/// # Arguments
///
/// * `links` - What the entities contain, and what they are in.
/// * `entity` - The entity.
/// * `names` - The names of the bones.
pub fn find_around<'a>(
    links: &impl Links,
    entity: Entity,
    names: impl Iterator<Item = &'a str> + Clone,
) -> Vec<Option<Entity>> {
    let mut found: HashMap<&str, Option<Entity>> = HashMap::new();
    let wanted = names.clone().filter(|name| !name.is_empty());
    found.extend(wanted.map(|name| (name, None)));
    let mut missing = found.len();
    let mut done = None;
    let mut top = Some(entity);
    while let Some(entity) = top {
        let more = below(links, entity, done).into_iter().filter_map(|bone| {
            let name = links.bone(bone, |name| Some(*found.get_key_value(name)?.0))??;
            Some((name, bone))
        });
        let more: Vec<_> = more.collect();
        if more.iter().any(|(name, _)| found[name].is_some()) {
            break;
        }
        for (name, bone) in more {
            let place = found.entry(name).or_default();
            missing -= usize::from(place.is_none());
            place.get_or_insert(bone);
        }
        if missing == 0 {
            break;
        }
        done = Some(entity);
        top = links.parent(entity);
    }
    names
        .map(|name| found.get(name).copied().flatten())
        .collect()
}

/// Every bone of the skeleton that a bone is in, the highest one first.
///
/// # Arguments
///
/// * `links` - How entities are linked.
/// * `bone` - Any bone of it.
pub fn whole_skeleton(links: &impl Links, bone: Entity) -> Vec<Entity> {
    let mut top = bone;
    let mut next = Some(bone).filter(|it| links.is_bone(*it));
    while let Some(bone) = next {
        top = bone;
        next = links.parent(bone).filter(|it| links.is_bone(*it));
    }
    all_below(links, top)
}

/// Where a bone ends: where the next ones start. The last one goes on in the same direction.
///
/// # Arguments
///
/// * `links` - How entities are linked.
/// * `place` - Where an entity is in the world.
/// * `bone` - The one to look at.
pub fn bone_ends(
    links: &impl Links,
    place: impl Fn(Entity) -> Option<Vec3>,
    bone: Entity,
) -> Vec<Vec3> {
    /// The length of the last one, compared to the one before, or alone.
    const LAST: f32 = 0.5;
    const ALONE: f32 = 0.1;
    let Some(start) = place(bone) else {
        return Vec::new();
    };
    let is_bone = |entity: &&Entity| links.is_bone(**entity);
    let children = links.children(bone).iter().filter(is_bone);
    let ends: Vec<_> = children.filter_map(|child| place(*child)).collect();
    if !ends.is_empty() {
        return ends;
    }
    let parent = links.parent(bone).filter(|it| is_bone(&it));
    let before = parent.and_then(place).map(|before| start - before);
    vec![start + before.map_or(Vec3::Y * ALONE, |it| it * LAST)]
}

/// Every bone below an entity, itself included, even those with the same name.
///
/// # Arguments
///
/// * `links` - What the entities contain.
/// * `entity` - The entity.
pub fn all_below(links: &impl Links, entity: Entity) -> Vec<Entity> {
    let mut all = below(links, entity, None);
    all.retain(|entity| links.is_bone(*entity));
    all
}

/// Everything below an entity, itself first.
///
/// # Arguments
///
/// * `links` - What the entities contain.
/// * `top` - The entity.
/// * `done` - An entity to leave out, with what it contains.
fn below(links: &impl Links, top: Entity, done: Option<Entity>) -> Vec<Entity> {
    let mut found = Vec::new();
    let mut waiting = vec![top];
    while let Some(entity) = waiting.pop() {
        if Some(entity) != done {
            found.push(entity);
            waiting.extend(links.children(entity).iter().rev());
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Adds a bone.
    ///
    /// # Arguments
    ///
    /// * `world` - The world.
    /// * `name` - The name of the bone.
    /// * `parent` - What contains it.
    fn bone(world: &mut World, name: &str, parent: Entity) -> Entity {
        let name = name.to_owned();
        world.spawn((Bone { name }, ChildOf(parent))).unwrap()
    }

    /// What one copy lost is not taken from the other.
    #[test]
    fn copies_of_a_model_keep_their_own_bones() {
        let mut world = World::new();
        let scene = world.spawn(()).unwrap();
        let models = [(); 2].map(|()| {
            let model = world.spawn(ChildOf(scene)).unwrap();
            let hip = bone(&mut world, "hip", model);
            let leg = bone(&mut world, "leg", hip);
            let mesh = world.spawn(ChildOf(model)).unwrap();
            (model, mesh, hip, leg)
        });
        for (model, mesh, hip, leg) in models {
            let names = ["leg", "hip", "tail"];
            let found = find_around(&world, mesh, names[..2].iter().copied());
            assert_eq!(found, [Some(leg), Some(hip)]);
            let found = find_around(&world, mesh, names.into_iter());
            assert_eq!(found, [Some(leg), Some(hip), None]);
            assert_eq!(find_below(&world, model)["leg"], leg);
        }
        assert_eq!(all_below(&world, scene).len(), 4);
        let (_, mesh, hip, leg) = models[0];
        world.despawn(leg);
        let found = find_around(&world, mesh, ["leg", "hip"].into_iter());
        assert_eq!(found, [None, Some(hip)]);
    }
}
