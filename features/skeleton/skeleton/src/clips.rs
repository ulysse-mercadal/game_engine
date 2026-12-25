//! Moves bones along with clips: as time goes by in a game, and at the frame that the user looks
//! at in the editor.

use animation_types::{Playhead, Timeline};
use engine_api::Assets;
use engine_api::ecs::{Access, Entity, FnSystem, SystemContext, World};
use scene_types::{Previewed, Transform};
use skeleton_types::{Bone, Clip, ClipPlayer, find_below};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// An entity, the clip that it plays, and the moment to show.
type Playing = (Entity, String, f32);

/// Shows the frame that the editor asks for. Only when something changes: between both, the user
/// can move bones freely. They go back to their place once nothing plays.
pub fn preview() -> FnSystem<impl FnMut(&mut SystemContext<'_>) + use<>> {
    let access = Access::new()
        .query::<(Entity, &ClipPlayer)>()
        .query::<&Bone>()
        .query::<&Previewed>()
        .query::<&Timeline>()
        .read_resource::<Assets>()
        .read_resource::<Playhead>();
    let mut shown = Vec::new();
    let mut bones = 0;
    // How many are away from their place, since the last time.
    let previewed = Arc::new(AtomicUsize::new(0));
    FnSystem::new("skeleton.preview", access, move |ctx| {
        let frame = ctx.resource::<Playhead>().and_then(|playhead| playhead.0);
        let playing = frame.map_or_else(Vec::new, |frame| at_frame(ctx, frame));
        // Some bones may be new, or may have been put back since.
        let all = ctx.query::<&Bone>().iter().count();
        let count = ctx.query::<&Previewed>().iter().count();
        if playing == shown && all == bones && count == previewed.load(Relaxed) {
            return;
        }
        shown.clone_from(&playing);
        bones = all;
        let previewed = previewed.clone();
        ctx.deferred().run(move |world| {
            show_preview(world, &playing);
            previewed.store(world.query::<&Previewed>().iter().count(), Relaxed);
        });
    })
}

fn at_frame(ctx: &SystemContext<'_>, frame: f32) -> Vec<Playing> {
    let timeline = ctx.query::<&Timeline>().iter().next().copied();
    let timeline = timeline.unwrap_or_default();
    let seconds = (frame - timeline.start as f32) / timeline.frames_per_second.max(1e-3);
    let players = ctx.query::<(Entity, &ClipPlayer)>();
    let playing = players.iter().filter_map(|(entity, player)| {
        let length = length(ctx, &player.clip)?;
        let moment = player.moment(seconds * player.speed, length);
        Some((entity, player.clip.clone(), moment))
    });
    playing.collect()
}

fn show_preview(world: &mut World, playing: &[Playing]) {
    let previewed: Vec<_> = world
        .query::<(Entity, &Previewed)>()
        .iter()
        .map(|(entity, _)| entity)
        .collect();
    for entity in previewed {
        Previewed::take_back(world, entity);
    }
    for (entity, clip, moment) in playing {
        for (bone, shown) in places(world, *entity, clip, *moment) {
            let transform = world.get_mut::<Transform>(bone);
            let place = transform.map(|mut it| std::mem::replace(&mut *it, shown));
            let Some(place) = place else {
                continue;
            };
            // Two players may move the same bone.
            let known = world.get::<Previewed>(bone).map(|it| it.place);
            let place = known.unwrap_or(place);
            let result = world.insert(bone, Previewed { place, shown });
            result.expect("the bone is alive");
        }
    }
}

/// Follows the time of the game.
pub fn play() -> FnSystem<impl FnMut(&mut SystemContext<'_>) + use<>> {
    let access = Access::new()
        .query::<(Entity, &mut ClipPlayer)>()
        .read_resource::<Assets>();
    FnSystem::new("skeleton.play", access, |ctx| {
        let delta = ctx.time().delta_seconds();
        let mut players = ctx.query::<(Entity, &mut ClipPlayer)>();
        let playing = players.iter_mut().filter_map(|(entity, mut player)| {
            if !player.is_playing {
                return None;
            }
            let length = length(ctx, &player.clip)?;
            let moment = player.moment(player.seconds, length);
            let next = player.seconds + delta * player.speed;
            // It would lose its precision by growing.
            player.seconds = match player.repeats && length > 0.0 {
                true => next % length,
                false => next.clamp(-length, length),
            };
            Some((entity, player.clip.clone(), moment))
        });
        let playing = playing.collect();
        show(ctx, playing);
    })
}

/// In seconds. `None` if there is no such clip.
fn length(ctx: &SystemContext<'_>, clip: &str) -> Option<f32> {
    let assets = ctx.resource::<Assets>()?;
    assets.get::<Clip>(clip).map(|clip| clip.seconds)
}

fn show(ctx: &mut SystemContext<'_>, playing: Vec<Playing>) {
    if playing.is_empty() {
        return;
    }
    ctx.deferred().run(move |world| {
        for (entity, clip, moment) in &playing {
            for (bone, place) in places(world, *entity, clip, *moment) {
                if let Some(mut transform) = world.get_mut::<Transform>(bone) {
                    *transform = place;
                }
            }
        }
    });
}

/// Where a clip puts the bones below an entity.
fn places(world: &World, entity: Entity, clip: &str, moment: f32) -> Vec<(Entity, Transform)> {
    let assets = world.resource::<Assets>();
    let clip = assets
        .as_deref()
        .and_then(|assets| assets.get::<Clip>(clip));
    let Some(clip) = clip else {
        return Vec::new();
    };
    let bones = find_below(world, entity);
    let places = clip.tracks.iter().filter_map(|track| {
        let bone = *bones.get(&track.bone)?;
        let place = *world.get::<Transform>(bone)?;
        Some((bone, track.apply(moment, place)))
    });
    places.collect()
}
