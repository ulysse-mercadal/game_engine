use crate::filter::{FilterSculpture, MOST};
use crate::hand::Hand;
use crate::size::BrushSize;
use crate::whole::{know, read};
use edit_mesh_types::EditMesh;
use editor_api::egui::{Key, Pos2, Ui};
use editor_api::ui_kit::{is_pressed_on, tr};
use modeling_types::SculptLook;
use paint_editor_types::{Move, moves};
use sculpt_editor_types::SculptFilterKind;
use sculpt_types::{FilterWay, FilterWork, SculptChange};
use std::sync::Arc;

/// How far the mouse goes on the screen for an amount of 1.
const WIDTH: f32 = 200.0;

/// A filter whose amount follows the mouse.
pub struct Filtering {
    /// What does the same, until now.
    action: FilterSculpture,
    way: FilterWay,
    work: FilterWork,
    /// What it is done to.
    mesh: Arc<EditMesh>,
    /// How much of the filter comes with the motion of the mouse.
    strength: f32,
    start: Pos2,
    /// The last frame when the user could go on.
    frame: u64,
}

/// What the user does with a filter.
///
/// # Arguments
///
/// * `kind` - The filter.
pub fn help(kind: &SculptFilterKind) -> &'static str {
    match kind.way {
        FilterWay::ByPasses => tr("To the right for more"),
        FilterWay::AtOnce => tr("To the right for more, to the left for the opposite"),
    }
}

impl Hand<'_, '_> {
    /// Lets the user drag the mouse to make a filter stronger, and does it when the button goes up. Returns whether the
    /// mouse is for the filter.
    ///
    /// # Arguments
    ///
    /// * `ui` - What has the mouse.
    /// * `kind` - The filter.
    pub fn draw_filter(&mut self, ui: &Ui, kind: &SculptFilterKind) -> bool {
        let was_held = self.sculpting.is_held;
        let mut end = None;
        for step in moves(ui) {
            match step {
                Move::Press(place, modifiers) => {
                    end = None;
                    self.end_filter();
                    if is_pressed_on(ui, self.ctx.view, place) && !modifiers.alt {
                        self.start_filter(ui, kind, place);
                    }
                }
                Move::To(place) => end = Some(place),
                Move::Release(place) => {
                    self.go_on(place);
                    self.end_filter();
                    end = None;
                }
            }
        }
        if let Some(place) = end {
            self.go_on(place);
        }
        let is_down = ui.input(|input| input.pointer.primary_down());
        if !is_down {
            self.end_filter();
        }
        let is_taken = was_held || self.sculpting.is_held;
        self.sculpting.is_held &= is_down;
        if !is_taken {
            self.point(ui);
        }
        is_taken
    }

    /// Gives a filter up if the user presses Escape or the other button, if they hold something else, or if something else
    /// changed the mesh.
    ///
    /// # Arguments
    ///
    /// * `ui` - What has the keyboard.
    pub fn check_filter(&mut self, ui: &Ui) {
        let held = self.settings.held_filter(self.ctx.extensions);
        let Some(filtering) = &mut self.sculpting.filtering else {
            return;
        };
        self.ctx.commands.hold_shortcuts();
        let frame = ui.ctx().cumulative_frame_nr();
        let is_next = std::mem::replace(&mut filtering.frame, frame) + 1 >= frame;
        let is_same_mesh = Arc::ptr_eq(&filtering.mesh, &self.target.mesh);
        let is_same = held.is_some_and(|kind| filtering.action.filter == kind.id);
        let is_given_up =
            ui.input(|input| input.key_pressed(Key::Escape) || input.pointer.secondary_pressed());
        if is_next && is_same_mesh && is_same && !is_given_up {
            return;
        }
        self.sculpting.filtering = None;
        if let Some(clay) = self.sculptor.clay() {
            self.ctx.commands.preview(clay.take_back());
        }
    }

    /// Starts a filter that does nothing yet.
    ///
    /// # Arguments
    ///
    /// * `ui` - What has the mouse.
    /// * `kind` - The filter.
    /// * `place` - Where the button went down.
    fn start_filter(&mut self, ui: &Ui, kind: &SculptFilterKind, place: Pos2) {
        let settings = &self.settings.filter;
        let is_group_only = settings.is_group_only;
        let below = is_group_only.then(|| self.cursor(place, &BrushSize::default()));
        if below.is_some_and(|cursor| cursor.is_none()) {
            return;
        }
        let view = self.view();
        let settings = &self.settings.filter;
        self.sculpting.count = self.sculpting.count.wrapping_add(1);
        let action = FilterSculpture {
            object: Some(self.target.object),
            filter: kind.id.to_owned(),
            amount: 0.0,
            axes: settings.axes,
            axes_of: settings.axes_of,
            view,
            pivot: None,
            only_group_of: below.flatten().map(|cursor| cursor.face),
            seed: self.sculpting.count,
        };
        let strength = settings.strength;
        let mesh = self.target.mesh.clone();
        let Some(clay) = self.sculptor.clay() else {
            return;
        };
        let topology = clay.surface.topology().clone();
        let space = &self.target.space;
        let filter = read(&mesh, &topology, |input| action.held(kind, space, &input));
        self.sculpting.filtering = Some(Filtering {
            action,
            way: kind.way,
            work: FilterWork::new(filter, mesh.clone(), topology),
            mesh,
            strength,
            start: place,
            frame: ui.ctx().cumulative_frame_nr(),
        });
        self.sculpting.is_held = true;
    }

    /// Makes the filter as strong as the mouse says, and shows it.
    ///
    /// # Arguments
    ///
    /// * `place` - Where the mouse is.
    fn go_on(&mut self, place: Pos2) {
        let filtering = self.sculpting.filtering.as_mut();
        let Some((filtering, clay)) = filtering.zip(self.sculptor.clay()) else {
            return;
        };
        let amount = (place.x - filtering.start.x) / WIDTH * filtering.strength;
        let least = match filtering.way {
            FilterWay::ByPasses => 0.0,
            FilterWay::AtOnce => -MOST,
        };
        let amount = amount.clamp(least, MOST);
        if amount == filtering.action.amount {
            return;
        }
        filtering.action.amount = amount;
        let places = filtering.work.go_to(amount).into_iter();
        let places = (0..).zip(places).zip(clay.surface.mesh().positions());
        let moves: Vec<_> = places
            .filter(|((_, new), old)| new != *old)
            .map(|(it, _)| it)
            .collect();
        let changed = SculptChange {
            moved: clay.surface.move_vertices(&moves),
            ..SculptChange::default()
        };
        self.ctx
            .commands
            .preview(clay.moved(changed, SculptLook::Moving));
    }

    /// Keeps what the filter did.
    fn end_filter(&mut self) {
        let Some(filtering) = self.sculpting.filtering.take() else {
            return;
        };
        if let Some([before, after]) = self.sculptor.keep() {
            let action = filtering.action;
            know(
                self.ctx.session,
                &action,
                self.target.object,
                before,
                &after,
            );
            self.ctx.commands.act_late(&action);
        }
        if let Some(clay) = self.sculptor.clay() {
            let look = SculptLook::Mesh(clay.mesh.clone());
            let shown = clay.moved(SculptChange::default(), look);
            self.ctx.commands.preview(shown);
        }
    }
}
