use crate::targets::with_mesh;
use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use edit_mesh_types::{Domain, EditMesh, EditableMesh, StoredMesh, names};
use editor_api::egui::Ui;
use editor_api::ui_kit::{Entry, tr};
use editor_api::{
    Action, ActionContext, ActionError, ActionLook, EditorRegistrar, FieldLook, PanelContext,
};
use engine_api::Assets;
use engine_api::ecs::{Component, Entity};
use mesh_tools_types::sharp_edges;
use modeling_editor_types::{InSteps, MenuHead, MenuHeads, OperationMenu, Steps, menus};

/// The choices, in the order of the list.
const CHOICES: [(&str, Shading); 3] = [
    ("Flat faces", Shading::Flat),
    ("Smooth by angle", Shading::SmoothByAngle),
    ("Smooth everywhere", Shading::Smooth),
];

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
    for menu in [&menus::OBJECT, &menus::MESH] {
        registrar.provide::<MenuHeads>(Box::new(ShadingChoice(menu)));
    }
}

/// The choice of how light goes over the selected objects, at the top of a list. It shows the one of the last object.
struct ShadingChoice(&'static OperationMenu);

impl MenuHead for ShadingChoice {
    fn menu(&self) -> &'static OperationMenu {
        self.0
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut PanelContext) {
        let main = ctx.selection.main();
        let Some(path) = main.and_then(|main| ctx.world.get::<EditableMesh>(main)) else {
            return;
        };
        let assets = ctx.world.resource::<Assets>();
        let mesh = assets.and_then(|assets| assets.get::<StoredMesh>(&path.path).cloned());
        let current = mesh.and_then(|mesh| Shading::of(&mesh.0));
        Entry::title(ui, tr("Shade"));
        for (label, shading) in CHOICES {
            let entry = Entry::new(tr(label)).checked(current == Some(shading));
            if entry.show(ui).clicked() {
                ctx.commands.act(&ShadeObjects {
                    shading,
                    ..ShadeObjects::default()
                });
            }
        }
    }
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

impl Shading {
    /// How light goes over a mesh. `None` if only some of its faces are smooth.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    fn of(mesh: &EditMesh) -> Option<Self> {
        let marks = |domain, name| {
            let marks = mesh.values::<bool>(domain, name);
            marks.map(|marks| (marks.contains(&true), marks.contains(&false)))
        };
        let has_sharp = marks(Domain::Edge, names::SHARP).is_some_and(|(is_some, _)| is_some);
        match marks(Domain::Face, names::SMOOTH) {
            None | Some((false, _)) => Some(Self::Flat),
            Some((true, true)) => None,
            Some((true, false)) if has_sharp => Some(Self::SmoothByAngle),
            Some((true, false)) => Some(Self::Smooth),
        }
    }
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
