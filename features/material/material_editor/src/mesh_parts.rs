//! The materials of a mesh that can be edited: its faces choose among them.

use edit_mesh_types::{Domain, EditMesh, ReplaceMesh, names};
use editor_api::PanelContext;
use editor_api::egui::Ui;
use editor_api::ui_kit::{Button, Icon, Property, choice, tr};
use engine_api::ecs::Entity;
use material_editor_types::{ChosenPart, MaterialPart, part_names};
use mesh_tools_types::Selection;

/// The place for a material to work on, among those of the object. Returns its position.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `ctx` - What the editor gives to the panel.
/// * `object` - What has the material.
/// * `parts` - What can have a material.
pub fn choose_part(
    ui: &mut Ui,
    ctx: &mut PanelContext,
    object: Entity,
    parts: &[MaterialPart],
) -> usize {
    let chosen = ctx.session.get_or_default::<ChosenPart>();
    let current = chosen.of(object, parts.len());
    if parts.len() < 2 && parts[current].mesh().is_none() {
        return current;
    }
    let names = part_names(parts);
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let label = tr("Part");
    let field = |ui: &mut Ui| choice(ui, label, Some(names[current]), &names);
    if let Some(index) = Property::new(label).show(ui, field).0 {
        chosen.choose(object, index);
    }
    let Some((path, mesh, index)) = parts[current].mesh() else {
        return current;
    };
    let mut change = None;
    ui.horizontal_wrapped(|ui| {
        if Button::new(tr("Add")).icon(Icon::Add).show(ui).clicked() {
            change = Some(("Add a material to the mesh", add(mesh)));
            chosen.choose(object, parts.len());
        }
        let can_remove = mesh.materials().len() > 1;
        let button = |ui: &mut Ui| Button::new(tr("Remove")).icon(Icon::Remove).show(ui);
        if ui.add_enabled_ui(can_remove, button).inner.clicked() {
            change = Some(("Take a material away from the mesh", remove(mesh, index)));
            chosen.choose(object, current.saturating_sub(1));
        }
        let given = give(mesh, index);
        let button = |ui: &mut Ui| Button::new(tr("Give to the selected faces")).show(ui);
        if ui.add_enabled_ui(given.is_some(), button).inner.clicked() {
            change = given.map(|mesh| ("Give a material to faces", mesh));
        }
    });
    if let Some((label, mesh)) = change {
        ctx.commands.run(tr(label), ReplaceMesh::new(path, mesh));
    }
    ui.add_space(6.0);
    current
}

/// The mesh with one more place for a material. The place for the first one is there before it.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn add(mesh: &EditMesh) -> EditMesh {
    let mut new = mesh.clone();
    let mut materials = mesh.materials().to_vec();
    materials.resize(materials.len().max(1) + 1, String::new());
    new.set_materials(materials);
    new
}

/// The mesh without a place for a material. The faces that had it get the one before.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `index` - The position of the place.
fn remove(mesh: &EditMesh, index: usize) -> EditMesh {
    let mut new = mesh.clone();
    let mut materials = mesh.materials().to_vec();
    materials.remove(index);
    new.set_materials(materials);
    let faces = 0..mesh.count(Domain::Face) as u32;
    let chosen = faces.map(|face| match mesh.face_material(face) {
        chosen if chosen >= index => chosen.saturating_sub(1),
        chosen => chosen,
    });
    let chosen: Vec<_> = chosen.map(|chosen| chosen as i32).collect();
    new.values_mut(Domain::Face, names::MATERIAL)
        .copy_from_slice(&chosen);
    new
}

/// The mesh with a material on its selected faces. `None` if it changes nothing.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `index` - The position of the material.
fn give(mesh: &EditMesh, index: usize) -> Option<EditMesh> {
    let selected = Selection::of(mesh);
    let mut faces = selected.elements(Domain::Face);
    if faces.all(|face| mesh.face_material(face) == index) {
        return None;
    }
    let mut new = mesh.clone();
    let chosen = new.values_mut::<i32>(Domain::Face, names::MATERIAL);
    for face in selected.elements(Domain::Face) {
        chosen[face as usize] = index as i32;
    }
    Some(new)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each face has one of its three materials.
    fn mesh() -> EditMesh {
        let mut mesh = mesh_testing::grid(2);
        mesh.set_materials(["Wood", "Iron", "Glass"].map(str::to_owned).into());
        mesh.values_mut(Domain::Face, names::MATERIAL)
            .copy_from_slice(&[0, 1, 2, 2]);
        mesh
    }

    /// The material of each face.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    fn materials_of_faces(mesh: &EditMesh) -> [&str; 4] {
        [0, 1, 2, 3].map(|face| mesh.materials()[mesh.face_material(face)].as_str())
    }

    #[test]
    fn faces_keep_their_material_when_another_is_removed() {
        let mesh = mesh();
        let found = [0, 1, 2].map(|index| remove(&mesh, index));
        let found = found.each_ref().map(materials_of_faces);
        assert_eq!(found[0], ["Iron", "Iron", "Glass", "Glass"]);
        assert_eq!(found[1], ["Wood", "Wood", "Glass", "Glass"]);
        assert_eq!(found[2], ["Wood", "Iron", "Iron", "Iron"]);
    }

    #[test]
    fn a_second_material_is_added_to_a_mesh_without_any() {
        let mesh = add(&mesh_testing::cube());
        assert_eq!(mesh.materials(), ["", ""]);
        assert_eq!(add(&mesh).materials().len(), 3);
    }

    #[test]
    fn a_material_goes_to_the_selected_faces() {
        let mut mesh = mesh();
        assert!(give(&mesh, 1).is_none(), "nothing is selected");
        Selection::of_faces(&mesh, |face| face == 0).write(&mut mesh);
        let new = give(&mesh, 1).unwrap();
        assert_eq!(materials_of_faces(&new), ["Iron", "Iron", "Glass", "Glass"]);
        assert!(give(&new, 1).is_none(), "they have it already");
    }
}
