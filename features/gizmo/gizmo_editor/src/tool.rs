use crate::change::{Before, Change};
use crate::drag::Drag;
use crate::gizmo::{Gizmo, Handle};
use crate::shapes::{Drawn, handles, under};
use editor_api::egui::{Id, Key, PointerButton, Pos2, Ui};
use editor_api::ui_kit::Icon;
use engine_api::{Batch, SetComponent};
use scene_editor_types::{ToolContext, ToolSettings, ViewTool};
use scene_types::{GlobalTransform, Transform};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Move,
    Turn,
    Scale,
}

/// Handles on the selected objects.
pub struct TransformTool(pub Kind);

impl ViewTool for TransformTool {
    fn id(&self) -> &'static str {
        match self.0 {
            Kind::Move => "gizmo.move",
            Kind::Turn => "gizmo.turn",
            Kind::Scale => "gizmo.scale",
        }
    }

    fn label(&self) -> &'static str {
        match self.0 {
            Kind::Move => "Déplacer",
            Kind::Turn => "Tourner",
            Kind::Scale => "Redimensionner",
        }
    }

    fn icon(&self) -> Icon {
        match self.0 {
            Kind::Move => Icon::Move,
            Kind::Turn => Icon::Rotate,
            Kind::Scale => Icon::Scale,
        }
    }

    fn key(&self) -> Option<Key> {
        Some(match self.0 {
            Kind::Move => Key::W,
            Kind::Turn => Key::E,
            Kind::Scale => Key::R,
        })
    }

    fn order(&self) -> i32 {
        match self.0 {
            Kind::Move => 10,
            Kind::Turn => 20,
            Kind::Scale => 30,
        }
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut ToolContext) -> bool {
        let settings = ctx.session.get_or_default::<ToolSettings>().clone();
        let held = self.go_on(ui, ctx, &settings);
        // Sizes are always along the axes of the object.
        let is_local = settings.is_local || self.0 == Kind::Scale;
        let place = ctx.selection.main();
        let place = place.and_then(|entity| ctx.world.get::<GlobalTransform>(entity));
        let gizmo = place.and_then(|place| Gizmo::on(&place.affine, is_local, ctx.projection));
        let Some(gizmo) = gizmo else {
            return held.is_some();
        };
        let handles = handles(self.0, &gizmo, ctx.projection);
        let held = held.or_else(|| self.hold(ui, ctx, gizmo, &handles));
        let pointer = ctx.view.hover_pos();
        let is_free = ui.input(|input| !input.pointer.any_down());
        let hovered = pointer.filter(|_| is_free);
        let hovered = hovered.and_then(|pointer| under(&handles, pointer));
        let lit = held.or(hovered.map(|it| it.handle));
        let painter = ui.painter_at(ctx.view.rect);
        for drawn in &handles {
            drawn.paint(&painter, self.0, lit == Some(drawn.handle));
        }
        // A click without a move also is for the handle.
        let is_clicked = ctx.view.clicked();
        lit.is_some() || (is_clicked && pointer.is_some_and(|it| under(&handles, it).is_some()))
    }
}

impl TransformTool {
    /// Follows the mouse. Returns the handle that is still held.
    fn go_on(&self, ui: &Ui, ctx: &mut ToolContext, settings: &ToolSettings) -> Option<Handle> {
        let drag = ctx.session.remove::<Drag>();
        let frame = ui.ctx().cumulative_frame_nr();
        // Another tool, or a hidden view, may have missed the end of the last one.
        let is_going_on = |drag: &Drag| drag.is_of(self.0) && drag.frame + 1 >= frame;
        let mut drag = drag.filter(is_going_on)?;
        drag.frame = frame;
        let handle = drag.handle;
        if ui.input(|input| input.key_pressed(Key::Escape)) {
            let old = drag.objects.iter().map(|it| (*it, it.transform));
            self.set(ctx, old);
            return Some(handle);
        }
        if let Some(pointer) = ui.input(|input| input.pointer.latest_pos())
            && let Some(change) = drag.change(pointer, ctx.projection, settings.steps())
        {
            self.apply(ctx, &drag.objects, change);
        }
        if ui.input(|input| input.pointer.primary_down()) {
            ctx.session.insert(drag);
        }
        Some(handle)
    }

    /// Takes the handle under the mouse, once the mouse moves with its button down.
    fn hold(
        &self,
        ui: &Ui,
        ctx: &mut ToolContext,
        gizmo: Gizmo,
        handles: &[Drawn],
    ) -> Option<Handle> {
        let turns_the_eye = ui.input(|input| input.modifiers.alt);
        if turns_the_eye || !ctx.view.drag_started_by(PointerButton::Primary) {
            return None;
        }
        let start: Pos2 = ui.input(|input| input.pointer.press_origin())?;
        let drawn = under(handles, start)?;
        let objects = Before::of_all(ctx.world, ctx.selection.entities());
        let frame = ui.ctx().cumulative_frame_nr();
        let drag = Drag::start(self.0, drawn, gizmo, objects, start, ctx.projection, frame);
        ctx.session.insert(drag);
        Some(drawn.handle)
    }

    fn apply(&self, ctx: &mut ToolContext, objects: &[Before], change: Change) {
        let new = objects.iter().map(|it| (*it, it.after(change)));
        self.set(ctx, new);
    }

    /// Everything until the button is released is one change for the user.
    fn set(&self, ctx: &mut ToolContext, new: impl Iterator<Item = (Before, Transform)>) {
        let changed = new.filter(|(before, new)| {
            let current = ctx.world.get::<Transform>(before.entity);
            new.affine().is_finite() && current.is_some_and(|current| *current != *new)
        });
        let changes = changed.map(|(before, new)| SetComponent::new(before.entity, &new));
        let changes = Batch::of(changes);
        if !changes.0.is_empty() {
            let gesture = Id::unique("gizmo");
            ctx.commands.drag(gesture, self.label(), changes);
        }
    }
}
