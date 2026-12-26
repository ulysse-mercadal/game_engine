use crate::hand::Hand;
use crate::size::BrushSize;
use crate::whole::read;
use edit_mesh_types::EditMesh;
use editor_api::egui::{PointerButton, Ui};
use editor_api::ui_kit::{Property, choice, is_pressed_on, tr};
use engine_api::Extensions;
use engine_api::ecs::Entity;
use glam::Vec3;
use sculpt_editor_types::{SculptPivotKind, sculpt_pivots};
use sculpt_types::PivotInput;
use std::sync::Arc;

/// What the user turns and resizes a sculpture around.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PivotSettings {
    /// Id of a place that follows the sculpture. Empty for the first one.
    kind: String,
    /// The place that the user pressed on, instead.
    pub placed: Option<Placed>,
}

/// A place of an object.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub object: Entity,
    /// In the space of its mesh.
    pub place: Vec3,
}

/// A pivot that was computed, for a mesh that did not change since.
pub struct KnownPivot {
    mesh: Arc<EditMesh>,
    kind: &'static str,
    mirror: [bool; 3],
    place: Vec3,
}

impl PivotSettings {
    /// The current place that follows the sculpture. `None` while no plugin has one.
    ///
    /// # Arguments
    ///
    /// * `extensions` - What the plugins provide.
    fn kind(&self, extensions: &Extensions) -> Option<SculptPivotKind> {
        let all = sculpt_pivots(extensions);
        let chosen = all.iter().find(|kind| kind.id == self.kind);
        chosen.or(all.first()).copied()
    }

    /// Lets the user choose where the pivot is.
    ///
    /// # Arguments
    ///
    /// * `ui` - What draws it.
    /// * `extensions` - What the plugins provide.
    /// * `object` - The object that they sculpt.
    pub fn field(&mut self, ui: &mut Ui, extensions: &Extensions, object: Option<Entity>) {
        let all = sculpt_pivots(extensions);
        let names: Vec<_> = all.iter().map(|kind| tr(kind.label)).collect();
        let placed = self.placed.filter(|placed| Some(placed.object) == object);
        let current = match placed {
            Some(_) => Some(tr("Placed by hand")),
            None => self.kind(extensions).map(|kind| tr(kind.label)),
        };
        let label = tr("Pivot");
        let field = |ui: &mut Ui| choice(ui, label, current, &names);
        if let Some(chosen) = Property::new(label).show(ui, field).0 {
            self.kind = all[chosen].id.to_owned();
            self.placed = None;
        }
    }
}

impl Hand<'_, '_> {
    /// Where the pivot is, in the space of the mesh. The origin if there is none.
    pub fn pivot(&mut self) -> Vec3 {
        let settings = &self.settings.pivot;
        let object = self.target.object;
        if let Some(placed) = settings.placed.filter(|placed| placed.object == object) {
            return placed.place;
        }
        let Some(kind) = settings.kind(self.ctx.extensions) else {
            return Vec3::ZERO;
        };
        let mesh = &self.target.mesh;
        let known = self.sculpting.pivot.as_ref();
        let mirror = self.settings.symmetry.mirror;
        let is_same = |it: &&KnownPivot| it.kind == kind.id && it.mirror == mirror;
        let known = known.filter(is_same);
        let known = known.filter(|it| Arc::ptr_eq(&it.mesh, mesh));
        if let Some(known) = known {
            return known.place;
        }
        let Some(clay) = self.sculptor.clay() else {
            return Vec3::ZERO;
        };
        let topology = clay.surface.topology();
        let place = read(mesh, topology, |input| {
            (kind.place)(&PivotInput::new(&input, mirror))
        });
        let place = place.unwrap_or_default();
        self.sculpting.pivot = Some(KnownPivot {
            mesh: mesh.clone(),
            kind: kind.id,
            mirror,
            place,
        });
        place
    }

    /// Puts the pivot on the surface below the mouse, as long as the user holds its right button with Shift. Returns
    /// whether they do.
    ///
    /// # Arguments
    ///
    /// * `ui` - What has the mouse.
    /// * `is_ready` - Whether the surface can be found.
    pub fn place_pivot(&mut self, ui: &Ui, is_ready: bool) -> bool {
        let pressed = ui.input(|input| {
            let is_pressed = input.pointer.button_pressed(PointerButton::Secondary);
            let is_meant = is_pressed && input.modifiers.shift_only();
            input.pointer.interact_pos().filter(|_| is_meant)
        });
        let is_new = pressed.is_some_and(|place| is_pressed_on(ui, self.ctx.view, place));
        let is_down = ui.input(|input| input.pointer.button_down(PointerButton::Secondary));
        let is_placing = is_ready
            && self.settings.may_use_pivot()
            && self.sculpting.whole.is_none()
            && (is_new || self.sculpting.is_placing);
        self.sculpting.is_placing = is_placing && is_down;
        let pointer = ui.input(|input| input.pointer.latest_pos());
        let Some(pointer) = pointer.filter(|_| is_placing) else {
            return false;
        };
        if let Some(cursor) = self.cursor(pointer, &BrushSize::default()) {
            self.settings.pivot.placed = Some(Placed {
                object: self.target.object,
                place: self.target.space.to_mesh.transform_point3(cursor.center),
            });
        }
        true
    }
}
