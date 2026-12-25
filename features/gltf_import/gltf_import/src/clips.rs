use crate::FileContent;
use crate::validate::check_accessor;
use glam::{Quat, Vec3};
use gltf::accessor::{DataType, Dimensions};
use gltf::animation::util::ReadOutputs;
use gltf::animation::{Channel, Interpolation, Property};
use import_types::{ImportError, ImportedAsset, ImportedModel};
use skeleton_types::{Clip, Moves, Track, Values};
use std::collections::BTreeMap;

/// Each animation becomes a clip.
///
/// # Arguments
///
/// * `model` - Where to add the clips.
/// * `content` - The file.
pub fn import(model: &mut ImportedModel, content: &FileContent) {
    let mut left = MAX_KEYS;
    for animation in content.document.animations() {
        let mut tracks = BTreeMap::new();
        for channel in animation.channels() {
            let node = channel.target().node().index();
            let track = tracks.entry(node).or_insert_with(|| Track {
                bone: content.names.bones[node].clone(),
                ..Track::default()
            });
            if channel.target().property() == Property::MorphTargetWeights {
                model.warn("animations of morph targets are ignored");
            } else if let Err(error) = read(&channel, content, track, &mut left) {
                let index = animation.index();
                model.warn(format!("animation {index}: {error}"));
            }
        }
        let tracks: Vec<_> = tracks.into_values().collect();
        let clip = Clip {
            seconds: tracks.iter().map(end).fold(0.0, f32::max),
            tracks,
        };
        let name = &content.names.clips[animation.index()];
        model.assets.push(ImportedAsset::new(name, clip));
    }
}

/// When the last key of a track is.
///
/// # Arguments
///
/// * `track` - The track.
fn end(track: &Track) -> f32 {
    let ends = [
        track.translation.as_ref().map(|it| it.seconds()),
        track.rotation.as_ref().map(|it| it.seconds()),
        track.scale.as_ref().map(|it| it.seconds()),
    ];
    let ends = ends.into_iter().flatten().filter_map(<[f32]>::last);
    ends.copied().fold(0.0, f32::max)
}

/// Adds a channel to the track of its node. A rotation whose length is 0 or not finite
/// becomes one that does nothing, or the object would disappear.
///
/// # Arguments
///
/// * `channel` - What moves a node.
/// * `content` - The file.
/// * `track` - The track.
/// * `left` - How many keys can still be read.
fn read(
    channel: &Channel,
    content: &FileContent,
    track: &mut Track,
    left: &mut usize,
) -> Result<(), ImportError> {
    check(channel, left)?;
    let reader = channel.reader(|buffer| Some(&content.buffers[buffer.index()]));
    let missing = || ImportError::new("some keys are missing");
    let seconds: Vec<_> = reader.read_inputs().ok_or_else(missing)?.collect();
    let kind = channel.sampler().interpolation();
    match reader.read_outputs().ok_or_else(missing)? {
        ReadOutputs::Translations(values) => {
            let values = values.map(Vec3::from).collect();
            track.translation = Some(build(kind, seconds, values, |it| it)?);
        }
        ReadOutputs::Rotations(values) => {
            let values = values.into_f32().map(Quat::from_array).collect();
            let unit = |it: Quat| match it.length_squared() > 0.0 && it.is_finite() {
                true => it.normalize(),
                false => Quat::IDENTITY,
            };
            track.rotation = Some(build(kind, seconds, values, unit)?);
        }
        ReadOutputs::Scales(values) => {
            let values = values.map(Vec3::from).collect();
            track.scale = Some(build(kind, seconds, values, |it| it)?);
        }
        ReadOutputs::MorphTargetWeights(_) => {}
    }
    Ok(())
}

/// The values of a track, of the kind that the file asks for.
///
/// # Arguments
///
/// * `kind` - What is between two keys.
/// * `seconds` - When each key is.
/// * `values` - What the file gives.
/// * `clean` - What to do with each value, but not with the slopes.
fn build<T: Copy + skeleton_types::Pose>(
    kind: Interpolation,
    seconds: Vec<f32>,
    values: Vec<T>,
    clean: impl Fn(T) -> T,
) -> Result<Values<T>, ImportError> {
    let all = || values.iter().map(|value| clean(*value)).collect();
    let moves = match kind {
        Interpolation::Step => Moves::Step(all()),
        Interpolation::Linear => Moves::Linear(all()),
        Interpolation::CubicSpline => {
            let keys = values.chunks_exact(3);
            Moves::Smooth(keys.map(|key| [key[0], clean(key[1]), key[2]]).collect())
        }
    };
    Values::new(seconds, moves).ok_or_else(|| ImportError::new("its keys are not valid"))
}

/// For a whole file. Without it, a tiny one could ask for all the memory.
const MAX_KEYS: usize = 1 << 24;

/// Refuses a channel that cannot be read. Integers are only for rotations, where they
/// count from -1 to 1.
///
/// # Arguments
///
/// * `channel` - What moves a node.
/// * `left` - How many values can still be read. Those of this channel are taken off.
fn check(channel: &Channel, left: &mut usize) -> Result<(), ImportError> {
    let sampler = channel.sampler();
    let input = sampler.input();
    let is_moment = input.data_type() == DataType::F32 && input.dimensions() == Dimensions::Scalar;
    check_accessor(&input, is_moment)?;
    let output = sampler.output();
    let by_key = match sampler.interpolation() {
        Interpolation::CubicSpline => 3,
        Interpolation::Linear | Interpolation::Step => 1,
    };
    if output.count() != input.count() * by_key {
        return Err(ImportError::new("it does not have a value for each key"));
    }
    let rest = left.checked_sub(output.count());
    *left = rest.ok_or_else(|| ImportError::new("it has too many keys"))?;
    let is_float = output.data_type() == DataType::F32;
    let is_expected = match channel.target().property() {
        Property::Translation | Property::Scale => {
            is_float && output.dimensions() == Dimensions::Vec3
        }
        Property::Rotation => {
            let is_small = [DataType::I8, DataType::U8, DataType::I16, DataType::U16];
            let is_known = is_float || is_small.contains(&output.data_type());
            is_known && output.dimensions() == Dimensions::Vec4
        }
        Property::MorphTargetWeights => true,
    };
    check_accessor(&output, is_expected)
}
