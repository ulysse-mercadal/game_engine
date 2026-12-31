//! Moves bones along with clips: as time goes by in a game, and at the frame that the user looks
//! at in the editor.

use animation_types::{Playhead, Timeline};
use engine_api::Assets;
use engine_api::ecs::{Access, Entity, FnSystem, SystemContext, World};
use scene_types::{Previewed, Transform};
use skeleton_types::{
    BlendedPose, Bone, Clip, ClipPlayer, ClipSample, Links, PartialPlace, Rest, all_below,
    find_below,
};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// An entity, and what it plays.
type Playing = (Entity, Vec<ClipSample>);

/// Shows the frame that the editor asks for. Only when something changes: between both, the user
/// can move bones freely. They go back to their place once nothing plays. It counts the bones,
/// and those away from their place, to notice when some are new or were put back.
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
    let previewed = Arc::new(AtomicUsize::new(0));
    FnSystem::new("skeleton.preview", access, move |ctx| {
        let frame = ctx.resource::<Playhead>().and_then(|playhead| playhead.0);
        let playing = frame.map_or_else(Vec::new, |frame| at_frame(ctx, frame));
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

/// What each player shows in the editor.
///
/// # Arguments
///
/// * `ctx` - What the system has access to.
/// * `frame` - The one that the editor shows.
fn at_frame(ctx: &SystemContext<'_>, frame: f32) -> Vec<Playing> {
    let timeline = ctx.query::<&Timeline>().iter().next().copied();
    let timeline = timeline.unwrap_or_default();
    let seconds = (frame - timeline.start as f32) / timeline.frames_per_second.max(1e-3);
    let players = ctx.query::<(Entity, &ClipPlayer)>();
    let playing = players.iter().filter_map(|(entity, player)| {
        let samples = player.samples_at(seconds, |clip| length(ctx, clip));
        (!samples.is_empty()).then_some((entity, samples))
    });
    playing.collect()
}

/// Moves the bones for the editor. Two players may move the same one, which keeps its first
/// place.
///
/// # Arguments
///
/// * `world` - Where the bones are.
/// * `playing` - What each player shows.
fn show_preview(world: &mut World, playing: &[Playing]) {
    let previewed: Vec<_> = world
        .query::<(Entity, &Previewed)>()
        .iter()
        .map(|(entity, _)| entity)
        .collect();
    for entity in previewed {
        Previewed::take_back(world, entity);
    }
    for (entity, samples) in playing {
        let place = |bone| world.get::<Transform>(bone).map(|it| *it);
        for (bone, shown) in places(world, *entity, samples, place) {
            let Some(mut transform) = world.get_mut::<Transform>(bone) else {
                continue;
            };
            let place = *transform;
            shown.apply(&mut transform);
            let shown = *transform;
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
        .query::<&Rest>()
        .read_resource::<Assets>();
    FnSystem::new("skeleton.play", access, |ctx| {
        let delta = ctx.time().delta_seconds();
        let mut players = ctx.query::<(Entity, &mut ClipPlayer)>();
        let playing = players.iter_mut().filter_map(|(entity, mut player)| {
            if !player.is_playing {
                return None;
            }
            Some((entity, player.advance(delta, |clip| length(ctx, clip))))
        });
        let playing = playing.collect();
        show(ctx, playing);
    })
}

/// How long a clip lasts, in seconds. `None` if there is no such clip.
///
/// # Arguments
///
/// * `ctx` - What the system has access to.
/// * `clip` - Its name.
fn length(ctx: &SystemContext<'_>, clip: &str) -> Option<f32> {
    let assets = ctx.resource::<Assets>()?;
    assets.get::<Clip>(clip).map(|clip| clip.seconds)
}

/// The bones that each player leaves alone: those of the players below it that wait, which stay
/// where they are.
///
/// # Arguments
///
/// * `world` - Where the players are.
/// * `playing` - The players that move bones.
fn kept_bones(world: &World, playing: &[Playing]) -> HashMap<Entity, HashSet<Entity>> {
    let mut kept: HashMap<Entity, HashSet<Entity>> = HashMap::new();
    let playing: HashSet<_> = playing.iter().map(|(entity, _)| *entity).collect();
    let players = world.query::<(Entity, &ClipPlayer)>();
    for (still, _) in players.iter().filter(|(_, player)| !player.is_playing) {
        let parents = std::iter::successors(world.parent(still), |it| world.parent(*it));
        for parent in parents.filter(|parent| playing.contains(parent)) {
            let bones = all_below(world, still);
            kept.entry(parent).or_default().extend(bones);
        }
    }
    kept
}

/// The bones that clips moved and that no player holds anymore: theirs is gone or disabled. A
/// player that waits still holds its bones, and those put aside with it stay as they are.
///
/// # Arguments
///
/// * `world` - Where the bones are.
fn left_bones(world: &World) -> Vec<Entity> {
    let players = world.query::<(Entity, &ClipPlayer)>();
    let players: HashSet<_> = players.iter().map(|(entity, _)| entity).collect();
    let is_held = |bone: Entity| {
        let mut holders = std::iter::successors(Some(bone), |it| world.parent(*it));
        holders.any(|holder| players.contains(&holder))
    };
    let moved = world.query::<(Entity, &Rest)>();
    let moved = moved.iter().map(|(bone, _)| bone);
    let left = moved.filter(|bone| world.is_active(*bone) && !is_held(*bone));
    left.collect()
}

/// Moves the bones of a game. Those that no player holds anymore go back to rest.
///
/// # Arguments
///
/// * `ctx` - What the system has access to.
/// * `playing` - What each player shows.
fn show(ctx: &mut SystemContext<'_>, playing: Vec<Playing>) {
    if playing.is_empty() && ctx.query::<&Rest>().iter().next().is_none() {
        return;
    }
    ctx.deferred().run(move |world| {
        let left = left_bones(world).into_iter();
        let mut shown: HashMap<_, _> = left.map(|bone| (bone, PartialPlace::default())).collect();
        let kept = kept_bones(world, &playing);
        for (entity, samples) in &playing {
            let kept = kept.get(entity);
            let is_kept = |bone: &Entity| kept.is_some_and(|kept| kept.contains(bone));
            let rest = |bone| {
                let now = world.get::<Transform>(bone)?;
                let rest = world.get::<Rest>(bone);
                Some(rest.map_or(*now, |rest| rest.place(&now)))
            };
            let moved = all_below(world, *entity).into_iter();
            let moved = moved.filter(|bone| world.has::<Rest>(*bone) && !is_kept(bone));
            for bone in moved {
                shown.entry(bone).or_default();
            }
            for (bone, place) in places(world, *entity, samples, rest) {
                let known = shown.entry(bone).or_default();
                *known = place.or(*known);
            }
        }
        for (bone, place) in shown {
            show_bone(world, bone, place);
        }
    });
}

/// Moves a bone, and remembers its place without any clip.
///
/// # Arguments
///
/// * `world` - Where the bone is.
/// * `bone` - The one to move.
/// * `place` - Where clips want it.
fn show_bone(world: &mut World, bone: Entity, place: PartialPlace) {
    let rest = world.get::<Rest>(bone).map(|rest| *rest);
    let Some(mut transform) = world.get_mut::<Transform>(bone) else {
        return;
    };
    let new = rest.unwrap_or_default().show(&place, &mut transform);
    if let Some(new) = new {
        world.insert(bone, new).expect("the bone is alive");
    } else if rest.is_some() {
        world.remove::<Rest>(bone);
    }
}

/// Where clips put the bones of a model.
///
/// # Arguments
///
/// * `world` - Where the bones are.
/// * `entity` - The one with the player, above the bones.
/// * `samples` - What to mix, in this order.
/// * `rest` - Gives the place of a bone without any clip.
fn places(
    world: &World,
    entity: Entity,
    samples: &[ClipSample],
    rest: impl Fn(Entity) -> Option<Transform>,
) -> Vec<(Entity, PartialPlace)> {
    let Some(assets) = world.resource::<Assets>() else {
        return Vec::new();
    };
    let bones = find_below(world, entity);
    let mut pose = BlendedPose::default();
    for sample in samples {
        let nothing = Clip::default();
        let clip = match sample.clip.as_str() {
            "" => Some(&nothing),
            name => assets.get::<Clip>(name),
        };
        let Some(clip) = clip else {
            continue;
        };
        let part = match sample.below.as_str() {
            "" => None,
            top => Some(
                bones
                    .get(top)
                    .map_or_else(HashMap::new, |top| find_below(world, *top)),
            ),
        };
        let bones = part.as_ref().unwrap_or(&bones);
        pose.mix(clip, sample, |name| rest(*bones.get(name)?));
    }
    let places = pose.bones.into_iter();
    let places = places.filter_map(|(name, place)| Some((*bones.get(&name)?, place)));
    places.collect()
}
