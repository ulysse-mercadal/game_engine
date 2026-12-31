use crate::cloth_panel;
use crate::colors::{cover, of_screen};
use crate::filter::{FilterSculpture, MOST, goals};
use crate::filter_settings::Filtered;
use crate::hand::Hand;
use crate::size::BrushSize;
use crate::whole::read;
use crate::whole_view::WholeChange;
use editor_api::egui::{Pos2, Ui};
use editor_api::ui_kit::tr;
use sculpt_editor_types::SculptFilterKind;
use sculpt_types::{FilterWork, SculptEdit, SculptFilter};

/// How far the mouse goes on the screen for an amount of 1.
const WIDTH: f32 = 200.0;

/// A filter whose amount follows the mouse.
pub struct Filtering {
    /// What does the same, until now.
    pub action: FilterSculpture,
    /// The smallest amount.
    least: f32,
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
    match kind.goes_both_ways() {
        true => tr("To the right for more, to the left for the opposite"),
        false => tr("To the right for more"),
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

    /// Makes the filter as strong as the mouse says. Returns what the surface becomes, or `None` if nothing changes.
    ///
    /// # Arguments
    ///
    /// * `place` - Where the mouse is.
    pub fn go_to(&mut self, place: Pos2) -> Option<SculptEdit> {
        let amount = (place.x - self.start.x) / WIDTH * self.strength;
        let amount = amount.clamp(self.least, MOST);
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
            self.point(ui, true);
            let pointer = self.ctx.view.hover_pos();
            if let Some(pointer) = pointer.filter(|_| kind.changes_colors()) {
                self.color_keys(ui, pointer);
            }
        }
        is_taken
    }

    /// Starts a filter that does nothing yet. `None` if it needs something that is not there.
    ///
    /// # Arguments
    ///
    /// * `kind` - The filter.
    /// * `place` - Where the button went down.
    fn start_filter(&mut self, kind: &SculptFilterKind, place: Pos2) -> Option<WholeChange> {
        let filtered = Filtered::of(kind);
        let only_group_of = match self.settings.filter(filtered).is_group_only {
            true => Some(self.cursor(place, &BrushSize::default())?.face),
            false => None,
        };
        let space = &self.target.space;
        let pivot = kind.uses_pivot.then(|| self.pivot());
        let pivot = pivot.map(|pivot| space.to_world.transform_point3(pivot));
        let view = self.view();
        self.sculpting.count = self.sculpting.count.wrapping_add(1);
        let settings = self.settings.filter(filtered);
        let color = of_screen(self.settings.colors[0]);
        let action = FilterSculpture {
            object: Some(self.target.object),
            filter: kind.id.to_owned(),
            amount: 0.0,
            color: kind.changes_colors().then_some(color),
            cloth: (filtered == Filtered::Cloth).then_some(settings.cloth),
            axes: settings.axes,
            axes_of: settings.axes_of,
            view,
            pivot,
            only_group_of,
            seed: self.sculpting.count,
        };
        let mesh = &self.target.mesh;
        let topology = self.sculptor.clay()?.surface.topology().clone();
        let color = cover(action.color, self.ctx.session);
        let cloth = cloth_panel::chosen(action.cloth, self.ctx.session);
        let Ok(goals) = goals(kind, &self.target.sculpture) else {
            self.ctx.commands.act(&action);
            return None;
        };
        let filter = read(mesh, &topology, |input| SculptFilter {
            goals,
            ..action.held(kind, space, color, cloth, &input)
        });
        Some(WholeChange::Filter(Box::new(Filtering {
            action,
            least: if kind.goes_both_ways() { -MOST } else { 0.0 },
            work: FilterWork::new(filter, mesh.clone(), topology),
            strength: settings.strength,
            start: place,
        })))
    }
}
