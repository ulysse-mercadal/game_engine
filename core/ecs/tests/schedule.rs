mod common;

use common::{Bomb, Position, Velocity};
use ecs::{
    Access, ChildOf, Entity, Event, FixedStep, FnSystem, Phase, Schedule, ScheduleError,
    SystemConfig, World,
};
use std::sync::{Arc, Barrier, Mutex};
use std::thread;
use std::time::Duration;

const FRAME: Duration = Duration::from_millis(10);

#[derive(Event)]
struct BombEvent(#[allow(dead_code)] Bomb);

type Log = Arc<Mutex<Vec<String>>>;

/// Writes its name to the log. They all conflict, so their order is defined.
///
/// # Arguments
///
/// * `log` - Receives the name each time the system runs.
/// * `name` - Name of the system.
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

/// Each system waits for the other one, so this hangs if they are serialized.
#[test]
fn independent_systems_run_together() {
    if rayon::current_num_threads() < 2 {
        return;
    }
    let (mut world, mut schedule) = (World::new(), schedule());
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

#[derive(Event)]
struct Ping(u32);

/// Frames are shorter than the fixed step, and some have no fixed run at all.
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

    for _ in 0..12 {
        schedule.run(&mut world, FRAME / 3);
    }
    schedule.remove(&[sender]);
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

#[test]
fn schedule_runs_inside_a_busy_pool() {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap();
    let (mut world, mut schedule) = (World::new(), schedule());
    for i in 0..3 {
        let system = FnSystem::new(i.to_string(), Access::new(), |ctx| {
            ctx.deferred().spawn(Position(0.0));
        });
        let mut config = SystemConfig::new(system);
        if i == 0 {
            config = config.on_main_thread().after("1");
        }
        schedule.add(Phase::Update, config).unwrap();
    }
    pool.install(|| schedule.run(&mut world, FRAME));
    assert_eq!(world.entity_count(), 3);
}

/// The main thread system only returns once the end of the chain has run.
#[test]
fn main_thread_system_does_not_hold_back_the_others() {
    if rayon::current_num_threads() < 2 {
        return;
    }
    let (mut world, mut schedule) = (World::new(), schedule());
    let barrier = Arc::new(Barrier::new(2));
    let main = barrier.clone();
    let blocked = FnSystem::new("main", Access::new(), move |_| {
        main.wait();
    });
    let blocked = SystemConfig::new(blocked).on_main_thread();
    schedule.add(Phase::Update, blocked).unwrap();
    let first = FnSystem::new("first", Access::new(), |_| {});
    schedule.add(Phase::Update, first).unwrap();
    let second = FnSystem::new("second", Access::new(), move |_| {
        barrier.wait();
    });
    let second = SystemConfig::new(second).after("first");
    schedule.add(Phase::Update, second).unwrap();
    schedule.run(&mut world, FRAME);
}

#[test]
fn swapped_system_keeps_its_place() {
    let (mut world, mut schedule, log) = (World::new(), schedule(), Log::default());
    let old = schedule.add(Phase::Update, logger(&log, "a")).unwrap();
    schedule.add(Phase::Update, logger(&log, "b")).unwrap();

    schedule
        .swap(&[old], vec![(Phase::Update, logger(&log, "a"))])
        .unwrap();
    schedule.run(&mut world, FRAME);
    assert_eq!(*log.lock().unwrap(), ["a", "b"]);
}

#[test]
fn failed_swap_changes_nothing() {
    let (mut world, mut schedule, log) = (World::new(), schedule(), Log::default());
    let a = schedule.add(Phase::Update, logger(&log, "a")).unwrap();
    schedule.add(Phase::Extract, logger(&log, "b")).unwrap();

    let duplicate = schedule.swap(
        &[a],
        vec![
            (Phase::Input, logger(&log, "new")),
            (Phase::Extract, logger(&log, "b")),
        ],
    );
    assert_eq!(duplicate, Err(ScheduleError::DuplicateName("b".into())));
    schedule.run(&mut world, FRAME);
    assert_eq!(*log.lock().unwrap(), ["a", "b"]);
}

#[test]
fn events_do_not_pile_up_while_paused() {
    let (mut world, mut schedule) = (World::new(), schedule());
    let idle = FnSystem::new("idle", Access::new(), |_| {});
    schedule.add(Phase::Fixed, idle).unwrap();
    let sender = FnSystem::new("sender", Access::new(), |ctx| ctx.emit(Ping(1)));
    schedule.add(Phase::Update, sender).unwrap();
    for _ in 0..100 {
        schedule.run(&mut world, Duration::ZERO);
    }

    let count = Arc::new(Mutex::new(0));
    let total = count.clone();
    let late = FnSystem::new("late", Access::new(), move |ctx| {
        *total.lock().unwrap() = ctx.events::<Ping>().len();
    });
    schedule.add(Phase::Input, late).unwrap();
    schedule.run(&mut world, Duration::ZERO);
    assert_eq!(*count.lock().unwrap(), 1);
}

#[test]
fn fixed_time_does_not_depend_on_the_frame_rate() {
    let elapsed_for = |frames: &[u32]| {
        let (mut world, mut schedule) = (World::new(), schedule());
        let log = Arc::new(Mutex::new(Vec::new()));
        let times = log.clone();
        let system = FnSystem::new("clock", Access::new(), move |ctx| {
            times.lock().unwrap().push(ctx.time().elapsed);
        });
        schedule.add(Phase::Fixed, system).unwrap();
        for frame in frames {
            schedule.run(&mut world, FRAME * *frame);
        }
        log.lock().unwrap().clone()
    };
    assert_eq!(elapsed_for(&[1, 1, 1]), elapsed_for(&[3]));
}

#[test]
fn a_system_of_the_game_stands_still_with_time() {
    let (mut world, mut schedule, log) = (World::new(), schedule(), Log::default());
    let systems = [logger(&log, "always"), logger(&log, "game").only_in_game()];
    for system in systems {
        schedule.add(Phase::Update, system).unwrap();
    }
    schedule.run(&mut world, Duration::ZERO);
    assert_eq!(*log.lock().unwrap(), ["always"]);
    schedule.run(&mut world, FRAME);
    assert_eq!(*log.lock().unwrap(), ["always", "always", "game"]);
}

/// The first game stops with half a step left, which the next one must not get.
#[test]
fn another_game_starts_from_zero() {
    let (mut world, mut schedule) = (World::new(), schedule());
    let times = Arc::new(Mutex::new(Vec::new()));
    for phase in [Phase::Fixed, Phase::Update] {
        let times = times.clone();
        let clock = FnSystem::new("clock", Access::new(), move |ctx| {
            times.lock().unwrap().push(ctx.time().elapsed);
        });
        schedule.add(phase, clock).unwrap();
    }
    schedule.run(&mut world, FRAME * 3 / 2);
    schedule.restart();
    times.lock().unwrap().clear();
    schedule.run(&mut world, FRAME / 2);
    schedule.run(&mut world, FRAME / 2);
    assert_eq!(*times.lock().unwrap(), [FRAME / 2, FRAME, FRAME]);
}

#[test]
fn systems_read_links_they_declared() {
    let mut world = World::new();
    let parent = world.spawn(()).unwrap();
    let child = world.spawn(ChildOf(parent)).unwrap();
    let found = Arc::new(Mutex::new(Vec::<Entity>::new()));
    let output = found.clone();
    let mut schedule = Schedule::default();
    let access = Access::new().query::<&ChildOf>();
    let declared = FnSystem::new("declared", access, move |ctx| {
        output
            .lock()
            .unwrap()
            .extend(ctx.sources::<ChildOf>(parent));
    });
    let undeclared = FnSystem::new("undeclared", Access::new(), move |ctx| {
        ctx.sources::<ChildOf>(parent);
    });
    schedule.add(Phase::Update, declared).unwrap();
    schedule.add(Phase::Update, undeclared).unwrap();
    schedule.run(&mut world, Duration::ZERO);
    assert_eq!(*found.lock().unwrap(), [child]);
    assert_eq!(schedule.take_failures().len(), 1);
}

#[test]
fn panicking_destructor_of_a_dropped_change_is_contained() {
    let (mut world, mut schedule) = (World::new(), Schedule::default());
    let system = FnSystem::new("broken", Access::new(), |ctx| {
        let bomb = Bomb;
        ctx.deferred().run(move |_| {
            let _bomb = bomb;
        });
        ctx.emit(BombEvent(Bomb));
        ctx.emit(BombEvent(Bomb));
        panic!("no config");
    });
    schedule.add(Phase::Update, system).unwrap();
    schedule.run(&mut world, FRAME);
    assert_eq!(schedule.take_failures()[0].message, "no config");
}

#[test]
fn events_sent_while_time_stands_still_are_lost_for_the_game() {
    let (mut world, mut schedule) = (World::new(), schedule());
    let received = Arc::new(Mutex::new([0; 3]));
    let phases = [Phase::Fixed, Phase::Update, Phase::Extract];
    for (index, phase) in phases.into_iter().enumerate() {
        let received = received.clone();
        let reader = FnSystem::new("reader", Access::new(), move |ctx| {
            received.lock().unwrap()[index] += ctx.events::<Ping>().len();
        });
        let mut reader = SystemConfig::new(reader);
        if phase == Phase::Update {
            reader = reader.only_in_game();
        }
        schedule.add(phase, reader).unwrap();
    }
    let mut run = |delta, is_sending: bool| {
        let sender = FnSystem::new("sender", Access::new(), move |ctx| {
            if is_sending {
                ctx.emit(Ping(1));
            }
        });
        let sender = SystemConfig::new(sender).after("reader");
        let sender = schedule.add(Phase::Extract, sender).unwrap();
        schedule.run(&mut world, delta);
        schedule.remove(&[sender]);
        *received.lock().unwrap()
    };

    run(Duration::ZERO, true);
    assert_eq!(run(FRAME, false), [0, 0, 1]);
    run(FRAME, true);
    assert_eq!(run(FRAME, false), [1, 1, 2]);
}
