//! Where light sees that the surface looks.

use crate::faces::angle;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, Topology};
use editor_api::egui::{Key, Modifiers};
use editor_api::ui_kit::tr;
use editor_api::{Action, ActionContext, ActionError, ActionLook, EditorRegistrar, FieldLook};
use engine_api::ecs::{Component, Entity};
use glam::{Mat3, Vec3};
use mesh_tools_types::Selection;
use modeling_editor_types::{
    CopiedNormal, Given, MenuAction, MenuActions, MeshToChange, OperationEntry, OperationLook,
    WorkOn, menus,
};
use scene_types::GlobalTransform;
use serde_json::json;

const STRENGTHS: &[(&str, &str)] = &[
    ("Weak", "Weak face"),
    ("Medium", "Medium face"),
    ("Strong", "Strong face"),
];

/// How to show the operations on normals.
pub fn looks() -> Vec<OperationLook> {
    let mut looks = vec![
        OperationLook::new("mesh.flip").entry(entry("Flip")),
        make_consistent(),
        OperationLook::new("mesh.normals_from_faces")
            .field(keeps_sharp())
            .entry(adjust("Take those of the faces").only_for(Domain::Face)),
        rotate(),
        point(),
        OperationLook::new("mesh.merge_normals").entry(adjust("Merge the normals")),
        OperationLook::new("mesh.split_normals").entry(adjust("Split the normals")),
        average(),
        OperationLook::new("mesh.set_normals")
            .field(direction("direction", "Direction"))
            .entry(adjust("Paste the normal").given("direction", Given::CopiedNormal)),
        smooth(),
        OperationLook::new("mesh.reset_normals").entry(entry("Follow the shape again")),
    ];
    looks.extend(strengths());
    looks
}

/// Adds the line that copies a normal.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    const LABEL: &str = "Copy the normal";
    registrar.action(ActionLook::<CopyNormal>::new(LABEL));
    let line = MenuAction::new(LABEL, &menus::SET_NORMALS, CopyNormal::default());
    registrar.provide::<MenuActions>(Box::new(line.only_on(WorkOn::Mesh)));
}

/// A line of the menu.
///
/// # Arguments
///
/// * `label` - What the user reads.
fn entry(label: &'static str) -> OperationEntry {
    OperationEntry::new(label, &menus::NORMALS)
}

/// An entry of the menu that changes the normals one by one.
///
/// # Arguments
///
/// * `label` - What the user reads.
fn adjust(label: &'static str) -> OperationEntry {
    OperationEntry::new(label, &menus::SET_NORMALS)
}

/// A setting with the numbers of a direction or of a place.
///
/// # Arguments
///
/// * `name` - The name of the setting.
/// * `label` - What the user reads.
fn direction(name: &'static str, label: &'static str) -> FieldLook {
    FieldLook::new(name, label).decimals(3)
}

/// Whether sharp edges stay.
fn keeps_sharp() -> FieldLook {
    FieldLook::new("keeps_sharp", "Keep the sharp edges")
}

fn make_consistent() -> OperationLook {
    let inside = Modifiers::COMMAND.plus(Modifiers::SHIFT);
    let to_inside = entry("Turn inside").shortcut(inside, Key::N);
    OperationLook::new("mesh.make_consistent")
        .field(FieldLook::new("inside", "Towards the inside"))
        .entry(entry("Turn outside").shortcut(Modifiers::SHIFT, Key::N))
        .entry(to_inside.with("inside", true))
}

fn rotate() -> OperationLook {
    let angle = angle("angle", "Angle");
    OperationLook::new("mesh.rotate_normals")
        .field(angle.limits(-360.0, 360.0))
        .field(direction("axis", "Axis"))
        .entry(adjust("Rotate the normals").follows_mouse())
}

fn point() -> OperationLook {
    let ways = &[
        ("Toward", "Towards the point"),
        ("Away", "Away from the point"),
    ];
    let strength = FieldLook::new("strength", "Strength").limits(0.0, 1.0);
    let line = adjust("Look at the cursor").shortcut(Modifiers::ALT, Key::L);
    OperationLook::new("mesh.point_normals")
        .field(direction("point", "Point").unit("m"))
        .field(FieldLook::new("way", "Direction").variants(ways))
        .field(FieldLook::new(
            "are_parallel",
            "The same direction everywhere",
        ))
        .field(strength.decimals(2))
        .entry(
            line.given("point", Given::Cursor)
                .given("object", Given::Object),
        )
}

fn average() -> OperationLook {
    let weights = &[
        ("Area", "Area"),
        ("Angle", "Angle of the corner"),
        ("AreaAndAngle", "Area and angle"),
    ];
    let ratio = FieldLook::new("ratio", "Weight of the main faces").limits(0.01, 1000.0);
    let closer = FieldLook::new("closer_than", "Same size closer than").at_least(0.0);
    let look = OperationLook::new("mesh.average_normals")
        .field(FieldLook::new("by", "Faces count by").variants(weights))
        .field(ratio.decimals(2))
        .field(closer.decimals(3))
        .field(keeps_sharp());
    look.entry(adjust("Average by area"))
        .entry(adjust("Average by angle").with("by", "Angle"))
}

fn smooth() -> OperationLook {
    let strength = FieldLook::new("strength", "Strength").limits(0.0, 1.0);
    OperationLook::new("mesh.smooth_normals")
        .field(strength.decimals(2))
        .field(FieldLook::new("repeat", "Iterations").limits(1.0, 100.0))
        .entry(entry("Smooth the normals"))
}

/// Those that say how much faces count, and find the faces that do.
fn strengths() -> [OperationLook; 2] {
    let strength = || FieldLook::new("strength", "Strength of the faces").variants(STRENGTHS);
    let set = OperationLook::new("mesh.set_face_strength").field(strength());
    let select = OperationLook::new("mesh.select_by_strength")
        .field(strength())
        .field(FieldLook::new("adds", "Add to the selection"));
    let lines = |look, menu| {
        STRENGTHS
            .iter()
            .fold(look, |look: OperationLook, (value, label)| {
                let line = OperationEntry::new(label, menu).with("strength", *value);
                look.entry(line.leaves(Domain::Face))
            })
    };
    [
        lines(set, &menus::SET_STRENGTH),
        lines(select, &menus::SELECT_STRENGTH),
    ]
}

/// Keeps the direction that light sees on what is selected, to paste it somewhere else. The answer
/// has it, in the world. Nothing changes in the scene.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "mesh.copy_normal")]
pub struct CopyNormal {
    /// What has the mesh, or the last selected object.
    pub object: Option<Entity>,
}

impl Action for CopyNormal {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        MeshToChange::read(ctx, self.object).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let edited = MeshToChange::read(ctx, self.object)?;
        let topology = Topology::new(&edited.mesh);
        let corners = Selection::of(&edited.mesh).corners(&topology);
        if corners.is_empty() {
            return Err(ActionError::new(tr("Select a face or a vertex")));
        }
        let normals = edited.mesh.corner_normals(&topology);
        let corners = corners.into_iter().map(|corner| normals[corner as usize]);
        let normal = corners.sum::<Vec3>().try_normalize();
        let normal = normal.ok_or_else(|| {
            ActionError::new(tr("The normals look in opposite directions: select fewer"))
        })?;
        let place = ctx.world.get::<GlobalTransform>(edited.object);
        let place = place.map_or(Mat3::IDENTITY, |place| place.affine.matrix3.into());
        let normal = (place.inverse().transpose() * normal).normalize_or(normal);
        ctx.session.insert(CopiedNormal(normal));
        ctx.answer = json!({ "normal": normal });
        Ok(())
    }
}
