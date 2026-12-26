use crate::shape::Shape;
use crate::work_plane::WorkPlane;
use editor_api::ActionSettings;
use editor_api::egui::{Key, Modifiers, Pos2, Ui};
use editor_api::ui_kit::tr;
use engine_api::ResourceMap;
use engine_api::ecs::Resource;
use glam::{Affine3A, EulerRot, Vec3};
use modeling_editor_types::{
    AddMesh, MeshInView, MeshTool, MeshToolContext, MeshToolLook, Operate, Sketch, ToolStep,
};
use scene_editor_types::{ToolContext, ToolSettings};
use scene_types::Transform;
use serde_json::json;

/// Draws a shape: the user drags its base, then moves the mouse for its height.
pub struct DrawTool(pub &'static Shape);

/// What the user drew. Places are along the axes of the plane.
#[derive(Resource, Clone, Debug, PartialEq)]
#[resource(id = "draw_tools.drawn")]
struct Drawn {
    plane: WorkPlane,
    /// Where they pressed the mouse, on the screen.
    pressed: Pos2,
    /// Where the base starts.
    start: Vec3,
    /// Where the mouse is on the plane.
    end: Vec3,
    /// `None` while the user draws the base.
    height: Option<f32>,
}

/// The box that a shape fills, along the axes of the plane.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Extent {
    center: Vec3,
    size: Vec3,
}

impl MeshTool for DrawTool {
    fn look(&self) -> MeshToolLook {
        let shape = self.0;
        MeshToolLook::new(shape.id, shape.label, shape.icon, shape.order)
    }

    fn leave(&self, session: &mut ResourceMap) {
        session.remove::<Drawn>();
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut MeshToolContext) -> ToolStep {
        let drawn = ctx.tool.session.remove::<Drawn>();
        let Some(mut drawn) = drawn else {
            let help = tr("Drag the base over a surface or beside it, then move for the height.");
            ctx.hint(ui, tr(self.0.label), help);
            let Some(drawn) = ctx
                .press(ui, false)
                .and_then(|place| Drawn::start(ctx.tool, place))
            else {
                return ToolStep::Waits;
            };
            ctx.tool.session.insert(drawn);
            return ToolStep::Busy;
        };
        let help = tr(
            "Click to accept, Escape cancels. Shift for equal sides, Alt from the center, Ctrl for the \
             steps.",
        );
        ctx.hint(ui, tr(self.0.label), help);
        let is_given_up =
            ui.input(|input| input.key_pressed(Key::Escape) || input.pointer.secondary_pressed());
        if is_given_up {
            return ToolStep::Done;
        }
        let had_height = drawn.height.is_some();
        drawn.follow_mouse(ui, ctx.tool);
        let extent = drawn.extent(ui.input(|input| input.modifiers));
        self.show(ui, ctx.tool, drawn.plane, extent);
        let is_accepted = had_height
            && (ctx.press(ui, true).is_some() || ui.input(|input| input.key_pressed(Key::Enter)));
        if is_accepted {
            self.add(ctx, extent.place(drawn.plane));
            return ToolStep::Done;
        }
        if !had_height && ui.input(|input| !input.pointer.primary_down()) {
            if !drawn.has_base(ui) {
                return ToolStep::Done;
            }
            drawn.height = Some(0.0);
        }
        ctx.tool.session.insert(drawn);
        ToolStep::Busy
    }
}

impl DrawTool {
    /// Draws the lines of the shape where it will be.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `ctx` - Where the user works.
    /// * `plane` - The plane of its base.
    /// * `extent` - What it fills.
    fn show(&self, ui: &Ui, ctx: &ToolContext, plane: WorkPlane, extent: Extent) {
        let sketch = Sketch::new(ui, ctx, Sketch::DRAWN);
        let in_world = |point: Vec3| plane.turn * (extent.center + point * extent.size);
        for line in self.0.outline() {
            let line: Vec<_> = line.into_iter().map(in_world).collect();
            sketch.path(&line);
        }
        let size = extent.size.to_array().map(|size| format!("{size:.2}"));
        sketch.text(plane.turn * extent.center, &size.join(" × "));
    }

    /// Adds the shape: to the mesh that the user changes, or as another object.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where the user works.
    /// * `place` - From the box of one meter that the shape fills to the world.
    fn add(&self, ctx: &mut MeshToolContext, place: Affine3A) {
        let kind = self.0.kind.to_owned();
        match &ctx.edited {
            Some(edited) => {
                let action = add_to(edited, kind, place);
                ctx.tool.commands.act(&action);
            }
            None => {
                let (scale, rotation, translation) = place.to_scale_rotation_translation();
                let action = AddMesh {
                    kind,
                    transform: Transform {
                        translation,
                        rotation,
                        scale,
                    },
                    ..AddMesh::default()
                };
                ctx.tool.commands.act(&action);
            }
        }
    }
}

/// What adds a shape to a mesh.
///
/// # Arguments
///
/// * `edited` - The mesh.
/// * `kind` - The operation that adds the shape.
/// * `place` - From the box of one meter that the shape fills to the world.
fn add_to(edited: &MeshInView, kind: String, place: Affine3A) -> Operate {
    let place = edited.place.inverse() * place;
    let (scale, turn, center) = place.to_scale_rotation_translation();
    let (z, y, x) = turn.to_euler(EulerRot::ZYX);
    let turn = Vec3::new(x, y, z).map(f32::to_degrees);
    let settings = json!({ "at": { "center": center, "turn": turn, "scale": scale } });
    Operate {
        object: Some(edited.object),
        kind,
        settings: ActionSettings(settings),
        ..Operate::default()
    }
}

impl Drawn {
    /// Starts a base under the mouse. `None` if the user looks away from the plane.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where the user works.
    /// * `pointer` - Where the mouse is.
    fn start(ctx: &mut ToolContext, pointer: Pos2) -> Option<Self> {
        let plane = WorkPlane::under(ctx, pointer);
        let start = plane.hit(&ctx.projection.ray(pointer))?;
        Some(Self {
            plane,
            pressed: pointer,
            start,
            end: start,
            height: None,
        })
    }

    /// Whether the user moved the mouse far enough for a base.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    fn has_base(&self, ui: &Ui) -> bool {
        const SHORTEST: f32 = 4.0;
        let place = ui.input(|input| input.pointer.latest_pos());
        place.is_some_and(|place| place.distance(self.pressed) >= SHORTEST)
            && self.start.distance_squared(self.end) > 0.0
    }

    /// Moves the end of the base, or the height once there is a base. When the user looks along the
    /// height, the mouse goes up for a higher one.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `ctx` - Where the user works.
    fn follow_mouse(&mut self, ui: &Ui, ctx: &mut ToolContext) {
        let settings = ctx.session.get_or_default::<ToolSettings>();
        let is_opposite = ui.input(|input| input.modifiers.command);
        let step = (settings.is_snapping != is_opposite).then_some(settings.snap.distance);
        let step = step.filter(|step| *step > 0.0);
        let snapped = |value: f32| step.map_or(value, |step| (value / step).round() * step);
        let Some(pointer) = ui.input(|input| input.pointer.latest_pos()) else {
            return;
        };
        let ray = ctx.projection.ray(pointer);
        if let Some(height) = &mut self.height {
            let end = self.plane.turn * self.end;
            let on_screen = || {
                let up = ctx.projection.point(end)?.y - pointer.y;
                Some(up * ctx.projection.length_at(end)?)
            };
            let new = self.plane.height(self.end, &ray).or_else(on_screen);
            *height = new.map_or(*height, snapped);
        } else if let Some(end) = self.plane.hit(&ray) {
            let level = self.plane.level;
            let on_steps = |place: Vec3| Vec3::new(snapped(place.x), level, snapped(place.z));
            self.start = on_steps(self.start);
            self.end = on_steps(end);
        }
    }

    /// The box that the shape fills.
    ///
    /// # Arguments
    ///
    /// * `held` - Shift gives it equal sides, and Alt puts its center where it started.
    fn extent(&self, held: Modifiers) -> Extent {
        let mut side = self.end - self.start;
        side.y = 0.0;
        if held.shift {
            let longest = side.abs().max_element();
            side = Vec3::new(longest.copysign(side.x), 0.0, longest.copysign(side.z));
        }
        if let Some(height) = self.height {
            let longest = side.abs().max_element();
            side.y = if held.shift {
                longest.copysign(height)
            } else {
                height
            };
        }
        if held.alt {
            return Extent {
                center: self.start,
                size: side.abs() * 2.0,
            };
        }
        Extent {
            center: self.start + side / 2.0,
            size: side.abs(),
        }
    }
}

impl Extent {
    /// From the box of one meter that a shape fills to the world. A shape without a height still gets a
    /// very small one, for its sides to face somewhere.
    ///
    /// # Arguments
    ///
    /// * `plane` - The plane that has the axes of the box.
    fn place(self, plane: WorkPlane) -> Affine3A {
        const THINNEST: f32 = 1e-3;
        let size = self
            .size
            .max(Vec3::splat(self.size.max_element() * THINNEST));
        Affine3A::from_scale_rotation_translation(size, plane.turn, plane.turn * self.center)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_api::egui::pos2;
    use glam::Quat;

    #[test]
    fn a_shape_fills_what_the_mouse_went_through() {
        let drawn = Drawn {
            plane: WorkPlane {
                turn: Quat::IDENTITY,
                level: 1.0,
            },
            pressed: pos2(0.0, 0.0),
            start: Vec3::new(1.0, 1.0, 1.0),
            end: Vec3::new(3.0, 1.0, 0.0),
            height: Some(-0.5),
        };
        let extent = drawn.extent(Modifiers::NONE);
        assert_eq!(extent.center, Vec3::new(2.0, 0.75, 0.5));
        assert_eq!(extent.size, Vec3::new(2.0, 0.5, 1.0));
        let extent = drawn.extent(Modifiers::SHIFT);
        assert_eq!(extent.center, Vec3::new(2.0, 0.0, 0.0));
        assert_eq!(extent.size, Vec3::splat(2.0));
        let extent = drawn.extent(Modifiers::ALT);
        assert_eq!(extent.center, drawn.start);
        assert_eq!(extent.size, Vec3::new(4.0, 1.0, 2.0));
    }

    #[test]
    fn a_shape_without_a_height_is_thin() {
        let extent = Extent {
            center: Vec3::ZERO,
            size: Vec3::new(2.0, 0.0, 1.0),
        };
        let plane = WorkPlane {
            turn: Quat::IDENTITY,
            level: 0.0,
        };
        let (size, ..) = extent.place(plane).to_scale_rotation_translation();
        assert!((size - Vec3::new(2.0, 2e-3, 1.0)).length() < 1e-5);
    }
}
