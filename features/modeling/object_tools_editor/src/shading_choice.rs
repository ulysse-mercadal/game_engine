//! The choice of how light goes over objects, at the top of the lists of the view, and the box with its settings.

use crate::provide;
use crate::shade::{FOLLOWS, MODIFIER, ShadeObjects, Shading, USUAL_ANGLE, modifier};
use edit_mesh_types::{EditMesh, EditableMesh, StoredMesh};
use editor_api::egui::{Id, Ui};
use editor_api::ui_kit::{Block, Entry, Icon, Number, Property, number, tr};
use editor_api::{EditorRegistrar, PanelContext, WorldView};
use engine_api::Assets;
use engine_api::ecs::{Entity, Resource};
use modeling_editor_types::{
    LastOperation, MODELING, MenuAction, MenuHead, MenuHeads, OperationMenu, RightClick, WorkOn,
    menus,
};
use scene_editor_types::{ViewBox, ViewBoxes};
use std::sync::Arc;

/// Adds them.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    for menu in [&menus::OBJECT, &menus::MESH] {
        registrar.provide::<MenuHeads>(Box::new(ShadingChoice(menu)));
    }
    let lines = CHOICES
        .into_iter()
        .zip(10..)
        .map(|((label, shading), order)| {
            let action = ShadeObjects {
                shading,
                ..ShadeObjects::default()
            };
            let line = MenuAction::out_of_menus(label, action).only_on(WorkOn::Objects);
            line.at_right_click(RightClick::new(order))
        });
    provide(registrar, lines);
    registrar.provide::<ViewBoxes>(Box::new(ShadingBox));
}

/// The choices, in the order of the list.
const CHOICES: [(&str, Shading); 3] = [
    ("Flat faces", Shading::Flat),
    ("Smooth by angle", Shading::SmoothByAngle),
    ("Smooth everywhere", Shading::Smooth),
];

/// How light goes over an object.
#[derive(Clone, Copy)]
struct Shaded {
    /// `None` if only some of its faces are smooth.
    shading: Option<Shading>,
    /// The smallest angle of a sharp edge, in degrees, if the object looks for them again by itself.
    followed: Option<f32>,
}

impl Shaded {
    /// How light goes over an object now. `None` if it has no mesh that can be edited.
    ///
    /// # Arguments
    ///
    /// * `world` - Where the object is.
    /// * `object` - The object.
    fn of(world: WorldView, object: Entity) -> Option<Self> {
        let path = world.get::<EditableMesh>(object)?.path.clone();
        let assets = world.resource::<Assets>()?;
        let shading = Shading::of(&assets.get::<StoredMesh>(&path)?.0);
        let settings = modifier(world, object).and_then(|it| world.value(it, MODIFIER)?.ok());
        let angle = settings.and_then(|settings| settings.get("angle")?.as_f64());
        let is_smooth = shading != Some(Shading::Flat);
        let followed = angle.filter(|_| is_smooth).map(|it| it.to_degrees() as f32);
        Some(Self {
            shading: match followed {
                Some(_) => Some(Shading::SmoothByAngle),
                None => shading,
            },
            followed,
        })
    }
}

/// The last object that the user smoothed by angle in the list. It is in the session.
#[derive(Resource, Clone)]
#[resource(id = "object_tools_editor.smoothed")]
struct Smoothed {
    object: Entity,
    /// In degrees.
    angle: f32,
    /// What the last operation gave then. Once there is another one, its settings take the room.
    after: Option<Arc<EditMesh>>,
}

/// What the last operation gave.
///
/// # Arguments
///
/// * `ctx` - Where it is.
fn last_result(ctx: &PanelContext) -> Option<Arc<EditMesh>> {
    let last = ctx.session.get::<LastOperation>();
    last.map(|last| last.result.clone())
}

/// The choice of how light goes over the selected objects, at the top of a list. It shows the one of the last object.
struct ShadingChoice(&'static OperationMenu);

impl MenuHead for ShadingChoice {
    fn menu(&self) -> &'static OperationMenu {
        self.0
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut PanelContext) {
        let main = ctx.selection.main();
        let shaded = main.and_then(|main| Some((main, Shaded::of(ctx.world, main)?)));
        let Some((object, shaded)) = shaded else {
            return;
        };
        for (label, shading) in CHOICES {
            let entry = Entry::new(tr(label)).checked(shaded.shading == Some(shading));
            if entry.show(ui).clicked() {
                choose(ctx, object, shaded, shading);
            }
        }
    }
}

/// Changes how light goes over the selected objects. The sharp edges follow the shape from the start.
///
/// # Arguments
///
/// * `ctx` - What makes the change.
/// * `object` - The last object.
/// * `shaded` - How light goes over it before.
/// * `shading` - What the user chose.
fn choose(ctx: &mut PanelContext, object: Entity, shaded: Shaded, shading: Shading) {
    let angle = shaded.followed.unwrap_or(USUAL_ANGLE);
    let after = last_result(ctx);
    ctx.session.insert(Smoothed {
        object,
        angle,
        after,
    });
    if shading == Shading::SmoothByAngle && shaded.shading == Some(shading) {
        return;
    }
    ctx.commands.act(&ShadeObjects {
        shading,
        angle,
        follows_shape: ctx.world.component(MODIFIER).is_some(),
        ..ShadeObjects::default()
    });
}

/// The box over the view with the angle, once the user chose to smooth by angle.
struct ShadingBox;

impl ViewBox for ShadingBox {
    fn workspace(&self) -> Option<&str> {
        Some(MODELING)
    }

    fn is_shown(&self, ctx: &PanelContext) -> bool {
        let Some(smoothed) = ctx.session.get::<Smoothed>() else {
            return false;
        };
        let last = last_result(ctx);
        let is_last = match (&smoothed.after, &last) {
            (Some(after), Some(last)) => Arc::ptr_eq(after, last),
            (after, last) => after.is_none() && last.is_none(),
        };
        let shaded = Shaded::of(ctx.world, smoothed.object);
        let shading = shaded.and_then(|shaded| shaded.shading);
        is_last
            && ctx.selection.main() == Some(smoothed.object)
            && shading == Some(Shading::SmoothByAngle)
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut PanelContext) {
        let smoothed = ctx.session.get::<Smoothed>().cloned();
        let shaded = smoothed.and_then(|it| Some((Shaded::of(ctx.world, it.object)?, it)));
        let Some((shaded, smoothed)) = shaded else {
            return;
        };
        let block = Block::new(Id::unique("shading"), Icon::Material, tr("Shade"));
        block.show(ui, |ui| settings(ui, ctx, shaded, smoothed));
    }
}

/// The angle, and whether the sharp edges follow the shape.
///
/// # Arguments
///
/// * `ui` - The box.
/// * `ctx` - What makes the changes.
/// * `shaded` - How light goes over the object now.
/// * `smoothed` - What the user chose.
fn settings(ui: &mut Ui, ctx: &mut PanelContext, shaded: Shaded, mut smoothed: Smoothed) {
    let look = Number {
        unit: "°",
        speed: 0.5,
        range: 0.0..=180.0,
        decimals: 0,
        step: Some(1.0),
        has_gauge: true,
    };
    let follows = shaded.followed.is_some();
    let angle = shaded.followed.unwrap_or(smoothed.angle);
    let label = tr("Angle");
    let field = |ui: &mut Ui| number(ui, label, f64::from(angle), &look);
    let edited = Property::new(label).show(ui, field).0;
    let is_switched = Entry::new(tr(FOLLOWS)).toggle(follows).show(ui).clicked();
    let mut action = ShadeObjects {
        shading: Shading::SmoothByAngle,
        angle,
        follows_shape: follows != is_switched,
        ..ShadeObjects::default()
    };
    if let Some(edited) = edited {
        action.angle = edited.value as f32;
        match edited.gesture {
            Some(gesture) => ctx.commands.act_during(gesture, &action),
            None => ctx.commands.act(&action),
        }
    } else if is_switched {
        ctx.commands.act(&action);
    }
    smoothed.angle = action.angle;
    ctx.session.insert(smoothed);
}
