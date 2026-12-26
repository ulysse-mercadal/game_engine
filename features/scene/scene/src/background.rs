use engine_api::ecs::World;
use engine_api::{Task, Tasks};
use render_api::Sending;
use std::collections::HashMap;
use std::hash::Hash;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// How many frames draw something before the work on it starts.
const PATIENCE: u32 = 10;

/// Makes better versions of what is on the card, without making anyone wait.
///
/// It leaves room for what the user waits for: it only uses the threads that nobody waits for. What just came may be
/// replaced at once, so it waits a bit, and large things are done one after the other.
pub struct Background<K, T> {
    /// `None` in a world where nothing can run in the background. Nothing is then made.
    tasks: Option<Tasks>,
    /// How much can be worked on at the same time, unless a single thing is larger.
    at_once: usize,
    all: HashMap<K, Progress<T>>,
}

enum Progress<T> {
    /// How many frames already drew it.
    New(u32),
    Working(Work<T>),
    /// It waits to go to the card.
    Ready(T),
    /// It was given, or there is none.
    Done,
}

struct Work<T> {
    result: Task<Option<T>>,
    size: usize,
    is_stopped: Arc<AtomicBool>,
}

/// Stops the task, even if it already began.
impl<T> Drop for Work<T> {
    fn drop(&mut self) {
        self.is_stopped.store(true, Ordering::Relaxed);
    }
}

impl<K: Eq + Hash + Copy, T: Send + 'static> Background<K, T> {
    /// Starts with nothing to do.
    ///
    /// # Arguments
    ///
    /// * `at_once` - How much can be worked on at the same time, unless a single thing is larger.
    pub fn new(at_once: usize) -> Self {
        Self {
            tasks: None,
            at_once,
            all: HashMap::new(),
        }
    }

    /// Takes what runs in the background.
    ///
    /// # Arguments
    ///
    /// * `world` - The world that is drawn.
    pub fn follow(&mut self, world: &World) {
        self.tasks = world.resource::<Tasks>().map(|tasks| tasks.clone());
    }

    /// The better version of something, given once. `None` if it is not made yet, or if it has to wait.
    ///
    /// # Arguments
    ///
    /// * `key` - What makes it different from the others.
    /// * `size` - How large it is, in the unit of the limit.
    /// * `sending` - How much can be sent in this frame.
    /// * `bytes` - How much a result sends.
    /// * `job` - Makes what to run, only when it can start. That one stops early when it is told so, and gives `None`
    ///   if there is nothing better.
    pub fn take<F: FnOnce(&AtomicBool) -> Option<T> + Send + 'static>(
        &mut self,
        key: K,
        size: usize,
        sending: &mut Sending,
        bytes: impl FnOnce(&T) -> usize,
        job: impl FnOnce() -> F,
    ) -> Option<T> {
        let progress = self.all.remove(&key).unwrap_or(Progress::New(0));
        let progress = match progress {
            Progress::New(frames) if frames >= PATIENCE => match self.start(size, job) {
                Some(work) => Progress::Working(work),
                None => Progress::New(frames),
            },
            Progress::Working(work) => match work.result.take() {
                Some(Ok(Some(result))) => Progress::Ready(result),
                Some(_) => Progress::Done,
                None => Progress::Working(work),
            },
            progress => progress,
        };
        let (progress, result) = match progress {
            Progress::Ready(result) if sending.allows(bytes(&result) as u64) => {
                (Progress::Done, Some(result))
            }
            progress => (progress, None),
        };
        self.all.insert(key, progress);
        result
    }

    /// Starts to work. `None` if there is already enough to do.
    ///
    /// # Arguments
    ///
    /// * `size` - How large the thing is.
    /// * `job` - Makes what to run.
    fn start<F: FnOnce(&AtomicBool) -> Option<T> + Send + 'static>(
        &self,
        size: usize,
        job: impl FnOnce() -> F,
    ) -> Option<Work<T>> {
        let working = self.all.values().map(|progress| match progress {
            Progress::Working(work) => work.size,
            _ => 0,
        });
        let working: usize = working.sum();
        if working > 0 && working + size > self.at_once {
            return None;
        }
        let tasks = self.tasks.as_ref()?;
        let is_stopped = Arc::new(AtomicBool::new(false));
        let (run, stop) = (job(), is_stopped.clone());
        Some(Work {
            result: tasks.start_later(move || run(&stop)),
            size,
            is_stopped,
        })
    }

    /// Stops the work on something that changed.
    ///
    /// # Arguments
    ///
    /// * `key` - What makes it different from the others.
    pub fn forget(&mut self, key: K) {
        self.all.remove(&key);
    }

    /// Ends a frame. What is about the things that it did not use stops.
    ///
    /// # Arguments
    ///
    /// * `is_used` - Tells whether the frame drew the one with this key.
    pub fn end_frame(&mut self, is_used: impl Fn(&K) -> bool) {
        self.all.retain(|key, _| is_used(key));
        for progress in self.all.values_mut() {
            if let Progress::New(frames) = progress {
                *frames += 1;
            }
        }
    }
}
