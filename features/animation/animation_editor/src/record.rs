//! Adds keys by itself when the user changes objects.

use crate::keying::{Wanted, insert};
use crate::session::Session;
use animation_types::{Channels, Curves, Playback, Playhead, Timeline, properties};
use editor_api::{ChangeFollower, Follow, UserChange, WorldView};
use engine_api::ecs::{Component, Entity};
use std::collections::BTreeMap;

/// Those with the button that records.
const PANELS: [&str; 2] = ["animation.dope_sheet", "animation.graph"];

pub struct Recorder;

/// The properties of a component of an entity.
type Values = BTreeMap<(Entity, &'static str), Vec<(String, Channels)>>;

impl ChangeFollower for Recorder {
    /// Without a moment on the screen, nobody could tell where the keys would go.
    fn watch(&self, change: &UserChange) -> Option<Follow> {
        let session = change.session.get::<Session>()?;
        let world = change.world;
        let playhead = world.resource::<Playhead>();
        let has_moment = playhead.is_some_and(|it| it.0.is_some());
        let is_shown = PANELS.iter().any(|panel| (change.is_panel_open)(panel));
        if !session.records || !has_moment || !is_shown {
            return None;
        }
        let frame = session.key_frame();
        let before = read(world, change.entities);
        Some(Box::new(move |world| {
            let entities: Vec<_> = before.keys().map(|(entity, _)| *entity).collect();
            let wanted = changes(&before, &read(world, &entities));
            insert(world, frame, &wanted).write(world)
        }))
    }
}

/// The values of every component of some objects, except those that hold their
/// animation.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `entities` - The objects.
fn read(world: WorldView, entities: &[Entity]) -> Values {
    let mut found = Values::new();
    for entity in entities {
        for id in world.components_of(*entity) {
            let is_known = found.contains_key(&(*entity, id));
            if is_known || [Curves::ID, Playback::ID, Timeline::ID].contains(&id) {
                continue;
            }
            world.inspect(*entity, id, |component| {
                found.insert((*entity, id), properties(component));
            });
        }
    }
    found
}

/// The properties that are there before and after, with other values.
///
/// # Arguments
///
/// * `before` - The values before the change.
/// * `after` - The values after it.
fn changes(before: &Values, after: &Values) -> Vec<Wanted> {
    let mut changed = Vec::new();
    for ((entity, id), old) in before {
        let new = after.get(&(*entity, *id)).map_or(&[][..], Vec::as_slice);
        for (path, values) in new {
            let was = old.iter().find(|(other, _)| other == path);
            if was.is_some_and(|(_, was)| was != values) {
                changed.push(Wanted::whole(*entity, id, path));
            }
        }
    }
    changed
}
