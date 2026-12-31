//! A plugin may fail at any point. The engine keeps running, blames the right
//! one, and never ends up with half of a plugin.

mod common;

use bevy_reflect::Reflect;
use common::{FRAME, idle, plugin};
use ecs::{Access, Component, Event, FnSystem, Host, Phase, Resource, System, SystemContext};
use engine::{Engine, PluginError, PluginState};
use engine_api::Extensions;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

#[derive(Component, Reflect, Default)]
#[component(id = "test.position")]
struct Position(f32);

#[derive(Resource)]
#[resource(id = "test.cache")]
struct Cache(u32);

#[derive(Event)]
struct Ping;

#[derive(Clone)]
struct Bomb;

impl Drop for Bomb {
    fn drop(&mut self) {
        panic!("boom");
    }
}

#[derive(Resource)]
#[resource(id = "test.bomb")]
struct BombResource(#[allow(dead_code)] Bomb);

#[derive(Resource, Clone)]
#[resource(id = "test.score")]
struct BombScore(#[allow(dead_code)] Bomb);

#[derive(Resource, Clone)]
#[resource(id = "test.lives")]
struct BombLives(#[allow(dead_code)] Bomb);

/// Its access conflicts with itself, which panics.
struct BrokenAccess;

impl System for BrokenAccess {
    fn name(&self) -> &str {
        "broken"
    }

    fn access(&self) -> Access {
        Access::new().query::<(&mut Position, &Position)>()
    }

    fn run(&mut self, _ctx: &mut SystemContext<'_>) {}
}

/// A system that always panics.
///
/// # Arguments
///
/// * `name` - Its name.
fn failing(name: &'static str) -> impl System + 'static {
    FnSystem::new(name, Access::new(), move |_| panic!("{name} is broken"))
}

/// Name of each system.
///
/// # Arguments
///
/// * `engine` - The engine.
fn system_names(engine: &Engine) -> Vec<String> {
    let stats = engine.schedule().stats().into_iter();
    stats.map(|system| system.name).collect()
}

/// Why a plugin was stopped.
///
/// # Arguments
///
/// * `engine` - The engine.
/// * `id` - Id of the plugin.
fn failure(engine: &Engine, id: &str) -> String {
    match engine.plugin_state(id) {
        Some(PluginState::Failed(reason)) => reason.clone(),
        state => panic!("`{id}` should have failed, it is {state:?}"),
    }
}

#[test]
fn broken_access_is_caught_before_anything_changes() {
    let mut engine = Engine::default();
    let working = plugin("game", &[], |registrar| {
        registrar.system(Phase::Update, idle("game"));
    });
    engine.install(vec![working]).unwrap();

    let broken = plugin("game", &[], |registrar| {
        registrar.system(Phase::Input, idle("input"));
        registrar.system(Phase::Update, BrokenAccess);
    });
    let result = engine.install(vec![broken]);
    assert!(matches!(
        result,
        Err(PluginError::Panic { plugin: "game", .. })
    ));
    assert_eq!(system_names(&engine), ["game"]);
    assert!(engine.update(FRAME).is_empty());
}

#[test]
fn panicking_destructors_do_not_stop_a_reload() {
    let mut engine = Engine::default();
    let game = |system: &'static str| {
        plugin("game", &[], move |registrar| {
            let bomb = Bomb;
            registrar.resource(BombResource(Bomb));
            registrar.game_resource(BombScore(Bomb));
            registrar.game_resource(BombLives(Bomb));
            registrar.system(
                Phase::Update,
                FnSystem::new(system, Access::new(), move |_| {
                    let _ = &bomb;
                }),
            );
        })
    };
    engine.install(vec![game("v1")]).unwrap();
    engine.install(vec![game("v2")]).unwrap();
    assert_eq!(system_names(&engine), ["v2"]);

    let refused = engine.replace(&[], vec![game("v3"), game("v4")]);
    assert_eq!(refused, Err(PluginError::DuplicateId("game")));
    assert!(engine.uninstall("game"));
    assert!(system_names(&engine).is_empty());
}

/// The child is broken too, so fixing its parent must not start it.
#[test]
fn every_failure_of_a_frame_finds_its_plugin() {
    let mut engine = Engine::default();
    let parent = plugin("parent", &[], |registrar| {
        registrar.system(Phase::Update, failing("a"));
        registrar.system(Phase::Update, failing("b"));
    });
    let child = plugin("child", &["parent"], |registrar| {
        registrar.system(Phase::Update, failing("c"));
    });
    engine.install(vec![parent, child]).unwrap();

    assert!(engine.update(FRAME).is_empty());
    assert_eq!(failure(&engine, "parent"), "system `a` failed: a is broken");
    assert_eq!(failure(&engine, "child"), "system `c` failed: c is broken");

    engine.install(vec![plugin("parent", &[], |_| {})]).unwrap();
    failure(&engine, "child");
}

#[test]
fn what_a_plugin_uses_must_be_declared() {
    let mut engine = Engine::default();
    let spawner = plugin("spawner", &[], |registrar| {
        let spawn = |ctx: &mut SystemContext<'_>| {
            ctx.deferred().spawn(Position(1.0));
        };
        registrar.system(Phase::Update, FnSystem::new("spawn", Access::new(), spawn));
    });
    let cacher = plugin("cacher", &[], |registrar| {
        let insert = |ctx: &mut SystemContext<'_>| {
            ctx.deferred().run(|world| {
                world.insert_resource(Cache(1));
            });
        };
        registrar.system(Phase::Update, FnSystem::new("cache", Access::new(), insert));
    });
    let vandal = plugin("vandal", &[], |registrar| {
        let remove = |ctx: &mut SystemContext<'_>| {
            ctx.deferred().run(|world| {
                world.remove_resource::<Extensions>();
            });
        };
        registrar.system(
            Phase::Update,
            FnSystem::new("remove", Access::new(), remove),
        );
    });
    engine.install(vec![spawner, cacher, vandal]).unwrap();
    assert!(engine.update(FRAME).is_empty());

    assert!(failure(&engine, "spawner").contains("component `test.position` was not declared"));
    assert!(failure(&engine, "cacher").contains("resource `test.cache` was not declared"));
    assert!(failure(&engine, "vandal").contains("resource `engine.extensions` was not declared"));
    assert_eq!(engine.world().entity_count(), 0);
}

#[test]
fn late_resource_goes_away_with_its_plugin() {
    let mut engine = Engine::default();
    let game = plugin("game", &[], |registrar| {
        registrar.late_resource::<Cache>();
        let insert = |ctx: &mut SystemContext<'_>| {
            ctx.deferred().run(|world| {
                world.insert_resource(Cache(1));
            });
        };
        registrar.system(Phase::Update, FnSystem::new("cache", Access::new(), insert));
    });
    engine.install(vec![game]).unwrap();
    engine.update(FRAME);
    assert_eq!(engine.world().resource::<Cache>().unwrap().0, 1);

    let next = plugin("game", &[], |registrar| registrar.resource(Cache(2)));
    engine.install(vec![next]).unwrap();
    assert_eq!(engine.world().resource::<Cache>().unwrap().0, 2);
    engine.uninstall("game");
    assert!(engine.world().resource::<Cache>().is_none());
}

#[test]
fn resource_conflict_names_the_other_plugin() {
    let owner = |id| plugin(id, &[], |registrar| registrar.resource(Cache(1)));
    let mut engine = Engine::default();
    let conflict = |owner| {
        Err(PluginError::ResourceConflict {
            resource: "test.cache",
            owner,
        })
    };
    assert_eq!(engine.install(vec![owner("a"), owner("b")]), conflict("a"));

    engine.world_mut().insert_resource(Cache(0));
    assert_eq!(engine.install(vec![owner("a")]), conflict("engine"));
}

#[test]
fn refused_install_keeps_events() {
    let mut engine = Engine::default();
    let seen = Arc::new(AtomicUsize::new(0));
    let counter = seen.clone();
    let reader = plugin("reader", &[], move |registrar| {
        let counter = counter.clone();
        registrar.event::<Ping>();
        registrar.system(
            Phase::Update,
            FnSystem::new("read", Access::new(), move |ctx| {
                counter.fetch_add(ctx.events::<Ping>().len(), Ordering::Relaxed);
            }),
        );
    });
    engine.install(vec![reader]).unwrap();
    engine.world_mut().emit(Ping);
    let selfish = plugin("selfish", &["selfish"], |_| {});
    assert_eq!(
        engine.install(vec![selfish]),
        Err(PluginError::Cycle(vec!["selfish"]))
    );
    engine.update(FRAME);
    assert_eq!(seen.load(Ordering::Relaxed), 1);
}

#[test]
fn only_members_of_a_cycle_are_reported() {
    let idle = |id, dependencies| plugin(id, dependencies, |_| {});
    let batch = vec![
        idle("a", &["b"]),
        idle("b", &["a", "base"]),
        idle("base", &[]),
        idle("user", &["a"]),
    ];
    assert_eq!(
        Engine::default().install(batch),
        Err(PluginError::Cycle(vec!["a", "b"]))
    );
}

#[test]
fn callbacks_cannot_be_added_while_running() {
    let mut engine = Engine::default();
    let game = plugin("game", &[], |registrar| {
        registrar.event::<Ping>();
        let subscribe = |ctx: &mut SystemContext<'_>| {
            ctx.deferred().run(|world| {
                world.subscribe::<Ping>(|_, _, _| {});
            });
        };
        registrar.system(
            Phase::Update,
            FnSystem::new("listen", Access::new(), subscribe),
        );
    });
    engine.install(vec![game]).unwrap();
    engine.update(FRAME);
    assert!(failure(&engine, "game").contains("must be declared by the plugin"));
}

#[test]
fn undeclared_events_are_refused() {
    let mut engine = Engine::default();
    let reader = plugin("reader", &[], |registrar| {
        let read = |ctx: &mut SystemContext<'_>| {
            ctx.events::<Ping>();
        };
        registrar.system(Phase::Update, FnSystem::new("read", Access::new(), read));
    });
    let sender = plugin("sender", &[], |registrar| {
        let send = |ctx: &mut SystemContext<'_>| ctx.emit(Ping);
        registrar.system(Phase::Update, FnSystem::new("send", Access::new(), send));
    });
    engine.install(vec![reader, sender]).unwrap();
    assert!(engine.update(FRAME).is_empty());
    for id in ["reader", "sender"] {
        assert!(failure(&engine, id).contains("was not declared"));
    }
}

/// The same component as `Position`, compiled another time.
#[derive(Component, Reflect, Default)]
#[component(id = "test.position")]
struct NewPosition(f32);

#[test]
fn access_of_a_system_declares_what_it_uses() {
    let mut engine = Engine::default();
    let owner = plugin("owner", &[], |registrar| registrar.component::<Position>());
    let reader = plugin("reader", &[], |registrar| {
        let access = Access::new().query::<&NewPosition>();
        registrar.system(Phase::Update, FnSystem::new("read", access, |_| {}));
    });
    let mismatch = Err(PluginError::Mismatch {
        definition: "test.position",
        plugins: ["owner", "reader"],
    });
    assert_eq!(engine.install(vec![owner, reader]), mismatch);
}

#[test]
fn child_refused_because_of_its_parent_starts_once_it_is_fixed() {
    let mut engine = Engine::default();
    let child = plugin("child", &["parent"], |registrar| {
        registrar.component::<NewPosition>();
    });
    engine.install(vec![child]).unwrap();
    let old = plugin("parent", &[], |registrar| registrar.component::<Position>());
    engine.install(vec![old]).unwrap();
    assert!(failure(&engine, "child").contains("different versions of `test.position`"));

    let new = plugin("parent", &[], |registrar| {
        registrar.component::<NewPosition>();
    });
    engine.install(vec![new]).unwrap();
    assert_eq!(engine.plugin_state("child"), Some(&PluginState::Active));
}

mod extensions {
    use super::*;

    trait Format: Send + Sync {
        fn name(&self) -> &'static str;
    }

    engine_api::extension_point! {
        Formats("test.formats"): dyn Format
    }

    /// The same extension point, compiled another time.
    struct OtherFormats;

    impl engine_api::ExtensionPoint for OtherFormats {
        const ID: &'static str = "test.formats";
        const SCHEMA: ecs::Schema = ecs::Schema::new(ecs::unique_token!());
        type Item = dyn Format;
    }

    struct Named(&'static str, Arc<AtomicBool>);

    impl Format for Named {
        fn name(&self) -> &'static str {
            assert!(!self.1.load(Ordering::Relaxed), "unreadable");
            self.0
        }
    }

    #[test]
    fn broken_extension_only_stops_the_plugin_that_brought_it() {
        let mut engine = Engine::default();
        let parent = plugin("import", &[], |registrar| {
            registrar.extension_point::<Formats>();
            let scan = |ctx: &mut SystemContext<'_>| {
                let extensions = ctx.resource::<Extensions>().unwrap();
                let names = extensions
                    .get::<Formats>()
                    .filter_map(|format| format.call(|format| format.name()));
                assert!(names.count() >= 1);
            };
            let access = Access::new().read_resource::<Extensions>();
            registrar.system(Phase::Update, FnSystem::new("scan", access, scan));
        });
        let format = |id, broken| {
            plugin(id, &["import"], move |registrar| {
                let broken = Arc::new(AtomicBool::new(broken));
                registrar.provide::<Formats>(Box::new(Named(id, broken)));
            })
        };
        let batch = vec![parent, format("gltf", false), format("fbx", true)];
        engine.install(batch).unwrap();

        assert!(engine.update(FRAME).is_empty());
        assert_eq!(failure(&engine, "fbx"), "an extension failed: unreadable");
        for id in ["import", "gltf"] {
            assert_eq!(engine.plugin_state(id), Some(&PluginState::Active));
        }
    }

    #[test]
    fn plugins_must_agree_on_the_version_of_a_trait() {
        let mut engine = Engine::default();
        let old = plugin("fbx", &[], |registrar| {
            let working = Arc::new(AtomicBool::new(false));
            registrar.provide::<Formats>(Box::new(Named("fbx", working)));
        });
        engine.install(vec![old]).unwrap();
        let new = plugin("import", &[], |registrar| {
            registrar.extension_point::<OtherFormats>();
        });
        assert_eq!(
            engine.install(vec![new]),
            Err(PluginError::Mismatch {
                definition: "test.formats",
                plugins: ["fbx", "import"]
            })
        );

        let extensions = engine.world().resource::<Extensions>().unwrap();
        let read = ecs::catch_panic(|| extensions.get::<OtherFormats>().count());
        assert!(read.unwrap_err().contains("built against another version"));
    }
}
