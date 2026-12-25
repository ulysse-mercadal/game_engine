mod common;

use bevy_reflect::Reflect;
use common::{FRAME, idle, plugin};
use ecs::{
    Access, Component, Event, FnSystem, Host, Lifecycle, Phase, Resource, ScheduleError, World,
};
use engine::{Engine, PluginError, PluginState};
use engine_api::{ExtensionPoint, Extensions, LogicPlugin};

engine_api::extension_point! {
    /// Extension point of the "import" plugin.
    Formats("import.formats"): dyn Format
}

pub trait Format: Send + Sync {
    /// Extension of the files of this format.
    fn extension(&self) -> &str;
}

struct Named(&'static str);

impl Format for Named {
    fn extension(&self) -> &str {
        self.0
    }
}

/// A plugin that brings a file format.
///
/// # Arguments
///
/// * `id` - Its id.
/// * `extension` - Extension of the files.
fn format_plugin(id: &'static str, extension: &'static str) -> Box<dyn LogicPlugin> {
    plugin(id, &["import"], move |registrar| {
        registrar.provide::<Formats>(Box::new(Named(extension)));
    })
}

/// Extension of each file format, in the order of their plugins.
///
/// # Arguments
///
/// * `world` - The world.
fn formats(world: &World) -> Vec<String> {
    let extensions = world.resource::<Extensions>().unwrap();
    let formats = extensions.get::<Formats>();
    formats
        .filter_map(|format| format.call(|format| format.extension().to_owned()))
        .collect()
}

#[derive(Component, Reflect, Default)]
#[component(id = "test.health")]
struct Health(u32);

#[derive(Resource)]
#[resource(id = "test.rules")]
struct Rules(u32);

#[derive(Event)]
struct Hit;

#[test]
fn child_plugins_wait_for_their_parent() {
    let mut engine = Engine::default();
    engine.install(vec![format_plugin("fbx", "fbx")]).unwrap();
    let waiting = PluginState::Waiting(vec!["import"]);
    assert_eq!(engine.plugin_state("fbx"), Some(&waiting));
    assert!(formats(engine.world()).is_empty());

    engine.install(vec![plugin("import", &[], |_| {})]).unwrap();
    engine.install(vec![format_plugin("gltf", "glb")]).unwrap();
    assert_eq!(formats(engine.world()), ["fbx", "glb"]);

    engine.uninstall("import");
    assert_eq!(engine.plugin_state("gltf"), Some(&waiting));
    assert!(formats(engine.world()).is_empty());
}

#[test]
fn a_batch_is_sorted_by_dependencies() {
    let mut engine = Engine::default();
    let batch = vec![
        format_plugin("fbx", "fbx"),
        plugin("import", &["core"], |_| {}),
        plugin("core", &[], |_| {}),
    ];
    engine.install(batch).unwrap();
    assert!(
        engine
            .plugins()
            .all(|plugin| plugin.state == PluginState::Active)
    );
}

#[test]
fn replaced_parent_keeps_its_children() {
    let mut engine = Engine::default();
    let parent = || plugin("import", &[], |_| {});
    engine
        .install(vec![parent(), format_plugin("fbx", "fbx")])
        .unwrap();
    engine.install(vec![parent()]).unwrap();
    assert_eq!(formats(engine.world()), ["fbx"]);

    engine.install(vec![format_plugin("fbx", "fbx2")]).unwrap();
    assert_eq!(formats(engine.world()), ["fbx2"]);
}

#[test]
fn cycles_are_refused() {
    let mut engine = Engine::default();
    engine.install(vec![plugin("a", &["b"], |_| {})]).unwrap();
    let result = engine.install(vec![plugin("b", &["a"], |_| {})]);
    assert_eq!(result, Err(PluginError::Cycle(vec!["a", "b"])));
}

#[test]
fn failed_install_changes_nothing() {
    let mut engine = Engine::default();
    let working = |value| {
        plugin("game", &[], move |registrar| {
            registrar.component::<Health>();
            registrar.resource(Rules(value));
            registrar.system(Phase::Update, idle("game"));
        })
    };
    engine.install(vec![working(1)]).unwrap();
    engine
        .install(vec![plugin("other", &[], |registrar| {
            registrar.system(Phase::Update, idle("other"));
        })])
        .unwrap();

    let same_resource = plugin("thief", &[], |registrar| registrar.resource(Rules(9)));
    assert_eq!(
        engine.install(vec![same_resource]),
        Err(PluginError::ResourceConflict {
            resource: "test.rules",
            owner: "game"
        })
    );
    let same_system = plugin("game", &[], |registrar| {
        registrar.resource(Rules(9));
        registrar.system(Phase::Update, idle("other"));
    });
    let duplicate = ScheduleError::DuplicateName("other".into());
    assert_eq!(
        engine.install(vec![working(5), same_system]),
        Err(PluginError::DuplicateId("game"))
    );
    let same_system = plugin("game", &[], |registrar| {
        registrar.resource(Rules(9));
        registrar.system(Phase::Update, idle("other"));
    });
    assert_eq!(
        engine.install(vec![same_system]),
        Err(PluginError::Schedule(duplicate))
    );
    let broken = plugin("game", &[], |_| panic!("no config"));
    assert!(matches!(
        engine.install(vec![broken]),
        Err(PluginError::Panic { plugin: "game", .. })
    ));

    assert_eq!(engine.world().resource::<Rules>().unwrap().0, 1);
    assert_eq!(engine.schedule().stats().len(), 2);
    assert_eq!(engine.plugins().count(), 2);
}

#[test]
fn failing_plugin_is_stopped_with_its_children() {
    let mut engine = Engine::default();
    let broken = plugin("import", &[], |registrar| {
        registrar.component::<Health>();
        registrar.resource(Rules(1));
        registrar.system(
            Phase::Update,
            FnSystem::new("import.scan", Access::new(), |_| panic!("disk on fire")),
        );
    });
    let bystander = plugin("game", &[], |registrar| {
        registrar.system(Phase::Update, idle("game"));
    });
    engine
        .install(vec![broken, bystander, format_plugin("fbx", "fbx")])
        .unwrap();
    let entity = engine.world_mut().spawn(Health(3)).unwrap();

    assert!(engine.update(FRAME).is_empty());
    let Some(PluginState::Failed(reason)) = engine.plugin_state("import") else {
        panic!("the plugin should have failed");
    };
    assert_eq!(reason, "system `import.scan` failed: disk on fire");
    assert_eq!(
        engine.plugin_state("fbx"),
        Some(&PluginState::Waiting(vec!["import"]))
    );
    assert_eq!(engine.plugin_state("game"), Some(&PluginState::Active));
    assert!(engine.world().resource::<Rules>().is_none());
    assert_eq!(engine.world().get::<Health>(entity).unwrap().0, 3);

    engine.install(vec![plugin("import", &[], |_| {})]).unwrap();
    assert_eq!(engine.plugin_state("fbx"), Some(&PluginState::Active));
}

#[test]
fn failing_callback_stops_its_plugin() {
    let mut engine = Engine::default();
    let broken = plugin("game", &[], |registrar| {
        registrar.subscribe::<Hit>(|_, _, _| panic!("no armor"));
    });
    engine.install(vec![broken]).unwrap();
    engine.world_mut().emit(Hit);
    engine.update(FRAME);
    let state = engine.plugin_state("game");
    assert!(matches!(state, Some(PluginState::Failed(_))));
}

#[test]
fn a_resource_of_the_game_goes_back_to_its_first_value() {
    #[derive(Resource, Clone)]
    #[resource(id = "test.score")]
    struct Score(u32);

    let mut engine = Engine::default();
    let game = plugin("game", &[], |registrar| {
        registrar.game_resource(Score(3));
        registrar.resource(Rules(1));
    });
    engine.install(vec![game]).unwrap();
    engine.world().resource_mut::<Score>().unwrap().0 = 7;
    engine.world().resource_mut::<Rules>().unwrap().0 = 7;
    engine.restart();
    assert_eq!(engine.world().resource::<Score>().unwrap().0, 3);
    assert_eq!(engine.world().resource::<Rules>().unwrap().0, 7);

    engine.uninstall("game");
    engine.restart();
    assert!(engine.world().resource::<Score>().is_none());
}

#[test]
fn uninstalled_plugin_leaves_no_code_behind() {
    let mut engine = Engine::default();
    let game = plugin("game", &[], |registrar| {
        registrar.system(Phase::Update, idle("game"));
        registrar.observe::<Health>(Lifecycle::Added, |_, _, deferred| {
            deferred.spawn(());
        });
    });
    engine.install(vec![game]).unwrap();
    assert!(engine.uninstall("game"));
    assert!(!engine.uninstall("game"));

    engine.world_mut().spawn(Health(1)).unwrap();
    engine.update(FRAME);
    assert_eq!(engine.world().entity_count(), 1);
    assert!(engine.schedule().stats().is_empty());
}

#[test]
fn replaced_plugin_keeps_component_data() {
    #[derive(Component, Reflect, Default)]
    #[component(id = "test.health", version = 2)]
    struct HealthV2(u32);

    let mut engine = Engine::default();
    let game = plugin("game", &[], |registrar| registrar.component::<Health>());
    engine.install(vec![game]).unwrap();
    let entity = engine.world_mut().spawn(Health(3)).unwrap();

    let other = plugin("hud", &[], |registrar| registrar.component::<Health>());
    engine.install(vec![other]).unwrap();
    let next = || plugin("game", &[], |registrar| registrar.component::<HealthV2>());
    assert_eq!(
        engine.install(vec![next()]),
        Err(PluginError::Mismatch {
            definition: "test.health",
            plugins: ["hud", "game"]
        })
    );

    let hud = plugin("hud", &[], |registrar| registrar.component::<HealthV2>());
    engine.install(vec![next(), hud]).unwrap();
    assert_eq!(engine.world().get::<HealthV2>(entity).unwrap().0, 3);
}

/// The other plugin gets its group once the first one is gone.
#[test]
fn groups_live_as_long_as_their_plugin() {
    #[derive(Component, Reflect, Default)]
    #[component(id = "test.armor")]
    struct Armor(u32);

    #[derive(Component, Reflect, Default)]
    #[component(id = "test.shield")]
    struct Shield(u32);

    let mut engine = Engine::default();
    let game = || {
        plugin("game", &[], |registrar| {
            registrar.group::<(Health, Armor)>();
        })
    };
    let other = plugin("other", &[], |registrar| {
        registrar.group::<(Health, Shield)>();
    });
    engine.install(vec![game(), other]).unwrap();
    assert_eq!(engine.plugin_state("other"), Some(&PluginState::Active));
    let bundle = (Health(1), Armor(2));
    let entity = engine.world_mut().spawn(bundle).unwrap();

    engine.install(vec![game()]).unwrap();
    let query = engine.world().query::<(&Health, &Armor)>();
    let found = query.get(entity).map(|(health, armor)| (health.0, armor.0));
    assert_eq!(found, Some((1, 2)));
    drop(query);
    assert!(engine.world_mut().group::<(Health, Shield)>().is_err());

    engine.uninstall("game");
    assert!(engine.world_mut().group::<(Health, Armor)>().is_err());
    engine.uninstall("other");
    engine.world_mut().group::<(Health, Armor)>().unwrap();
}

#[test]
fn a_plugin_that_cannot_start_leaves_no_group() {
    #[derive(Component, Reflect, Default)]
    #[component(id = "test.mana")]
    struct Mana(u32);

    #[derive(Component, Reflect, Default)]
    #[component(id = "test.stamina")]
    struct Stamina(u32);

    let mut engine = Engine::default();
    let broken = plugin("broken", &[], |registrar| {
        registrar.group::<(Health, Mana)>();
        registrar.group::<(Health, Health)>();
    });
    engine.install(vec![broken]).unwrap();
    assert!(matches!(
        engine.plugin_state("broken"),
        Some(PluginState::Failed(_))
    ));
    engine.world_mut().group::<(Health, Stamina)>().unwrap();
}

#[test]
fn plugin_can_be_replaced_by_one_with_another_id() {
    let mut engine = Engine::default();
    let game = |id| {
        plugin(id, &[], |registrar| {
            registrar.resource(Rules(1));
            registrar.system(Phase::Update, idle("game"));
        })
    };
    engine.install(vec![game("game")]).unwrap();
    engine.replace(&["game"], vec![game("game.v2")]).unwrap();
    assert_eq!(engine.plugin_state("game"), None);
    assert_eq!(engine.plugin_state("game.v2"), Some(&PluginState::Active));
    assert_eq!(engine.schedule().stats().len(), 1);
    assert_eq!(engine.world().resource::<Rules>().unwrap().0, 1);
}

/// The same extension point as `Formats`, compiled another time.
mod rebuilt {
    engine_api::extension_point! {
        pub Formats("import.formats"): dyn super::Format
    }
}

#[test]
fn plugin_built_against_other_types_than_the_engine_is_refused() {
    let mut engine = Engine::default();
    engine.share([rebuilt::Formats::definition()]);
    let outdated = plugin("fbx", &[], |registrar| {
        registrar.provide::<Formats>(Box::new(Named("fbx")));
    });
    assert_eq!(
        engine.install(vec![outdated]),
        Err(PluginError::Outdated {
            definition: "import.formats",
            plugin: "fbx"
        })
    );
    let current = plugin("fbx", &[], |registrar| {
        registrar.provide::<rebuilt::Formats>(Box::new(Named("fbx")));
    });
    engine.install(vec![current]).unwrap();
    assert_eq!(engine.plugin_state("fbx"), Some(&PluginState::Active));
}
