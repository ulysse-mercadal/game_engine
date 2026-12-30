use crate::reset::without;
use crate::targets::with_mesh;
use crate::{line, provide, shortcut};
use bevy_reflect::Reflect;
use edit_mesh_types::EditableMesh;
use editor_api::egui::{Key, Modifiers};
use editor_api::ui_kit::tr;
use editor_api::{Action, ActionContext, ActionError, ActionLook, EditorRegistrar, FieldLook};
use engine_api::ecs::{Component, Entity};
use engine_api::{CommandError, SetComponent};
use glam::Affine3A;
use modeling_editor_types::{
    InSteps, ModifierBinding, OperationMenu, RightClick, Steps, ancestors, menus,
};
use modeling_types::is_shared;
use scene_types::Transform;

const MENU: OperationMenu = OperationMenu::new("object_tools.apply", "Apply", 14)
    .opened_with(&[shortcut(Modifiers::COMMAND, Key::A)])
    .inside(&menus::OBJECT)
    .at_right_click(RightClick::new(31));

/// Adds the tool.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    let look = ActionLook::<ApplyPlace>::new("Apply")
        .field(FieldLook::new("position", "Position"))
        .field(FieldLook::new("rotation", "Rotation"))
        .field(FieldLook::new("scale", "Size"));
    registrar.action(look);
    let lines = [
        ("Position", [true, false, false]),
        ("Rotation", [false, true, false]),
        ("Size", [false, false, true]),
        ("Rotation and size", [false, true, true]),
        ("Everything", [true; 3]),
    ];
    let lines = lines.map(|(label, [position, rotation, scale])| {
        let action = ApplyPlace {
            objects: Vec::new(),
            position,
            rotation,
            scale,
        };
        line(label, &MENU, action)
    });
    provide(registrar, lines);
}

/// Puts the position, the rotation or the size of objects in their mesh, so that they start again
/// from nothing. The mesh and what is below the objects stay where they are in the world. Only an
/// object that is turned below one with different scales along its axes can change a bit.
#[derive(Component, Reflect, Clone, Debug)]
#[component(id = "mesh.apply_place")]
pub struct ApplyPlace {
    /// Those to change, or the selected ones if there is none. No other object can have the same
    /// mesh.
    pub objects: Vec<Entity>,
    /// Puts the objects at the origin of their parent.
    pub position: bool,
    /// Gives them the rotation of their parent.
    pub rotation: bool,
    /// Gives them a size of 1.
    pub scale: bool,
}

impl Default for ApplyPlace {
    fn default() -> Self {
        Self {
            objects: Vec::new(),
            position: true,
            rotation: true,
            scale: true,
        }
    }
}

impl Action for ApplyPlace {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        ctx.check_stopped()?;
        with_mesh(ctx, &self.objects).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        let objects = ctx.objects(&self.objects)?;
        let changed = with_mesh(ctx, &self.objects)?;
        let bindings = ModifierBinding::all(ctx.extensions);
        let change = move |steps: &mut Steps| {
            let mut objects = changed;
            objects.sort_by_cached_key(|object| ancestors(steps.world, *object).count());
            let mut objects = objects.into_iter();
            objects.try_for_each(|object| self.apply_to(steps, object, &bindings))
        };
        ctx.commands.run(tr("Apply"), InSteps { objects, change });
        Ok(())
    }
}

impl ApplyPlace {
    /// Puts the place of an object in its mesh.
    ///
    /// # Arguments
    ///
    /// * `steps` - What makes the changes.
    /// * `object` - The object.
    /// * `bindings` - How modifiers remember other objects.
    fn apply_to(
        &self,
        steps: &mut Steps,
        object: Entity,
        bindings: &[ModifierBinding],
    ) -> Result<(), CommandError> {
        let stored = steps.mesh(object)?;
        if is_shared(&steps.world.query::<&EditableMesh>(), &stored.path) {
            return Err(CommandError::new("other objects use the same mesh"));
        }
        let old = steps.world.get::<Transform>(object).map(|place| *place);
        let old = old.unwrap_or_default();
        let new = without(old, [self.position, self.rotation, self.scale]);
        let applied = new.affine().inverse() * old.affine();
        if !applied.is_finite() || applied.matrix3.determinant() == 0.0 {
            return Err(CommandError::new("the object is flat"));
        }
        if applied.abs_diff_eq(Affine3A::IDENTITY, 0.0) {
            return Ok(());
        }
        steps.replace(&stored.path, stored.mesh.placed(applied))?;
        steps.move_bound(object, applied, bindings)?;
        steps.run(SetComponent::new(object, &new))?;
        for child in steps.children(object) {
            steps.change_place(child, |place| applied * place)?;
        }
        Ok(())
    }
}
