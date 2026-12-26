use crate::filter::{FilterSculpture, MOST};
use crate::hand::Hand;
use crate::size::BrushSize;
use crate::whole::read;
use crate::whole_view::WholeChange;
use editor_api::egui::{Pos2, Ui};
use editor_api::ui_kit::tr;
use glam::Vec3;
use sculpt_editor_types::SculptFilterKind;
use sculpt_types::{FilterWay, FilterWork};

/// How far the mouse goes on the screen for an amount of 1.
const WIDTH: f32 = 200.0;

/// A filter whose amount follows the mouse.
pub struct Filtering {
    /// What does the same, until now.
    pub action: FilterSculpture,
    way: FilterWay,
    work: FilterWork,
    /// How much of the filter comes with the motion of the mouse.
    strength: f32,
    start: Pos2,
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

impl Filtering {
    /// Whether it is what the user holds.
    ///
    /// # Arguments
    ///
    /// * `kind` - The filter that they hold.
    pub fn is_of(&self, kind: &SculptFilterKind) -> bool {
        self.action.filter == kind.id
    }

    /// Makes the filter as strong as the mouse says. Returns where each vertex is then, or `None` if nothing changes.
    ///
    /// # Arguments
    ///
    /// * `place` - Where the mouse is.
    pub fn go_to(&mut self, place: Pos2) -> Option<Vec<Vec3>> {
        let amount = (place.x - self.start.x) / WIDTH * self.strength;
        let least = match self.way {
            FilterWay::ByPasses => 0.0,
            FilterWay::AtOnce => -MOST,
        };
        let amount = amount.clamp(least, MOST);
        if amount == self.action.amount {
            return None;
        }
        self.action.amount = amount;
        Some(self.work.go_to(amount))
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
        let is_taken = self.draw_whole(ui, |hand, place| hand.start_filter(kind, place));
        if !is_taken {
            self.point(ui);
        }
        is_taken
    }

    /// Starts a filter that does nothing yet. `None` if it needs a group and there is no face.
    ///
    /// # Arguments
    ///
    /// * `kind` - The filter.
    /// * `place` - Where the button went down.
    fn start_filter(&mut self, kind: &SculptFilterKind, place: Pos2) -> Option<WholeChange> {
        let only_group_of = match self.settings.filter.is_group_only {
            true => Some(self.cursor(place, &BrushSize::default())?.face),
            false => None,
        };
        let space = &self.target.space;
        let pivot = kind.uses_pivot.then(|| self.pivot());
        let pivot = pivot.map(|pivot| space.to_world.transform_point3(pivot));
        let view = self.view();
        self.sculpting.count = self.sculpting.count.wrapping_add(1);
        let settings = &self.settings.filter;
        let action = FilterSculpture {
            object: Some(self.target.object),
            filter: kind.id.to_owned(),
            amount: 0.0,
            axes: settings.axes,
            axes_of: settings.axes_of,
            view,
            pivot,
            only_group_of,
            seed: self.sculpting.count,
        };
        let mesh = &self.target.mesh;
        let topology = self.sculptor.clay()?.surface.topology().clone();
        let filter = read(mesh, &topology, |input| action.held(kind, space, &input));
        Some(WholeChange::Filter(Filtering {
            action,
            way: kind.way,
            work: FilterWork::new(filter, mesh.clone(), topology),
            strength: settings.strength,
            start: place,
        }))
    }
}
