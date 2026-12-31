use crate::brush_panel::switch;
use crate::hand::{Hand, starts};
use crate::size::BrushSize;
use crate::spread::{SpreadSculpture, can_start, in_mesh};
use crate::whole::read;
use crate::whole_view::WholeChange;
use editor_api::egui::{Pos2, Ui};
use editor_api::ui_kit::{Property, choice, tr};
use engine_api::Extensions;
use sculpt_editor_types::{SculptSpread, sculpt_spreads};
use sculpt_types::{SculptEdit, Spread, SpreadMade};

/// Goes a little farther, for the face under the mouse to be taken whatever the size of the object is.
const ROUNDED: f32 = 1.0 + 1e-5;

/// What the user chose for what grows from a place.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpreadSettings {
    /// Id of the current one. Empty for the first one.
    spread: String,
    is_inverted: bool,
    keeps_mask: bool,
}

/// Something that goes as far as the mouse.
pub struct Spreading {
    /// What does the same, until now.
    pub action: SpreadSculpture,
    kind: SculptSpread,
    spread: Spread,
    /// How many meters a reach of 1 in the mesh is, or 1 if it is not a length.
    meters: f32,
}

impl SpreadSettings {
    /// The current one, or `None` while no plugin has one.
    ///
    /// # Arguments
    ///
    /// * `extensions` - What the plugins provide.
    pub fn kind(&self, extensions: &Extensions) -> Option<SculptSpread> {
        let all = sculpt_spreads(extensions);
        let chosen = all.iter().find(|spread| spread.id == self.spread);
        chosen.or(all.first()).copied()
    }

    /// Lets the user choose what grows, and how.
    ///
    /// # Arguments
    ///
    /// * `ui` - What draws it.
    /// * `extensions` - What the plugins provide.
    /// * `kind` - The current one.
    pub fn fields(&mut self, ui: &mut Ui, extensions: &Extensions, kind: &SculptSpread) {
        let all = sculpt_spreads(extensions);
        let names: Vec<_> = all.iter().map(|spread| tr(spread.label)).collect();
        let label = tr("Effect");
        let field = |ui: &mut Ui| choice(ui, label, Some(tr(kind.label)), &names);
        if let Some(chosen) = Property::new(label).show(ui, field).0 {
            self.spread = all[chosen].id.to_owned();
        }
        self.is_inverted ^= switch(ui, tr("The opposite"), self.is_inverted);
        if kind.made == SpreadMade::Mask {
            self.keeps_mask ^= switch(ui, tr("Keep the mask"), self.keeps_mask);
        }
    }
}

impl Hand<'_, '_> {
    /// Lets the user drag the mouse from a place of the surface to as far as they want. Returns whether the mouse is for
    /// that.
    ///
    /// # Arguments
    ///
    /// * `ui` - What has the mouse.
    /// * `kind` - What grows.
    pub fn draw_spread(&mut self, ui: &Ui, kind: &SculptSpread) -> bool {
        let is_taken = self.draw_whole(ui, |hand, place| hand.start_spread(kind, place));
        if !is_taken {
            self.point(ui, true);
        }
        is_taken
    }

    /// Starts to follow the mouse if the shortcut of something that grows was just pressed.
    ///
    /// # Arguments
    ///
    /// * `ui` - What has the keyboard.
    /// * `place` - Where the mouse is.
    pub fn run_spreads(&mut self, ui: &Ui, place: Pos2) {
        let all = sculpt_spreads(self.ctx.extensions).into_iter();
        let mut asked = all.filter(|spread| spread.shortcut.is_some_and(|it| starts(ui, it)));
        if let Some(kind) = asked.next() {
            let change = self.start_spread(&kind, place);
            self.start_free(ui, change);
        }
    }

    /// Starts from a place of the screen. `None` if there is no surface there, or if the face has no group to make larger,
    /// which the user is told.
    ///
    /// # Arguments
    ///
    /// * `kind` - What grows.
    /// * `place` - The place.
    fn start_spread(&mut self, kind: &SculptSpread, place: Pos2) -> Option<WholeChange> {
        let face = self.cursor(place, &BrushSize::default())?.face;
        let settings = &self.settings.spread;
        let action = SpreadSculpture {
            object: Some(self.target.object),
            spread: kind.id.to_owned(),
            face,
            reach: 0.0,
            mirror: match kind.made {
                SpreadMade::SameGroup => [false; 3],
                SpreadMade::Mask | SpreadMade::NewGroup => self.settings.symmetry.mirror,
            },
            is_inverted: settings.is_inverted,
            keeps_mask: settings.keeps_mask && kind.made == SpreadMade::Mask,
        };
        let mesh = &self.target.mesh;
        if !can_start(kind, mesh, face) {
            self.ctx.commands.act(&action);
            return None;
        }
        let topology = self.sculptor.clay()?.surface.topology().clone();
        Some(WholeChange::Spread(Box::new(Spreading {
            spread: read(mesh, &topology, |input| action.held(kind, &input)),
            meters: match kind.is_length {
                true => self.target.space.length(1.0).recip(),
                false => 1.0,
            },
            kind: *kind,
            action,
        })))
    }

    /// Goes as far as a place of the screen. Returns what the surface becomes, or `None` beside it.
    ///
    /// # Arguments
    ///
    /// * `spreading` - What grows.
    /// * `place` - The place.
    pub fn spread_to(&mut self, spreading: &mut Spreading, place: Pos2) -> Option<SculptEdit> {
        let face = self.cursor(place, &BrushSize::default())?.face;
        let mesh = &self.target.mesh;
        let reach = spreading.spread.reach_of(mesh, face);
        if !reach.is_finite() {
            return None;
        }
        spreading.action.reach = reach * spreading.meters * ROUNDED;
        let reach = in_mesh(&spreading.kind, &self.target.space, spreading.action.reach);
        Some(spreading.spread.edit(mesh, reach))
    }
}
