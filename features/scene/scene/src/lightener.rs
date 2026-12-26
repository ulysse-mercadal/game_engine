use crate::background::{Background, Job};
use engine_api::ecs::{Resource, World};
use render_api::Sending;
use scene_render_types::Levels;
use scene_types::Mesh;
use std::sync::atomic::AtomicBool;

/// How many triangles can be worked on at the same time, unless a single mesh has more.
const AT_ONCE: usize = 100_000;

/// Makes lighter versions of the meshes in the background. Those of a mesh that changes in place are not made: they would
/// be outdated at once.
#[derive(Resource)]
#[resource(id = "scene.lightener")]
pub struct Lightener {
    /// By origin of the mesh.
    meshes: Background<u64, Levels>,
}

impl Default for Lightener {
    fn default() -> Self {
        Self {
            meshes: Background::new(AT_ONCE),
        }
    }
}

impl Lightener {
    /// Takes what runs in the background.
    ///
    /// # Arguments
    ///
    /// * `world` - The world that is drawn.
    pub fn follow(&mut self, world: &World) {
        self.meshes.follow(world);
    }

    /// Every version of a mesh, given once. `None` if they are not made yet, or if they have to wait.
    ///
    /// # Arguments
    ///
    /// * `origin` - Origin of the mesh.
    /// * `mesh` - The mesh.
    /// * `sending` - How much can be sent in this frame.
    /// * `largest` - How large a buffer can be, in bytes.
    pub fn levels(
        &mut self,
        origin: u64,
        mesh: &Mesh,
        sending: &mut Sending,
        largest: u64,
    ) -> Option<Levels> {
        if mesh.edits() > 0 {
            self.meshes.forget(origin);
            return None;
        }
        if !Levels::is_useful(mesh) {
            return None;
        }
        let bytes = |levels: &Levels| size_of_val(&levels.indices[..]);
        self.meshes.take(origin, sending, bytes, || Job {
            size: mesh.indices().len() / 3,
            run: {
                let mesh = mesh.clone();
                move |stop: &AtomicBool| {
                    let levels = Levels::new(&mesh, stop);
                    let fits = bytes(&levels) as u64 <= largest;
                    (levels.all.len() > 1 && fits).then_some(levels)
                }
            },
        })
    }

    /// Ends a frame. What is about the meshes that it did not use stops.
    ///
    /// # Arguments
    ///
    /// * `is_used` - Tells whether the frame drew the mesh with this origin.
    pub fn end_frame(&mut self, is_used: impl Fn(u64) -> bool) {
        self.meshes.end_frame(|origin| is_used(*origin));
    }
}
