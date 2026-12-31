use crate::hand::Hand;
use crate::transform::TransformSculpture;
use crate::whole::read;
use crate::whole_view::WholeChange;
use editor_api::egui::{Pos2, Ui};
use editor_api::ui_kit::Icon;
use gizmo_editor_types::{Drawn, Gizmo, GizmoKind, Grip, all_handles, handles, under};
use glam::{Affine3A, Vec3};
use scene_editor_types::{ObjectChange, ToolSettings};
use sculpt_types::SculptTransform;

/// Which handles the user has on what is free of the sculpture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransformTool {
    Move,
    Turn,
    Scale,
    /// All of them at once.
    All,
}

/// Something that the user moves, turns or resizes.
pub struct Transforming {
    pub tool: TransformTool,
    /// What does the same, until now.
    pub action: TransformSculpture,
    transform: SculptTransform,
    /// How much each vertex can move, from 0 to 1.
    free: Vec<f32>,
    grip: Grip,
    /// Where the pivot was, in the space of the mesh.
    pivot: Vec3,
}

impl TransformTool {
    pub const ALL: [Self; 4] = [Self::Move, Self::Turn, Self::Scale, Self::All];

    /// The name of the tool.
    pub fn label(self) -> &'static str {
        match self {
            Self::Move => "Move",
            Self::Turn => "Rotate",
            Self::Scale => "Resize",
            Self::All => "All in one",
        }
    }

    /// The icon of the tool.
    pub fn icon(self) -> Icon {
        match self {
            Self::Move => Icon::Move,
            Self::Turn => Icon::Rotate,
            Self::Scale => Icon::Scale,
            Self::All => Icon::Transform,
        }
    }
}

impl Hand<'_, '_> {
    /// Shows the handles, and lets the user drag them. Returns whether the mouse is for them.
    ///
    /// # Arguments
    ///
    /// * `ui` - What has the mouse.
    /// * `tool` - What the user holds.
    pub fn draw_transform(&mut self, ui: &Ui, tool: TransformTool) -> bool {
        let is_taken = self.draw_whole(ui, |hand, place| hand.start_transform(tool, place));
        let Some((_, handles)) = self.transform_handles(tool) else {
            return is_taken;
        };
        let is_free = ui.input(|input| !input.pointer.any_down());
        let hovered = self.ctx.view.hover_pos().filter(|_| is_free || is_taken);
        let hovered = hovered.and_then(|place| under(&handles, place));
        let lit = match self.grip() {
            Some(grip) => Some((grip.kind, grip.handle)),
            None => hovered.map(|handle| (handle.kind, handle.handle)),
        };
        let painter = ui.painter_at(self.ctx.view.rect);
        for drawn in &handles {
            drawn.paint(&painter, lit == Some((drawn.kind, drawn.handle)));
        }
        if !is_taken {
            self.point(ui, true);
        }
        is_taken || lit.is_some()
    }

    /// The handle that the user holds, where it is now.
    fn grip(&self) -> Option<Grip> {
        match &self.sculpting.whole.as_ref()?.change {
            WholeChange::Transform(it) => Some(it.grip),
            WholeChange::Filter(_) | WholeChange::Spread(_) => None,
        }
    }

    /// The handles on the pivot. `None` behind the eye.
    ///
    /// # Arguments
    ///
    /// * `tool` - What the user holds.
    fn transform_handles(&mut self, tool: TransformTool) -> Option<(Gizmo, Vec<Drawn>)> {
        let moving = self.sculpting.whole.as_ref().map(|whole| &whole.change);
        let pivot = match moving {
            Some(WholeChange::Transform(it)) => it.transform.change.transform_point3(it.pivot),
            _ => self.pivot(),
        };
        let space = &self.target.space;
        let center = space.to_world.transform_point3(pivot);
        let axes = self.settings.transform_axes.in_world(space, &self.view());
        let projection = self.ctx.projection;
        let gizmo = Gizmo::new(center, axes, projection)?;
        let handles = match tool {
            TransformTool::Move => handles(GizmoKind::Move, &gizmo, projection),
            TransformTool::Turn => handles(GizmoKind::Turn, &gizmo, projection),
            TransformTool::Scale => handles(GizmoKind::Scale, &gizmo, projection),
            TransformTool::All => all_handles(&gizmo, projection),
        };
        Some((gizmo, handles))
    }

    /// Takes the handle at a place. `None` if there is none.
    ///
    /// # Arguments
    ///
    /// * `tool` - What the user holds.
    /// * `place` - Where the button went down.
    fn start_transform(&mut self, tool: TransformTool, place: Pos2) -> Option<WholeChange> {
        let (gizmo, handles) = self.transform_handles(tool)?;
        let grip = Grip::new(under(&handles, place)?, gizmo, place, self.ctx.projection);
        let pivot = self.pivot();
        let topology = self.sculptor.clay()?.surface.topology().clone();
        let action = TransformSculpture {
            object: Some(self.target.object),
            view: self.view(),
            pivot: Some(gizmo.center),
            mirror: self.settings.symmetry.mirror,
            ..TransformSculpture::default()
        };
        Some(WholeChange::Transform(Box::new(Transforming {
            tool,
            transform: SculptTransform {
                change: Affine3A::IDENTITY,
                pivot,
                mirror: action.mirror,
            },
            action,
            free: read(&self.target.mesh, &topology, |input| input.free(None)),
            grip,
            pivot,
        })))
    }

    /// Where each vertex is once the mouse is somewhere. `None` where the mouse shows no point, or if nothing changes.
    ///
    /// # Arguments
    ///
    /// * `ui` - Has the keys that are held: Ctrl goes step by step.
    /// * `moving` - What the user does.
    /// * `place` - Where the mouse is.
    pub fn transform_to(
        &mut self,
        ui: &Ui,
        moving: &mut Transforming,
        place: Pos2,
    ) -> Option<Vec<Vec3>> {
        let steps = self.ctx.session.get_or_default::<ToolSettings>().snap;
        let is_step_by_step = ui.input(|input| input.modifiers.command);
        let steps = is_step_by_step.then_some(steps);
        let change = moving.grip.change(place, self.ctx.projection, steps)?;
        let action = &mut moving.action;
        match change {
            ObjectChange::Move(offset) => action.offset = offset,
            ObjectChange::Turn { axis, angle, .. } => {
                action.axis = axis;
                action.angle = angle.to_degrees();
            }
            ObjectChange::Scale(factors) => {
                action.axes_of = self.settings.transform_axes;
                action.factors = factors;
            }
        }
        let transform = action.held(&self.target.space, moving.pivot);
        if std::mem::replace(&mut moving.transform, transform) == transform {
            return None;
        }
        let places = self.target.mesh.positions();
        Some(moving.transform.places(places, &moving.free))
    }

    /// Lets the pivot that the user placed follow what they did, once the surface is the new mesh.
    ///
    /// # Arguments
    ///
    /// * `moved` - What they did.
    pub fn take_pivot_along(&mut self, moved: &Transforming) {
        let placed = self.settings.pivot.placed.as_mut();
        let placed = placed.filter(|placed| placed.object == self.target.object);
        if let Some((placed, clay)) = placed.zip(self.sculptor.clay()) {
            placed.go_along([&self.target.mesh, clay.mesh()], moved.transform.change);
        }
    }
}
