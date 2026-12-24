mod common;

use common::{Position, Velocity};
use ecs::{
    Access, Entity, Event, FixedStep, FnSystem, Phase, Schedule, ScheduleError, SystemConfig, World,
};
use std::sync::{Arc, Barrier, Mutex};
use std::thread;
use std::time::Duration;

const FRAME: Duration = Duration::from_millis(10);

type Log = Arc<Mutex<Vec<String>>>;

/// Writes its name to the log. They all conflict, so their order is defined.
fn logger(log: &Log, name: &str) -> SystemConfig {
    let (log, entry) = (log.clone(), name.to_owned());
    let access = Access::new().query::<&mut Position>();
    SystemConfig::new(FnSystem::new(name, access, move |_| {
        log.lock().unwrap().push(entry.clone());
    }))
}

fn schedule() -> Schedule {
    Schedule::new(FixedStep::new(FRAME, 8))
}

#[test]
fn conflicting_systems_keep_their_order() {
    let (mut world, mut schedule, log) = (World::new(), schedule(), Log::default());
    for name in ["a", "b", "c", "d"] {
        schedule.add(Phase::Update, logger(&log, name)).unwrap();
    }
    schedule.run(&mut world, FRAME);
    assert_eq!(*log.lock().unwrap(), ["a", "b", "c", "d"]);
}

#[test]
fn explicit_order_wins_over_insertion_order() {
    let (mut world, mut schedule, log) = (World::new(), schedule(), Log::default());
    let systems = [
        logger(&log, "last").after("middle").after("absent"),
        logger(&log, "middle"),
        logger(&log, "first").before("middle"),
    ];
    for system in systems {
        schedule.add(Phase::Update, system).unwrap();
    }
    schedule.run(&mut world, FRAME);
    assert_eq!(*log.lock().unwrap(), ["first", "middle", "last"]);
}

#[test]
fn cycles_and_duplicates_are_refused() {
    let (mut world, mut schedule, log) = (World::new(), schedule(), Log::default());
    schedule
        .add(Phase::Update, logger(&log, "a").after("b"))
        .unwrap();
    let cycle = schedule.add(Phase::Update, logger(&log, "b").after("a"));
    assert!(matches!(cycle, Err(ScheduleError::Cycle(_))));
    let duplicate = schedule.add(Phase::Update, logger(&log, "a"));
    assert_eq!(duplicate, Err(ScheduleError::DuplicateName("a".into())));

    schedule.run(&mut world, FRAME);
    assert_eq!(*log.lock().unwrap(), ["a"]);
}

#[test]
fn independent_systems_run_together() {
    if rayon::current_num_threads() < 2 {
        return;
    }
    let (mut world, mut schedule) = (World::new(), schedule());
    // Each system waits for the other one, so this hangs if they are serialized.
    let barrier = Arc::new(Barrier::new(2));
    let accesses = [
        Access::new().query::<&mut Position>(),
        Access::new().query::<&mut Velocity>(),
    ];
    for (i, access) in accesses.into_iter().enumerate() {
        let barrier = barrier.clone();
        let system = FnSystem::new(i.to_string(), access, move |_| {
            barrier.wait();
        });
        schedule.add(Phase::Update, system).unwrap();
    }
    schedule.run(&mut world, FRAME);
    assert!(schedule.take_failures().is_empty());
}

#[test]
fn main_thread_systems_stay_on_it() {
    let (mut world, mut schedule) = (World::new(), schedule());
    let main = thread::current().id();
    for i in 0..4 {
        let system = FnSystem::new(i.to_string(), Access::new(), move |_| {
            assert_eq!(thread::current().id(), main);
        });
        let system = SystemConfig::new(system).on_main_thread();
        schedule.add(Phase::Update, system).unwrap();
    }
    schedule.run(&mut world, FRAME);
    assert!(schedule.take_failures().is_empty());
}

#[test]
fn deferred_spawn_is_visible_in_the_next_phase() {
    let (mut world, mut schedule) = (World::new(), schedule());
    let spawn = FnSystem::new("spawn", Access::new(), |ctx| {
        ctx.deferred().spawn(Position(1.0));
    });
    let access = Access::new().query::<&mut Position>();
    let double = FnSystem::new("double", access, |ctx| {
        for mut position in &mut ctx.query::<&mut Position>() {
            position.0 *= 2.0;
        }
    });
    schedule.add(Phase::Update, spawn).unwrap();
    schedule.add(Phase::Transform, double).unwrap();
    schedule.run(&mut world, FRAME);
    let positions = world.query::<&Position>();
    assert_eq!(positions.iter().next(), Some(&Position(2.0)));
}

#[test]
fn panicking_system_is_stopped_and_its_changes_dropped() {
    let (mut world, mut schedule, log) = (World::new(), schedule(), Log::default());
    let broken = FnSystem::new("broken", Access::new(), |ctx| {
        ctx.deferred().spawn(Position(1.0));
        panic!("oops");
    });
    let id = schedule.add(Phase::Update, broken).unwrap();
    schedule.add(Phase::Update, logger(&log, "fine")).unwrap();

    schedule.run(&mut world, FRAME);
    schedule.run(&mut world, FRAME);
    let failures = schedule.take_failures();
    assert_eq!(failures.len(), 1);
    assert_eq!((failures[0].id, &*failures[0].message), (id, "oops"));
    assert_eq!(world.entity_count(), 0);
    assert_eq!(log.lock().unwrap().len(), 2);
}

#[test]
fn undeclared_access_is_reported() {
    let (mut world, mut schedule) = (World::new(), schedule());
    let access = Access::new().query::<&Position>();
    let sneaky = FnSystem::new("sneaky", access, |ctx| {
        ctx.query::<&mut Position>();
    });
    schedule.add(Phase::Update, sneaky).unwrap();
    schedule.run(&mut world, FRAME);
    let failures = schedule.take_failures();
    assert!(
        failures[0]
            .message
            .contains("writes component `test.position`")
    );
}

struct Ping(u32);
impl Event for Ping {}

#[test]
fn every_phase_reads_each_event_once() {
    let (mut world, mut schedule) = (World::new(), schedule());
    let received = Arc::new(Mutex::new([0; 2]));
    for (i, phase) in [Phase::Fixed, Phase::Extract].into_iter().enumerate() {
        let received = received.clone();
        let reader = FnSystem::new("reader", Access::new(), move |ctx| {
            let sum: u32 = ctx.events::<Ping>().iter().map(|ping| ping.0).sum();
            received.lock().unwrap()[i] += sum;
        });
        schedule.add(phase, reader).unwrap();
    }
    let sender = FnSystem::new("sender", Access::new(), |ctx| ctx.emit(Ping(1)));
    let sender = schedule.add(Phase::Update, sender).unwrap();

    // Frames are shorter than the fixed step, some have no fixed run at all.
    for _ in 0..12 {
        schedule.run(&mut world, FRAME / 3);
    }
    schedule.remove(sender);
    for _ in 0..12 {
        schedule.run(&mut world, FRAME / 3);
    }
    assert_eq!(*received.lock().unwrap(), [12, 12]);
}

#[test]
fn fixed_phase_uses_a_constant_step() {
    let (mut world, mut schedule) = (World::new(), schedule());
    let steps = Arc::new(Mutex::new(Vec::new()));
    let log = steps.clone();
    let system = FnSystem::new("steps", Access::new(), move |ctx| {
        log.lock().unwrap().push(ctx.time().delta);
    });
    schedule.add(Phase::Fixed, system).unwrap();
    schedule.run(&mut world, FRAME * 5 / 2);
    schedule.run(&mut world, FRAME / 2);
    assert_eq!(*steps.lock().unwrap(), [FRAME; 3]);
}

#[test]
fn changed_filter_only_reports_changes_since_the_last_run() {
    let (mut world, mut schedule) = (World::new(), schedule());
    let entity = world.spawn(Position(0.0)).unwrap();
    let seen = Arc::new(Mutex::new(Vec::<Entity>::new()));
    let log = seen.clone();
    let access = Access::new().query::<ecs::Changed<Position>>();
    let system = FnSystem::new("watch", access, move |ctx| {
        let query = ctx.query::<(Entity, ecs::Changed<Position>)>();
        log.lock()
            .unwrap()
            .extend(query.iter().map(|(entity, ())| entity));
    });
    schedule.add(Phase::Update, system).unwrap();

    schedule.run(&mut world, FRAME);
    schedule.run(&mut world, FRAME);
    assert_eq!(seen.lock().unwrap().len(), 1);
    world.get_mut::<Position>(entity).unwrap().0 = 1.0;
    schedule.run(&mut world, FRAME);
    assert_eq!(seen.lock().unwrap().len(), 2);
    assert_eq!(schedule.stats()[0].name, "watch");
}
