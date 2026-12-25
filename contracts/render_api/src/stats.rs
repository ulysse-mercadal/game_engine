use std::cell::Cell;
use std::collections::BTreeMap;
use std::time::Duration;

/// What a pass asks the card to draw. Each node adds what it draws, because wgpu does
/// not tell.
#[derive(Debug, Default)]
pub struct DrawCounts {
    calls: Cell<u64>,
    triangles: Cell<u64>,
}

impl DrawCounts {
    /// Adds one draw call. Lines have no triangles.
    ///
    /// # Arguments
    ///
    /// * `triangles` - How many triangles the call draws, in all of its instances.
    pub fn add(&self, triangles: u64) {
        self.calls.set(self.calls.get() + 1);
        self.triangles.set(self.triangles.get() + triangles);
    }

    /// Number of draw calls.
    pub fn calls(&self) -> u64 {
        self.calls.get()
    }

    /// Number of triangles.
    pub fn triangles(&self) -> u64 {
        self.triangles.get()
    }
}

/// How many things there are to draw, by a name prefixed by the plugin: `light.active`.
pub type SceneCounts = BTreeMap<&'static str, u64>;

/// What an image cost.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FrameStats {
    /// In the order they run.
    pub passes: Vec<PassStats>,
    pub scene: SceneCounts,
    /// Of the textures and buffers that link the passes, in bytes.
    pub memory: u64,
}

impl FrameStats {
    /// Of every pass. `None` if the card did not measure any.
    pub fn time(&self) -> Option<PassTime> {
        let times = self.passes.iter().filter_map(|pass| pass.time);
        times.reduce(|all, time| PassTime {
            last: all.last + time.last,
            average: all.average + time.average,
        })
    }

    /// Number of draw calls, in all the passes.
    pub fn calls(&self) -> u64 {
        self.passes.iter().map(|pass| pass.calls).sum()
    }

    /// Number of triangles, in all the passes.
    pub fn triangles(&self) -> u64 {
        self.passes.iter().map(|pass| pass.triangles).sum()
    }
}

/// What a node cost, with all its iterations.
#[derive(Clone, Debug, PartialEq)]
pub struct PassStats {
    pub node: String,
    pub calls: u64,
    pub triangles: u64,
    /// `None` for a card that cannot measure it, and for the first frames.
    pub time: Option<PassTime>,
}

/// Time that the card took, a few frames ago.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PassTime {
    pub last: Duration,
    /// Moving average over the latest frames.
    pub average: Duration,
}
