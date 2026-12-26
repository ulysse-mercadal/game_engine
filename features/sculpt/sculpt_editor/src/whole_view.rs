//! What the user does to a whole sculpture while they hold the button of the mouse.

use crate::filter_view::Filtering;
use crate::hand::Hand;
use crate::settings::Held;
use crate::transform_view::Transforming;
use crate::whole::know;
use edit_mesh_types::EditMesh;
use editor_api::Action;
use editor_api::egui::{Key, Pos2, Ui};
use editor_api::ui_kit::is_pressed_on;
use glam::Vec3;
use modeling_types::SculptLook;
use paint_editor_types::{Move, moves};
use sculpt_types::{MeshColors, SculptChange, SculptEdit, SculptSurface};
use std::sync::Arc;

/// A change that follows the mouse until the button goes up.
pub struct Whole {
    pub change: WholeChange,
    /// What is changed.
    mesh: Arc<EditMesh>,
    /// The last frame when the user could go on.
    frame: u64,
}

pub enum WholeChange {
    Filter(Filtering),
    Transform(Transforming),
}

impl Hand<'_, '_> {
    /// Follows the mouse. Returns whether it is for the change.
    ///
    /// # Arguments
    ///
    /// * `ui` - What has the mouse.
    /// * `start` - What the user does if the button goes down somewhere. `None` for nothing.
    pub fn draw_whole(
        &mut self,
        ui: &Ui,
        start: impl Fn(&mut Self, Pos2) -> Option<WholeChange>,
    ) -> bool {
        let was_held = self.sculpting.is_held;
        let mut end = None;
        for step in moves(ui) {
            match step {
                Move::Press(place, modifiers) => {
                    end = None;
                    self.end_whole();
                    if is_pressed_on(ui, self.ctx.view, place) && !modifiers.alt {
                        let change = start(self, place);
                        self.start_whole(ui, change);
                    }
                }
                Move::To(place) => end = Some(place),
                Move::Release(place) => {
                    self.go_on(ui, place);
                    self.end_whole();
                    end = None;
                }
            }
        }
        if let Some(place) = end {
            self.go_on(ui, place);
        }
        let is_down = ui.input(|input| input.pointer.primary_down());
        if !is_down {
            self.end_whole();
        }
        let is_taken = was_held || self.sculpting.is_held;
        self.sculpting.is_held &= is_down;
        is_taken
    }

    /// Starts a change, unless the last one is not in the scene yet.
    ///
    /// # Arguments
    ///
    /// * `ui` - Knows the frame.
    /// * `change` - The change. `None` for nothing.
    fn start_whole(&mut self, ui: &Ui, change: Option<WholeChange>) {
        let mesh = self.target.mesh.clone();
        let clay = self.sculptor.clay();
        let is_new = clay.is_some_and(|clay| Arc::ptr_eq(&clay.mesh, &mesh));
        let change = change.filter(|_| is_new);
        self.sculpting.whole = change.map(|change| Whole {
            change,
            mesh,
            frame: ui.ctx().cumulative_frame_nr(),
        });
        self.sculpting.is_held = self.sculpting.whole.is_some();
    }

    /// Gives a change up if the user presses Escape or the other button, if they hold something else, or if something else
    /// changed the mesh.
    ///
    /// # Arguments
    ///
    /// * `ui` - What has the keyboard.
    pub fn check_whole(&mut self, ui: &Ui) {
        let filter = self.settings.held_filter(self.ctx.extensions);
        let Some(whole) = &mut self.sculpting.whole else {
            return;
        };
        self.ctx.commands.hold_shortcuts();
        let frame = ui.ctx().cumulative_frame_nr();
        let is_next = std::mem::replace(&mut whole.frame, frame) + 1 >= frame;
        let is_same_mesh = Arc::ptr_eq(&whole.mesh, &self.target.mesh);
        let is_same = match &whole.change {
            WholeChange::Filter(filtering) => filter.is_some_and(|kind| filtering.is_of(&kind)),
            WholeChange::Transform(it) => self.settings.held == Held::Transform(it.tool),
        };
        let is_given_up =
            ui.input(|input| input.key_pressed(Key::Escape) || input.pointer.secondary_pressed());
        if is_next && is_same_mesh && is_same && !is_given_up {
            return;
        }
        self.sculpting.whole = None;
        if let Some(clay) = self.sculptor.clay() {
            self.ctx.commands.preview(clay.take_back());
        }
    }

    /// Makes the change what the mouse says, and shows it.
    ///
    /// # Arguments
    ///
    /// * `ui` - Has the keys that are held.
    /// * `place` - Where the mouse is.
    fn go_on(&mut self, ui: &Ui, place: Pos2) {
        let Some(mut whole) = self.sculpting.whole.take() else {
            return;
        };
        let shown = match &mut whole.change {
            WholeChange::Filter(filtering) => filtering.go_to(place),
            WholeChange::Transform(it) => self.transform_to(ui, it, place).map(SculptEdit::Places),
        };
        self.sculpting.whole = Some(whole);
        if let Some(shown) = shown {
            self.lay(&shown);
        }
    }

    /// Shows the surface with its vertices somewhere else, or with other colors.
    ///
    /// # Arguments
    ///
    /// * `edit` - Where they are, or their colors.
    fn lay(&mut self, edit: &SculptEdit) {
        let Some(clay) = self.sculptor.clay() else {
            return;
        };
        let changed = match edit {
            SculptEdit::Places(places) => move_to(&mut clay.surface, places),
            SculptEdit::Colors(MeshColors { domain, values }) => SculptChange {
                colored: clay.surface.take_colors(*domain, Some(values)),
                ..SculptChange::default()
            },
            _ => return,
        };
        self.ctx
            .commands
            .preview(clay.moved(changed, SculptLook::Moving));
    }

    /// Keeps what the user did.
    fn end_whole(&mut self) {
        let Some(whole) = self.sculpting.whole.take() else {
            return;
        };
        match whole.change {
            WholeChange::Filter(filtering) => _ = self.act(&filtering.action),
            WholeChange::Transform(it) => {
                if self.act(&it.action) {
                    self.take_pivot_along(&it);
                }
            }
        }
        if let Some(clay) = self.sculptor.clay() {
            let look = SculptLook::Mesh(clay.mesh.clone());
            let shown = clay.moved(SculptChange::default(), look);
            self.ctx.commands.preview(shown);
        }
    }

    /// Makes what is shown a change of the scene. Returns whether it is one.
    ///
    /// # Arguments
    ///
    /// * `action` - What does the same.
    fn act<A: Action + Clone + Sync>(&mut self, action: &A) -> bool {
        let Some([before, after]) = self.sculptor.keep() else {
            return false;
        };
        let object = self.target.object;
        know(self.ctx.session, action, object, before, &after);
        self.ctx.commands.act_late(action);
        true
    }
}

/// Moves all the vertices of a surface.
///
/// # Arguments
///
/// * `surface` - The surface.
/// * `places` - Where they go.
fn move_to(surface: &mut SculptSurface, places: &[Vec3]) -> SculptChange {
    let moves = (0..).zip(places).zip(surface.mesh().positions());
    let moves = moves.filter(|((_, new), old)| new != old);
    let moves: Vec<_> = moves.map(|((vertex, new), _)| (vertex, *new)).collect();
    SculptChange {
        moved: surface.move_vertices(&moves),
        ..SculptChange::default()
    }
}
