//! Adds keys by itself when the user changes objects.

use crate::keying::{Wanted, insert};
use crate::session::Session;
use animation_types::{Channels, Curves, Playback, Playhead, Timeline, properties};
use editor_api::{ChangeFollower, Follow, UserChange, WorldView};
use engine_api::ecs::{Component, Entity};

/// Those with the button that records.
const PANELS: [&str; 2] = ["animation.dope_sheet", "animation.graph"];

pub struct Recorder;

/// The properties of a component of an entity.
type Values = ((Entity, &'static str), Vec<(String, Channels)>);

impl ChangeFollower for Recorder {
    fn watch(&self, change: &UserChange) -> Option<Follow> {
        let session = change.session.get::<Session>()?;
        let world = change.world;
        // Without a moment on the screen, nobody could tell where the keys would go.
        let playhead = world.resource::<Playhead>();
        let has_moment = playhead.is_some_and(|it| it.0.is_some());
        let is_shown = PANELS.iter().any(|panel| (change.is_panel_open)(panel));
        if !session.records || !has_moment || !is_shown {
            return None;
        }
        let frame = session.frame;
        let before = read(world, change.entities);
        Some(Box::new(move |world| {
            let entities: Vec<_> = before.iter().map(|((entity, _), _)| *entity).collect();
            let wanted = changes(&before, &read(world, &entities));
            insert(world, frame, &wanted).write(world)
        }))
    }
}

fn read(world: WorldView, entities: &[Entity]) -> Vec<Values> {
    let mut found: Vec<Values> = Vec::new();
    for entity in entities {
        for id in world.components_of(*entity) {
            let is_known = found.iter().any(|(place, _)| *place == (*entity, id));
            if is_known || [Curves::ID, Playback::ID, Timeline::ID].contains(&id) {
                continue;
            }
            world.inspect(*entity, id, |component| {
                found.push(((*entity, id), properties(component)));
            });
        }
    }
    found
}

/// The properties that are there before and after, with other values.
fn changes(before: &[Values], after: &[Values]) -> Vec<Wanted> {
    let mut changed = Vec::new();
    for ((entity, id), old) in before {
        let new = after.iter().find(|(place, _)| *place == (*entity, *id));
        let new = new.map_or(&[][..], |(_, new)| new);
        for (path, values) in new {
            let was = old.iter().find(|(other, _)| other == path);
            if was.is_some_and(|(_, was)| was != values) {
                changed.push(Wanted::whole(*entity, id, path));
            }
        }
    }
    changed
}
