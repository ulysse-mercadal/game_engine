use editor_api::egui::{Id, Key, PointerButton, Pos2, Ui};
use editor_api::ui_kit::Icon;
use engine_api::ecs::Resource;
use gizmo_editor_types::{Drawn, Gizmo, GizmoKind, Grip, Handle, handles, under};
use scene_editor_types::{
    ObjectBefore, ObjectChange, ObjectPlace, PlaceObjects, ToolContext, ToolSettings, ViewTool,
};
use scene_types::{GlobalTransform, Transform};

/// Handles on the selected objects.
pub struct TransformTool(pub GizmoKind);

/// What the user is holding. It is in the session.
#[derive(Resource)]
#[resource(id = "gizmo.drag")]
struct Drag {
    grip: Grip,
    /// As they were at the start.
    objects: Vec<ObjectBefore>,
    /// The last frame where it was held.
    frame: u64,
}

impl ViewTool for TransformTool {
    fn id(&self) -> &'static str {
        match self.0 {
            GizmoKind::Move => "gizmo.move",
            GizmoKind::Turn => "gizmo.turn",
            GizmoKind::Scale => "gizmo.scale",
        }
    }

    fn label(&self) -> &'static str {
        match self.0 {
            GizmoKind::Move => "Move",
            GizmoKind::Turn => "Rotate",
            GizmoKind::Scale => "Resize",
        }
    }

    fn icon(&self) -> Icon {
        match self.0 {
            GizmoKind::Move => Icon::Move,
            GizmoKind::Turn => Icon::Rotate,
            GizmoKind::Scale => Icon::Scale,
        }
    }

    fn key(&self) -> Option<Key> {
        Some(match self.0 {
            GizmoKind::Move => Key::W,
            GizmoKind::Turn => Key::E,
            GizmoKind::Scale => Key::R,
        })
    }

    fn order(&self) -> i32 {
        match self.0 {
            GizmoKind::Move => 10,
            GizmoKind::Turn => 20,
            GizmoKind::Scale => 30,
        }
    }

    /// Sizes are always along the axes of the object. A click without a move is for the
    /// handle too, so that it does not select something behind.
    fn ui(&self, ui: &mut Ui, ctx: &mut ToolContext) -> bool {
        let settings = ctx.session.get_or_default::<ToolSettings>().clone();
        let held = self.go_on(ui, ctx, &settings);
        let is_local = settings.axes.is_local() || self.0 == GizmoKind::Scale;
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
            drawn.paint(&painter, lit == Some(drawn.handle));
        }
        let is_clicked = ctx.view.clicked();
        lit.is_some() || (is_clicked && pointer.is_some_and(|it| under(&handles, it).is_some()))
    }
}

impl TransformTool {
    /// Follows the mouse. Returns the handle that is still held.
    ///
    /// A drag that did not go on in the last frame is over: another tool, or a hidden
    /// view, may have missed its end.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `ctx` - What the tool can read and change.
    /// * `settings` - What the user chose in the toolbar.
    fn go_on(&self, ui: &Ui, ctx: &mut ToolContext, settings: &ToolSettings) -> Option<Handle> {
        let drag = ctx.session.remove::<Drag>();
        let frame = ui.ctx().cumulative_frame_nr();
        let is_going_on = |drag: &Drag| drag.grip.kind == self.0 && drag.frame + 1 >= frame;
        let mut drag = drag.filter(is_going_on)?;
        drag.frame = frame;
        let handle = drag.grip.handle;
        if ui.input(|input| input.key_pressed(Key::Escape)) {
            let old = drag.objects.iter().map(|it| (*it, it.transform));
            self.set(ctx, old);
            return Some(handle);
        }
        if let Some(pointer) = ui.input(|input| input.pointer.latest_pos())
            && let Some(change) = drag.grip.change(pointer, ctx.projection, settings.steps())
        {
            self.apply(ctx, &drag.objects, change);
        }
        if ui.input(|input| input.pointer.primary_down()) {
            ctx.session.insert(drag);
        }
        Some(handle)
    }

    /// Takes the handle under the mouse, once the mouse moves with its button down.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `ctx` - What the tool can read and change.
    /// * `gizmo` - The gizmo.
    /// * `handles` - The handles that are drawn.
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
        let objects = ObjectBefore::of_all(ctx.world, ctx.selection.entities());
        ctx.session.insert(Drag {
            grip: Grip::new(drawn, gizmo, start, ctx.projection),
            objects,
            frame: ui.ctx().cumulative_frame_nr(),
        });
        Some(drawn.handle)
    }

    /// Changes the objects.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the tool can read and change.
    /// * `objects` - The objects, as they were before.
    /// * `change` - What to do to them.
    fn apply(&self, ctx: &mut ToolContext, objects: &[ObjectBefore], change: ObjectChange) {
        let new = objects.iter().map(|it| (*it, it.after(change)));
        self.set(ctx, new);
    }

    /// Puts objects at new places. Everything until the button is released is one
    /// change for the user.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the tool can read and change.
    /// * `new` - Each object, with its place.
    fn set(&self, ctx: &mut ToolContext, new: impl Iterator<Item = (ObjectBefore, Transform)>) {
        let places = new.map(|(before, transform)| ObjectPlace {
            object: before.entity,
            transform,
        });
        let places = places.collect();
        let gesture = Id::unique("gizmo");
        ctx.commands.act_during(gesture, &PlaceObjects { places });
    }
}
