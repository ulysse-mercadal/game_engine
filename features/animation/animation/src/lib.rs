//! Plays the animations of a scene: in a game as time goes by, and in the editor at the frame
//! that the user looks at.

mod interpolations;
mod play;

use animation_types::{CurveModifiers, Curves, Interpolations, Playback, Playhead, Timeline};
use engine_api::ecs::{Phase, SystemConfig};
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use interpolations::{Bezier, Constant, Linear};

#[derive(Default)]
struct AnimationPlugin;

export_plugin!(AnimationPlugin);

impl LogicPlugin for AnimationPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("animation", env!("CARGO_PKG_VERSION"))
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.component::<Curves>();
        registrar.component::<Playback>();
        registrar.component::<Timeline>();
        registrar.game_resource(Playhead::default());
        registrar.extension_point::<Interpolations>();
        registrar.extension_point::<CurveModifiers>();
        registrar.provide::<Interpolations>(Box::new(Constant));
        registrar.provide::<Interpolations>(Box::new(Linear));
        registrar.provide::<Interpolations>(Box::new(Bezier));
        registrar.system(Phase::Animation, play::preview());
        let play = SystemConfig::from(play::play());
        registrar.system(Phase::Animation, play.only_in_game());
    }
}
