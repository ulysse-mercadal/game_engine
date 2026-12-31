use crate::{line, provide, shortcut};
use bevy_reflect::Reflect;
use editor_api::egui::{Key, Modifiers};
use editor_api::ui_kit::tr;
use editor_api::{Action, ActionContext, ActionError, ActionLook, EditorRegistrar, FieldLook};
use engine_api::ecs::{Component, Entity};
use modeling_editor_types::{OperationMenu, menus};
use scene_editor_types::place_objects;
use scene_types::Transform;

const MENU: OperationMenu =
    OperationMenu::new("object_tools.reset", "Put back to zero", 13).inside(&menus::OBJECT);

/// Adds the tool.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    let look = ActionLook::<ResetPlace>::new("Put back to zero")
        .field(FieldLook::new("position", "Position"))
        .field(FieldLook::new("rotation", "Rotation"))
        .field(FieldLook::new("scale", "Size"));
    registrar.action(look);
    let reset = |[position, rotation, scale]: [bool; 3]| ResetPlace {
        objects: Vec::new(),
        position,
        rotation,
        scale,
    };
    let lines = [
        ("Place to zero", [true, false, false], Key::G),
        ("Rotation to zero", [false, true, false], Key::R),
        ("Size to 1", [false, false, true], Key::S),
    ];
    let lines = lines.map(|(label, parts, key)| {
        line(label, &MENU, reset(parts)).shortcut(shortcut(Modifiers::ALT, key))
    });
    provide(registrar, lines);
    provide(registrar, [line("Everything", &MENU, reset([true; 3]))]);
}

/// Puts objects back where they start: at the origin of their parent, without a rotation, with a size
/// of 1.
#[derive(Component, Reflect, Clone, Debug)]
#[component(id = "modeling.reset_place")]
pub struct ResetPlace {
    /// Those to change, or the selected ones if there is none.
    pub objects: Vec<Entity>,
    /// Puts them at the origin.
    pub position: bool,
    /// Takes their rotation away.
    pub rotation: bool,
    /// Gives them a size of 1.
    pub scale: bool,
}

impl Default for ResetPlace {
    fn default() -> Self {
        Self {
            objects: Vec::new(),
            position: true,
            rotation: true,
            scale: true,
        }
    }
}

impl Action for ResetPlace {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        ctx.objects(&self.objects).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let objects = ctx.objects(&self.objects)?.into_iter();
        let places = objects.filter_map(|object| {
            let place = *ctx.world.get::<Transform>(object)?;
            let parts = [self.position, self.rotation, self.scale];
            Some((object, without(place, parts)))
        });
        let places: Vec<_> = places.collect();
        if let Some(changes) = place_objects(ctx.world, places) {
            ctx.commands.run(tr("Put back to zero"), changes);
        }
        Ok(())
    }
}

/// What is left of a place once some of its parts are gone.
///
/// # Arguments
///
/// * `place` - The place.
/// * `parts` - Whether its position, its rotation and its scale go.
pub fn without(place: Transform, parts: [bool; 3]) -> Transform {
    let nothing = Transform::default();
    let [position, rotation, scale] = parts.map(|goes| if goes { nothing } else { place });
    Transform {
        translation: position.translation,
        rotation: rotation.rotation,
        scale: scale.scale,
    }
}
