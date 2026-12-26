use crate::texture::View;
use edit_mesh_types::EditMesh;
use editor_api::egui::{Response, Ui};
use editor_api::ui_kit::is_pressed_on;
use paint_editor_types::{Move, pen_moves};
use std::sync::Arc;

/// Something that the mouse or the pen did.
#[derive(Clone, Copy, Debug)]
pub struct Step {
    pub go: Move,
    /// How hard the user pushes the pen, from 0 to 1. `None` as long as they do not tell.
    pub pressure: Option<f32>,
    /// Whether it is not on something over the view.
    pub is_ours: bool,
}

/// What the user did since the last frame.
///
/// # Arguments
///
/// * `ui` - What has the mouse.
/// * `view` - What they work on.
pub fn steps(ui: &Ui, view: &Response) -> Vec<Step> {
    let moves = pen_moves(ui).into_iter();
    let steps = moves.map(|(go, pressure)| Step {
        go,
        pressure,
        is_ours: match go {
            Move::Press(place, _) => is_pressed_on(ui, view, place),
            Move::To(_) | Move::Release(_) => true,
        },
    });
    steps.collect()
}

/// What the user did while the surface was not ready, to do it once it is.
#[derive(Default)]
pub struct LateSteps {
    steps: Vec<Step>,
    when: Option<LateWhen>,
}

/// What must not change for late steps to still mean the same.
#[derive(Clone, Debug)]
pub struct LateWhen {
    /// How the user sees the world.
    pub view: View,
    /// Id of the brush.
    pub brush: String,
    /// What the last stroke made.
    pub mesh: Arc<EditMesh>,
}

impl PartialEq for LateWhen {
    fn eq(&self, other: &Self) -> bool {
        self.view == other.view && self.brush == other.brush && Arc::ptr_eq(&self.mesh, &other.mesh)
    }
}

impl LateSteps {
    /// Keeps what the user did since the last frame.
    ///
    /// # Arguments
    ///
    /// * `steps` - What they did.
    /// * `when` - What they did it with.
    pub fn add(&mut self, steps: Vec<Step>, when: LateWhen) {
        if self.when.as_ref() != Some(&when) {
            self.steps.clear();
        }
        self.when = Some(when);
        self.steps.extend(steps);
    }

    /// What there is to do, without what does not mean the same anymore.
    ///
    /// # Arguments
    ///
    /// * `when` - What the user does it with.
    pub fn take(&mut self, when: &LateWhen) -> Vec<Step> {
        let late = std::mem::take(self);
        match late.when.as_ref() == Some(when) {
            true => late.steps,
            false => Vec::new(),
        }
    }

    /// Whether the last thing that the user did was to push the button on the view, or to move with it.
    pub fn is_held(&self) -> bool {
        let mut steps = self.steps.iter().rev();
        let last = steps.find(|step| !matches!(step.go, Move::To(_)));
        last.is_some_and(|step| step.is_ours && matches!(step.go, Move::Press(..)))
    }
}
