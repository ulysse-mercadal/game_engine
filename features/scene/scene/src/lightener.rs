use engine_api::ecs::{Resource, World};
use engine_api::{Task, Tasks};
use render_api::Sending;
use scene_render_types::Levels;
use scene_types::Mesh;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// How many frames draw a mesh before the work on it starts.
const PATIENCE: u32 = 10;
/// How many triangles can be worked on at the same time, unless a single mesh has more.
const AT_ONCE: usize = 100_000;

/// Makes lighter versions of the meshes in the background.
///
/// It leaves room for what the user waits for: a mesh that just came may be replaced at once, so it waits a bit, and
/// large meshes are done one after the other. Those of a mesh that changes in place are not made: they would be outdated at once.
#[derive(Resource, Default)]
#[resource(id = "scene.lightener")]
pub struct Lightener {
    /// `None` in a world where nothing can run in the background. There are then no lighter versions.
    tasks: Option<Tasks>,
    /// By origin of the mesh.
    meshes: HashMap<u64, Progress>,
}

enum Progress {
    /// How many frames already drew it.
    New(u32),
    Working(Work),
    /// They wait to go to the card.
    Ready(Levels),
    /// They were given, or there are none.
    Done,
}

struct Work {
    result: Task<Levels>,
    triangles: usize,
    is_stopped: Arc<AtomicBool>,
}

/// Stops the task, even if it already began.
impl Drop for Work {
    fn drop(&mut self) {
        self.is_stopped.store(true, Ordering::Relaxed);
    }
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
    /// * `largest` - How large a buffer can be, in bytes.
    pub fn levels(
        &mut self,
        origin: u64,
        mesh: &Mesh,
        sending: &mut Sending,
        largest: u64,
    ) -> Option<Levels> {
        if mesh.edits() > 0 {
            self.meshes.insert(origin, Progress::Done);
            return None;
        }
        let progress = self.meshes.remove(&origin).unwrap_or(Progress::New(0));
        let progress = match self.go_on(progress, mesh) {
            Progress::Ready(levels) => {
                let size = size_of_val(&levels.indices[..]) as u64;
                if size <= largest && sending.allows(size) {
                    self.meshes.insert(origin, Progress::Done);
                    return Some(levels);
                }
                match size <= largest {
                    true => Progress::Ready(levels),
                    false => Progress::Done,
                }
            }
            progress => progress,
        };
        self.meshes.insert(origin, progress);
        None
    }

    /// Starts the work on a mesh if it is time to, or takes its result.
    ///
    /// # Arguments
    ///
    /// * `progress` - Where the work was in the frame before.
    /// * `mesh` - The mesh.
    fn go_on(&self, progress: Progress, mesh: &Mesh) -> Progress {
        match progress {
            Progress::New(_) if !Levels::is_useful(mesh) => Progress::Done,
            Progress::New(frames) if frames < PATIENCE => progress,
            Progress::New(frames) => match self.start(mesh) {
                Some(work) => Progress::Working(work),
                None => Progress::New(frames),
            },
            Progress::Working(work) => match work.result.take() {
                Some(Ok(levels)) if levels.all.len() > 1 => Progress::Ready(levels),
                Some(_) => Progress::Done,
                None => Progress::Working(work),
            },
            progress => progress,
        }
    }

    /// Starts the work on a mesh. `None` if there is already enough to do.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    fn start(&self, mesh: &Mesh) -> Option<Work> {
        let working = self.meshes.values().map(|progress| match progress {
            Progress::Working(work) => work.triangles,
            _ => 0,
        });
        let (working, triangles) = (working.sum::<usize>(), mesh.indices().len() / 3);
        if working > 0 && working + triangles > AT_ONCE {
            return None;
        }
        let tasks = self.tasks.as_ref()?;
        let is_stopped = Arc::new(AtomicBool::new(false));
        let (mesh, stop) = (mesh.clone(), is_stopped.clone());
        Some(Work {
            result: tasks.start(move || Levels::new(&mesh, &stop)),
            triangles,
            is_stopped,
        })
    }

    /// Ends a frame. What is about the meshes that it did not use stops.
    ///
    /// # Arguments
    ///
    /// * `is_used` - Tells whether the frame drew the mesh with this origin.
    pub fn end_frame(&mut self, is_used: impl Fn(u64) -> bool) {
        self.meshes.retain(|origin, _| is_used(*origin));
        for progress in self.meshes.values_mut() {
            if let Progress::New(frames) = progress {
                *frames += 1;
            }
        }
    }
}
