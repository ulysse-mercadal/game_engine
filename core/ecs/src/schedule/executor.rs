use super::Time;
use super::graph::Graph;
use super::slot::SystemSlot;
use crate::world::World;
use rayon::{Scope, Yield};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Mutex, PoisonError};

/// Runs every system once, on Rayon's shared thread pool. The last system to
/// finish before another one can start is the one that starts it.
///
/// # Arguments
///
/// * `systems` - The systems, in an order that respects the graph.
/// * `graph` - Which system waits for which.
/// * `world` - The world that they run on.
/// * `time` - Time of this run.
pub(super) fn run(systems: &mut [SystemSlot], graph: &Graph, world: &World, time: Time) {
    if let [system] = systems {
        return system.run(world, time);
    }
    let main_thread_count = systems.iter().filter(|system| system.main_thread()).count();
    let (main_thread, requests) = channel();
    let execution = Execution {
        world,
        time,
        graph,
        waiting_for: graph
            .dependency_counts
            .iter()
            .map(|count| AtomicUsize::new(*count))
            .collect(),
        slots: systems.iter_mut().map(Mutex::new).collect(),
        main_thread,
    };
    rayon::in_place_scope(|scope| {
        execution.start(scope);
        for _ in 0..main_thread_count {
            execution.run_chain(receive(&requests), scope);
        }
    });
}

struct Execution<'a> {
    world: &'a World,
    time: Time,
    graph: &'a Graph,
    /// For each system, how many it still waits for.
    waiting_for: Vec<AtomicUsize>,
    /// Never contended, a system only runs once.
    slots: Vec<Mutex<&'a mut SystemSlot>>,
    /// Receives the systems that the calling thread must run itself.
    main_thread: Sender<usize>,
}

impl<'a> Execution<'a> {
    /// Sends the systems that wait for nothing.
    ///
    /// # Arguments
    ///
    /// * `scope` - Where to start work on the pool.
    fn start<'s>(&'s self, scope: &Scope<'s>) {
        for (system, count) in self.graph.dependency_counts.iter().enumerate() {
            if *count == 0 {
                self.dispatch(system, scope);
            }
        }
    }

    /// Sends a ready system to a thread that may run it.
    ///
    /// # Arguments
    ///
    /// * `system` - Index of the system.
    /// * `scope` - Where to start work on the pool.
    fn dispatch<'s>(&'s self, system: usize, scope: &Scope<'s>) {
        if self.lock(system).main_thread() {
            self.main_thread
                .send(system)
                .expect("the calling thread waits for all of its systems");
        } else {
            scope.spawn(move |scope| self.run_chain(system, scope));
        }
    }

    /// Runs a system, then goes on with one of those it unblocked, to save a
    /// trip through the pool.
    ///
    /// # Arguments
    ///
    /// * `first` - Index of the first system.
    /// * `scope` - Where to start work on the pool.
    fn run_chain<'s>(&'s self, first: usize, scope: &Scope<'s>) {
        let mut next = Some(first);
        while let Some(system) = next.take() {
            let on_main_thread = self.run_system(system);
            for ready in self.unblocked_by(system) {
                let can_follow = !on_main_thread && !self.lock(ready).main_thread();
                if can_follow && next.is_none() {
                    next = Some(ready);
                } else {
                    self.dispatch(ready, scope);
                }
            }
        }
    }

    /// Runs a system, and returns whether it is tied to the main thread.
    ///
    /// # Arguments
    ///
    /// * `system` - Index of the system.
    fn run_system(&self, system: usize) -> bool {
        let mut slot = self.lock(system);
        slot.run(self.world, self.time);
        slot.main_thread()
    }

    /// Systems that were only waiting for this one.
    ///
    /// # Arguments
    ///
    /// * `system` - Index of the system.
    fn unblocked_by(&self, system: usize) -> impl Iterator<Item = usize> + '_ {
        self.graph.dependents[system]
            .iter()
            .copied()
            .filter(|dependent| self.waiting_for[*dependent].fetch_sub(1, Ordering::AcqRel) == 1)
    }

    /// Takes a system for this thread. Nobody else runs it, so this never waits for
    /// long.
    ///
    /// # Arguments
    ///
    /// * `system` - Index of the system.
    fn lock(&self, system: usize) -> std::sync::MutexGuard<'_, &'a mut SystemSlot> {
        self.slots[system]
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// Waits for a system. A thread that belongs to the pool keeps working in the
/// meantime, or systems could wait for it forever.
///
/// # Arguments
///
/// * `requests` - Systems that are ready to run on this thread.
fn receive(requests: &Receiver<usize>) -> usize {
    loop {
        match requests.try_recv() {
            Ok(system) => return system,
            Err(TryRecvError::Disconnected) => unreachable!("the sender outlives the scope"),
            Err(TryRecvError::Empty) => {}
        }
        match rayon::yield_now() {
            Some(Yield::Executed) => {}
            Some(Yield::Idle) => std::thread::yield_now(),
            None => return requests.recv().expect("the sender outlives the scope"),
        }
    }
}
