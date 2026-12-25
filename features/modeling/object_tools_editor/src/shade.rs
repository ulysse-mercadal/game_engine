use crate::steps::{InSteps, Steps, with_mesh};
use crate::{line, provide};
use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use edit_mesh_types::{Domain, EditMesh, names};
use editor_api::ui_kit::tr;
use editor_api::{Action, ActionContext, ActionError, ActionLook, EditorRegistrar, FieldLook};
use engine_api::ecs::{Component, Entity};
use mesh_tools_types::sharp_edges;
use modeling_editor_types::{OperationMenu, menus};

const MENU: OperationMenu =
    OperationMenu::new("object_tools.shade", "Shade", 50).inside(&menus::OBJECT);

/// Adds the tool.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    let angle = FieldLook::new("angle", "Angle")
        .unit("°")
        .limits(0.0, 180.0);
    registrar.action(ActionLook::<ShadeObjects>::new("Shade").field(angle));
    let lines = [
        ("Smooth everywhere", Shading::Smooth),
        ("Smooth by angle", Shading::SmoothByAngle),
        ("Flat faces", Shading::Flat),
    ];
    let lines = lines.map(|(label, shading)| {
        let action = ShadeObjects {
            shading,
            ..ShadeObjects::default()
        };
        line(label, &MENU, action)
    });
    provide(registrar, lines);
}

/// How light goes from one face to the next one.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum Shading {
    /// Smoothly everywhere, except at the edges that are marked as sharp.
    #[default]
    Smooth,
    /// Smoothly, except where the surface turns more than the angle. The other marks of sharp edges
    /// go away.
    SmoothByAngle,
    /// Each face looks flat.
    Flat,
}

/// Changes how light goes over the whole mesh of objects, and of the others that have the same mesh.
#[derive(Component, Reflect, Clone, Debug)]
#[component(id = "mesh.shade_objects")]
pub struct ShadeObjects {
    /// Those to change, or the selected ones if there is none.
    pub objects: Vec<Entity>,
    /// How light goes from one face to the next one.
    pub shading: Shading,
    /// The smallest angle of a sharp edge, in degrees.
    pub angle: f32,
}

impl Default for ShadeObjects {
    fn default() -> Self {
        Self {
            objects: Vec::new(),
            shading: Shading::default(),
            angle: 30.0,
        }
    }
}

impl Action for ShadeObjects {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        ctx.check_stopped()?;
        with_mesh(ctx, &self.objects).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        let objects = ctx.objects(&self.objects)?;
        let changed = with_mesh(ctx, &self.objects)?;
        let change = move |steps: &mut Steps| {
            let mut objects = changed.into_iter();
            objects.try_for_each(|object| {
                let stored = steps.mesh(object)?;
                steps.replace(&stored.path, self.shaded(&stored.mesh))
            })
        };
        ctx.commands.run(tr("Shade"), InSteps { objects, change });
        Ok(())
    }
}

impl ShadeObjects {
    /// The mesh with this light.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    fn shaded(&self, mesh: &EditMesh) -> EditMesh {
        let mut shaded = mesh.clone();
        shaded.keep_normals(|shaded| {
            let smooth = shaded.values_mut::<bool>(Domain::Face, names::SMOOTH);
            smooth.fill(self.shading != Shading::Flat);
            if self.shading == Shading::SmoothByAngle {
                let sharp = sharp_edges(mesh, self.angle.to_radians());
                let marks = shaded.values_mut::<bool>(Domain::Edge, names::SHARP);
                marks.copy_from_slice(&sharp);
            }
        });
        shaded
    }
}
