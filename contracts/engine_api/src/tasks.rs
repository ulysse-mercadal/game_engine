use ecs::{Resource, catch_panic};
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

/// More threads would mostly wait for the disk, and take the memory of large files.
const MOST_THREADS: usize = 4;

/// Work done in the background, for what is too slow for a frame, such as reading a file.
///
/// A task must end by itself, since a game waits for all of them before it starts, and must not
/// [wait](Self::wait) for others.
///
/// It cannot use the world: a system starts it with a copy of what it needs, then looks each
/// frame whether the [`Task`] has a result.
#[derive(Resource, Clone)]
#[resource(id = "engine.tasks")]
pub struct Tasks(Arc<Pool>);

struct Pool {
    state: Mutex<State>,
    /// Told when nothing is left.
    is_idle: Condvar,
    threads: usize,
}

#[derive(Default)]
struct State {
    waiting: VecDeque<Job>,
    /// Threads that work.
    running: usize,
    /// Since the beginning.
    started: u64,
}

type Job = Box<dyn FnOnce() + Send>;

/// The result of what [`Tasks::start`] started. Without it, what did not begin never will.
#[derive(Debug)]
pub struct Task<T>(Arc<Outcome<T>>);

#[derive(Debug)]
struct Outcome<T> {
    result: Mutex<Option<Result<T, String>>>,
    /// Told when the result is there.
    is_done: Condvar,
}

impl Default for Tasks {
    fn default() -> Self {
        let cores = thread::available_parallelism().map_or(1, usize::from);
        let free_for_the_frames = 1;
        let threads = cores
            .saturating_sub(free_for_the_frames)
            .clamp(1, MOST_THREADS);
        Self(Arc::new(Pool::new(threads)))
    }
}

impl Tasks {
    /// Runs `run` on another thread, once those that came before leave one. If the
    /// system refuses a thread, it runs before this returns.
    ///
    /// # Arguments
    ///
    /// * `run` - The work to do.
    pub fn start<T: Send + 'static>(&self, run: impl FnOnce() -> T + Send + 'static) -> Task<T> {
        let outcome = Arc::new(Outcome {
            result: Mutex::new(None),
            is_done: Condvar::new(),
        });
        let wanted = Arc::downgrade(&outcome);
        self.0.add(Box::new(move || {
            if let Some(outcome) = wanted.upgrade() {
                let done = catch_panic(run);
                *lock(&outcome.result) = Some(done);
                outcome.is_done.notify_all();
            }
        }));
        Task(outcome)
    }

    /// How many were started since the beginning.
    pub fn started(&self) -> u64 {
        lock(&self.0.state).started
    }

    /// Whether everything that was started is done.
    pub fn is_idle(&self) -> bool {
        lock(&self.0.state).is_idle()
    }

    /// Waits until everything that was started is done.
    pub fn wait(&self) {
        let state = lock(&self.0.state);
        let is_idle = self.0.is_idle.wait_while(state, |state| !state.is_idle());
        drop(is_idle.unwrap_or_else(PoisonError::into_inner));
    }
}

impl State {
    fn is_idle(&self) -> bool {
        self.running == 0 && self.waiting.is_empty()
    }
}

impl Pool {
    /// Makes a pool that has no thread yet.
    ///
    /// # Arguments
    ///
    /// * `threads` - How many tasks run at the same time, at most.
    fn new(threads: usize) -> Self {
        Self {
            state: Mutex::default(),
            is_idle: Condvar::new(),
            threads,
        }
    }

    /// Adds a task, and starts a thread for it if there is room. If the system refuses
    /// the thread, every task that waits runs right away, and the frame has to wait.
    ///
    /// # Arguments
    ///
    /// * `job` - The task.
    fn add(self: &Arc<Self>, job: Job) {
        let mut state = lock(&self.state);
        state.waiting.push_back(job);
        state.started += 1;
        if state.running == self.threads {
            return;
        }
        state.running += 1;
        drop(state);
        let pool = self.clone();
        let thread = thread::Builder::new().name("engine task".to_owned());
        if thread.spawn(move || pool.work()).is_err() {
            self.work();
        }
    }

    /// Does what waits, until nothing does. What a task captured or gives can also
    /// panic when nobody wants it anymore, so such a panic is ignored.
    fn work(&self) {
        while let Some(job) = self.next() {
            _ = catch_panic(job);
        }
    }

    /// A thread stops when there is nothing left, instead of waiting for more.
    fn next(&self) -> Option<Job> {
        let mut state = lock(&self.state);
        let job = state.waiting.pop_front();
        if job.is_none() {
            state.running -= 1;
            if state.is_idle() {
                self.is_idle.notify_all();
            }
        }
        job
    }
}

impl<T> Task<T> {
    /// The result, once it is done, or why it panicked. It is only given once.
    pub fn take(&self) -> Option<Result<T, String>> {
        lock(&self.0.result).take()
    }

    /// The same, but waits a little for it. What is fast is then done at once.
    ///
    /// # Arguments
    ///
    /// * `longest` - How long to wait at most.
    pub fn take_within(&self, longest: Duration) -> Option<Result<T, String>> {
        let result = lock(&self.0.result);
        let is_done = &self.0.is_done;
        let waited = is_done.wait_timeout_while(result, longest, |result| result.is_none());
        waited.unwrap_or_else(PoisonError::into_inner).0.take()
    }
}

/// Takes a mutex, even after a panic.
///
/// # Arguments
///
/// * `mutex` - The mutex.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    /// Tasks with their own threads.
    ///
    /// # Arguments
    ///
    /// * `threads` - How many tasks run at the same time, at most.
    fn tasks(threads: usize) -> Tasks {
        Tasks(Arc::new(Pool::new(threads)))
    }

    #[test]
    fn a_result_is_given_once() {
        let tasks = tasks(2);
        let numbers: Vec<_> = (0..20).map(|it| tasks.start(move || it * 2)).collect();
        tasks.wait();
        assert!(tasks.is_idle());
        for (index, task) in numbers.iter().enumerate() {
            assert_eq!(task.take(), Some(Ok(index * 2)));
            assert_eq!(task.take(), None);
        }
    }

    #[test]
    fn a_result_is_waited_for_a_little() {
        let tasks = tasks(1);
        let (end, is_over) = channel();
        let task = tasks.start(move || is_over.recv().is_ok());
        assert_eq!(task.take_within(Duration::from_millis(1)), None);
        end.send(()).unwrap();
        assert_eq!(task.take_within(Duration::from_secs(60)), Some(Ok(true)));
    }

    #[test]
    fn a_panic_does_not_stop_the_others() {
        let tasks = tasks(1);
        let broken = tasks.start(|| panic!("it broke"));
        let next = tasks.start(|| 1);
        tasks.wait();
        assert_eq!(broken.take(), Some(Err::<(), _>("it broke".to_owned())));
        assert_eq!(next.take(), Some(Ok(1)));
    }

    #[test]
    fn what_panics_when_it_is_dropped_does_not_stop_the_others() {
        struct Broken;
        impl Drop for Broken {
            fn drop(&mut self) {
                panic!("it broke");
            }
        }
        let tasks = tasks(1);
        let (sender, wait) = channel::<()>();
        let first = tasks.start(move || wait.recv().is_err());
        let broken = Broken;
        drop(tasks.start(move || drop(broken)));
        drop(sender);
        tasks.wait();
        assert_eq!(first.take(), Some(Ok(true)));
        let next = tasks.start(|| 1);
        tasks.wait();
        assert_eq!(next.take(), Some(Ok(1)));
    }

    #[test]
    fn what_nobody_wants_anymore_does_not_begin() {
        let tasks = tasks(1);
        let (sender, wait) = channel::<()>();
        let first = tasks.start(move || wait.recv().is_err());
        let second = tasks.start(|| panic!("nobody wants it"));
        assert!(!tasks.is_idle());
        assert_eq!(first.take(), None);
        let wanted = Arc::downgrade(&second.0);
        drop::<Task<()>>(second);
        assert!(wanted.upgrade().is_none());
        drop(sender);
        tasks.wait();
        assert_eq!(first.take(), Some(Ok(true)));
    }
}
