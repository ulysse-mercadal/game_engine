use engine_api::ecs::{Resource, World};
use engine_api::{Task, Tasks};
use render_api::Sending;
use scene_render_types::Levels;
use scene_types::Mesh;
use std::collections::HashMap;

/// Makes lighter versions of the meshes in the background.
///
/// Those of a mesh that changes in place are not made: they would be outdated at once.
#[derive(Resource, Default)]
#[resource(id = "scene.lightener")]
pub struct Lightener {
    /// `None` in a world where nothing can run in the background. There are then no lighter versions.
    tasks: Option<Tasks>,
    /// By origin of the mesh.
    meshes: HashMap<u64, Progress>,
}

enum Progress {
    Working(Task<Levels>),
    /// They wait to go to the card.
    Ready(Levels),
    /// They were given, or there are none.
    Done,
}

impl Lightener {
    /// Takes what runs in the background.
    ///
    /// # Arguments
    ///
    /// * `world` - The world that is drawn.
    pub fn follow(&mut self, world: &World) {
        self.tasks = world.resource::<Tasks>().map(|tasks| tasks.clone());
    }

    /// Every version of a mesh, given once. `None` if they are not made yet, or if they have to wait.
    ///
    /// # Arguments
    ///
    /// * `origin` - Origin of the mesh.
    /// * `mesh` - The mesh.
    /// * `sending` - How much can be sent in this frame.
    pub fn levels(&mut self, origin: u64, mesh: &Mesh, sending: &mut Sending) -> Option<Levels> {
        let tasks = self.tasks.as_ref()?;
        if mesh.edits() > 0 {
            self.meshes.insert(origin, Progress::Done);
            return None;
        }
        let progress = self.meshes.entry(origin).or_insert_with(|| {
            if !Levels::is_useful(mesh) {
                return Progress::Done;
            }
            let mesh = mesh.clone();
            Progress::Working(tasks.start(move || Levels::new(&mesh)))
        });
        if let Progress::Working(task) = progress {
            *progress = match task.take()? {
                Ok(levels) if levels.all.len() > 1 => Progress::Ready(levels),
                _ => Progress::Done,
            };
        }
        let Progress::Ready(levels) = progress else {
            return None;
        };
        if !sending.allows(size_of_val(&levels.indices[..]) as u64) {
            return None;
        }
        let levels = std::mem::take(levels);
        *progress = Progress::Done;
        Some(levels)
    }

    /// Stops what is about some meshes.
    ///
    /// # Arguments
    ///
    /// * `is_gone` - Tells whether nothing uses the mesh with this origin anymore.
    pub fn forget(&mut self, is_gone: impl Fn(u64) -> bool) {
        self.meshes.retain(|origin, _| !is_gone(*origin));
    }
}
