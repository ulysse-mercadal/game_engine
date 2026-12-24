use super::Time;
use super::graph::Graph;
use super::slot::SystemSlot;
use crate::world::World;
use rayon::Scope;
use std::sync::mpsc::{Receiver, Sender, channel};

/// Runs every system once. A system starts as soon as those it depends on are
/// done, on Rayon's shared thread pool.
pub(super) fn run(systems: &mut [SystemSlot], graph: &Graph, world: &World, time: Time) {
    rayon::in_place_scope(|scope| {
        Execution::new(systems, graph, world, time).run(scope);
    });
}

struct Execution<'a> {
    world: &'a World,
    time: Time,
    graph: &'a Graph,
    waiting_for: Vec<usize>,
    /// Systems that have not started yet.
    pending: Vec<Option<&'a mut SystemSlot>>,
    ready: Vec<usize>,
    running: usize,
    done_sender: Sender<usize>,
    done: Receiver<usize>,
}

impl<'a> Execution<'a> {
    fn new(systems: &'a mut [SystemSlot], graph: &'a Graph, world: &'a World, time: Time) -> Self {
        let waiting_for = graph.dependency_counts.clone();
        let ready = (0..systems.len())
            .filter(|system| waiting_for[*system] == 0)
            .collect();
        let (done_sender, done) = channel();
        Self {
            world,
            time,
            graph,
            waiting_for,
            pending: systems.iter_mut().map(Some).collect(),
            ready,
            running: 0,
            done_sender,
            done,
        }
    }

    fn run(mut self, scope: &Scope<'a>) {
        loop {
            let local = self.spawn_ready(scope);
            if let Some(system) = local {
                self.run_here(system);
            } else if self.running > 0 {
                self.wait_for_one();
            } else {
                return;
            }
        }
    }

    /// Hands ready systems to the pool and returns one to run on this thread,
    /// if a system requires it or if it is the only one that can progress.
    fn spawn_ready(&mut self, scope: &Scope<'a>) -> Option<usize> {
        let is_alone = self.running == 0 && self.ready.len() == 1;
        if is_alone {
            return self.ready.pop();
        }
        let ready = std::mem::take(&mut self.ready);
        let (main_thread, any_thread): (Vec<_>, Vec<_>) = ready
            .into_iter()
            .partition(|system| self.needs_main_thread(*system));
        for system in any_thread {
            self.spawn(scope, system);
        }
        self.ready = main_thread;
        self.ready.pop()
    }

    fn spawn(&mut self, scope: &Scope<'a>, system: usize) {
        let Some(slot) = self.pending[system].take() else {
            return;
        };
        let (world, time, done) = (self.world, self.time, self.done_sender.clone());
        self.running += 1;
        scope.spawn(move |_| {
            slot.run(world, time);
            // The receiver outlives every running system.
            let _ = done.send(system);
        });
    }

    fn run_here(&mut self, system: usize) {
        if let Some(slot) = self.pending[system].take() {
            slot.run(self.world, self.time);
        }
        self.complete(system);
    }

    fn wait_for_one(&mut self) {
        if let Ok(system) = self.done.recv() {
            self.running -= 1;
            self.complete(system);
        }
    }

    fn complete(&mut self, system: usize) {
        for dependent in &self.graph.dependents[system] {
            self.waiting_for[*dependent] -= 1;
            if self.waiting_for[*dependent] == 0 {
                self.ready.push(*dependent);
            }
        }
    }

    fn needs_main_thread(&self, system: usize) -> bool {
        self.pending[system]
            .as_ref()
            .is_some_and(|slot| slot.config.main_thread)
    }
}
