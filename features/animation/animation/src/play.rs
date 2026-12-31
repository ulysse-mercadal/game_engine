use crate::angles::Angles;
use animation_types::{Curves, Evaluator, Playback, Playhead, Target, Timeline};
use engine_api::Extensions;
use engine_api::ecs::{Access, Changed, Entity, FnSystem, SystemContext};
use std::collections::BTreeMap;

/// What to write in an entity: the numbers of each field, by component.
type Values = BTreeMap<String, BTreeMap<String, Vec<(u32, f32)>>>;

/// Shows the frame that the editor asks for. Only when it changes, or the curves do: between
/// both, the user can move objects freely.
pub fn preview() -> FnSystem<impl FnMut(&mut SystemContext<'_>) + use<>> {
    let access = Access::new()
        .query::<(Entity, &Curves, Option<Changed<Curves>>)>()
        .read_resource::<Extensions>()
        .read_resource::<Playhead>();
    let mut shown = None;
    FnSystem::new("animation.preview", access, move |ctx| {
        let frame = ctx.resource::<Playhead>().and_then(|playhead| playhead.0);
        let is_moved = std::mem::replace(&mut shown, frame) != frame;
        let Some(frame) = frame else {
            return;
        };
        let changes = ctx.query::<(Entity, &Curves, Option<Changed<Curves>>)>();
        let entities = changes.iter();
        let entities = entities.filter(|(_, _, changed)| is_moved || changed.is_some());
        let entities = entities.map(|(entity, curves, _)| (entity, curves, frame));
        show(ctx, entities);
    })
}

/// Follows the time of the game. The time of what repeats starts again with it, since a large
/// number would lose the time of a frame.
pub fn play() -> FnSystem<impl FnMut(&mut SystemContext<'_>) + use<>> {
    let access = Access::new()
        .query::<(Entity, &Curves, &mut Playback)>()
        .query::<&Timeline>()
        .read_resource::<Extensions>();
    FnSystem::new("animation.play", access, |ctx| {
        let timeline = ctx.query::<&Timeline>().iter().next().copied();
        let timeline = timeline.unwrap_or_default();
        let delta = ctx.time().delta_seconds();
        let mut playing = ctx.query::<(Entity, &Curves, &mut Playback)>();
        let entities = playing.iter_mut().filter_map(|(entity, curves, mut it)| {
            if !it.is_playing {
                return None;
            }
            let frame = timeline.frame_at(&it);
            advance(&timeline, &mut it, delta);
            Some((entity, curves, frame))
        });
        show(ctx, entities);
    })
}

/// Makes the time of a playback go by. What does not repeat stops at the first or the last frame,
/// so that it leaves it at once if its speed changes direction.
///
/// # Arguments
///
/// * `timeline` - The frames of the scene.
/// * `playback` - The playback, whose frame was already shown.
/// * `delta` - The time that went by, in seconds.
fn advance(timeline: &Timeline, playback: &mut Playback, delta: f32) {
    let length = timeline.length() / timeline.frames_per_second;
    let has_length = length.is_finite() && length > 0.0;
    if has_length && playback.starts_from_the_end() {
        playback.seconds = timeline.last_moment();
    }
    playback.is_started = true;
    playback.seconds += delta * playback.speed;
    if has_length {
        playback.seconds = match playback.repeats {
            true => playback.seconds.rem_euclid(length),
            false => playback.seconds.clamp(0.0, timeline.last_moment()),
        };
    }
}

/// Writes what the curves say. Any component can be written, so this waits for the other
/// systems to be done.
///
/// # Arguments
///
/// * `ctx` - What the system can use.
/// * `entities` - The entities with their curves and the frame that they are at.
fn show<'a>(
    ctx: &mut SystemContext<'_>,
    entities: impl Iterator<Item = (Entity, &'a Curves, f32)>,
) {
    let values: Vec<_> = {
        let extensions = ctx.resource::<Extensions>();
        let Some(extensions) = extensions else {
            return;
        };
        let evaluator = Evaluator::new(&extensions);
        entities
            .map(|(entity, curves, frame)| (entity, evaluate(&evaluator, curves, frame)))
            .collect()
    };
    if values.is_empty() {
        return;
    }
    ctx.deferred().run(move |world| {
        let kept = world.resource_mut::<Angles>();
        let mut angles = kept
            .map(|mut kept| std::mem::take(&mut *kept))
            .unwrap_or_default();
        for (entity, components) in &values {
            for (component, fields) in components {
                world.edit_by_id(*entity, component, |value| {
                    let mut is_changed = false;
                    for (path, numbers) in fields {
                        let place = (*entity, component.as_str(), path.as_str());
                        is_changed |= angles.write(place, value, numbers);
                    }
                    is_changed
                });
            }
        }
        angles.retain(|entity| world.is_alive(entity));
        if let Some(mut kept) = world.resource_mut::<Angles>() {
            *kept = angles;
        }
    });
}

/// What the curves of an entity say, without those that are muted.
///
/// # Arguments
///
/// * `evaluator` - What reads the curves.
/// * `curves` - The curves.
/// * `frame` - The frame.
fn evaluate(evaluator: &Evaluator, curves: &Curves, frame: f32) -> Values {
    let mut values = Values::new();
    for curve in curves.0.iter().filter(|curve| !curve.is_muted) {
        if let Some(value) = evaluator.value(curve, frame) {
            let Target {
                component,
                property,
                channel,
            } = curve.target.clone();
            let fields = values.entry(component).or_default();
            fields.entry(property).or_default().push((channel, value));
        }
    }
    values
}
