//! Shows what the user can look for in a mesh.

use editor_api::ui_kit::{Language, tr};
use editor_api::{EditorPlugin, EditorRegistrar, FieldLook, WorldView, export_editor_plugin};
use engine_api::Manifest;
use engine_api::ecs::Value;
use modeling_editor_types::{CheckLook, CheckLooks, group_names};

#[derive(Default)]
struct MeshChecksEditor;

export_editor_plugin!(MeshChecksEditor);

impl EditorPlugin for MeshChecksEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("mesh_checks_editor", env!("CARGO_PKG_VERSION")).depends_on("mesh_checks")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        for look in looks() {
            registrar.provide::<CheckLooks>(Box::new(look));
        }
    }
}

fn looks() -> [CheckLook; 7] {
    let axes = &[("X", "X"), ("Y", "Y"), ("Z", "Z")];
    let up = FieldLook::new("up", "Up axis").variants(axes);
    let angle = |lowest: f64, highest: f64| {
        let angle = FieldLook::new("angle", "Angle").unit("°").decimals(0);
        angle.limits(lowest, highest)
    };
    let thickness = FieldLook::new("thickness", "Thickness").unit("m");
    [
        CheckLook::new("check.overhangs", "Overhangs", 0)
            .help("Faces that look down, which a 3D printer cannot make without a support.")
            .field(angle(1.0, 90.0))
            .field(up),
        CheckLook::new("check.thin_walls", "Thin walls", 10)
            .help("Faces with less matter than this behind them.")
            .field(thickness.decimals(4).limits(0.0001, 1000.0)),
        CheckLook::new("check.crossings", "Crossings", 20)
            .help("Faces that go through others of the same mesh."),
        CheckLook::new("check.bent_faces", "Bent faces", 30)
            .help("Faces that are not flat: they change with the way to cut them in triangles.")
            .field(angle(0.0, 89.0)),
        CheckLook::new("check.sharp_edges", "Tight folds", 40)
            .help("Edges where the surface turns more than this.")
            .field(angle(1.0, 179.0)),
        CheckLook::new("check.inward_faces", "Faces turned inside", 50)
            .help("Faces that cannot be seen from outside. Shift+N turns them over."),
        CheckLook::new("check.group_weights", "Weights of a group", 60)
            .help("Blue for the vertices that are not in the group, red for those that are fully in it.")
            .field(FieldLook::new("group", "Group").choices(groups)),
    ]
}

/// The groups of vertices. Nothing is for the first one of the mesh.
///
/// # Arguments
///
/// * `world` - The scene.
fn groups(world: WorldView, _: &Value) -> Vec<(String, String)> {
    let first = (String::new(), tr("First group").to_owned());
    let names = group_names(world).into_iter();
    let names = names.map(|name| (name.clone(), name));
    [first].into_iter().chain(names).collect()
}
