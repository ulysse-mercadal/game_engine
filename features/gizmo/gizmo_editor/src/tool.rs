use crate::change::{Before, Change};
use crate::drag::Drag;
use crate::gizmo::{Gizmo, Handle};
use crate::shapes::{Drawn, handles, under};
use editor_api::egui::{Id, Key, PointerButton, Pos2, Ui};
use editor_api::ui_kit::Icon;
use engine_api::{Batch, Command, SetComponent};
use scene_editor_types::{ToolContext, ToolSettings, ViewTool, without_children};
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
        let drag = drag.filter(|drag| drag.is_of(self.0))?;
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
        let objects = without_children(ctx.world, ctx.selection.entities());
        let objects = objects.into_iter();
        let objects = objects.filter_map(|entity| Before::of(ctx.world, entity));
        let objects = objects.collect();
        let drag = Drag::start(self.0, drawn, gizmo, objects, start, ctx.projection);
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
        let changes = changed.map(|(before, new)| {
            let change = SetComponent::new(before.entity, &new);
            Box::new(change) as Box<dyn Command>
        });
        let changes: Vec<_> = changes.collect();
        if !changes.is_empty() {
            let gesture = Id::unique("gizmo");
            ctx.commands.drag(gesture, self.label(), Batch(changes));
        }
    }
}
