use crate::lessons;
use crate::shape::Outline;
use crate::work_plane::WorkPlane;
use edit_mesh_types::EditMesh;
use editor_api::ActionSettings;
use editor_api::egui::{Key, Modifiers, Pos2, Ui};
use editor_api::ui_kit::{Icon, tr};
use engine_api::ResourceMap;
use engine_api::ecs::Resource;
use glam::{Affine3A, EulerRot, Mat3, Vec3};
use modeling_editor_types::Drawn as Shown;
use modeling_editor_types::{
    AddMesh, Lesson, MeshTool, MeshToolContext, MeshToolLook, ShapeToDraw, Sketch, ToolChoices,
    ToolStep, sections,
};
use scene_editor_types::{Projection, ToolContext, ToolSettings};
use scene_types::Transform;
use serde_json::{Value, json};
use std::sync::Arc;

/// Draws the shape that the user chose: they drag its base, then move the mouse for its height.
pub struct DrawTool;

/// What the user drew. Places are along the axes of the plane.
#[derive(Resource, Clone, Debug, PartialEq)]
#[resource(id = "draw_tools.drawn")]
struct Drawn {
    shape: ShapeToDraw,
    outline: Arc<Outline>,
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
        let look = MeshToolLook::new(
            "draw_tools.shape",
            "Draw a shape",
            Icon::Build,
            &sections::BUILD,
            0,
        );
        look.draws_shapes().taught_by(lessons::SHAPE)
    }

    fn drawn(&self, _: &EditMesh, places: &[Vec3], _: &Projection) -> Option<Shown> {
        const FLAT: f32 = 0.002;
        let [start, end] = [*places.first()?, *places.get(1).or(places.first())?];
        let top = places.get(2).map_or(end.y, |place| place.y);
        let (low, high) = (start.min(end), start.max(end));
        let high = (high.with_y(top)).max(low + FLAT);
        let mut mesh = Lesson::PLAIN.cube();
        for place in mesh.positions_mut() {
            *place = low + (*place + 0.5) * (high - low);
        }
        Some(Shown::Mesh(mesh))
    }

    fn leave(&self, session: &mut ResourceMap) {
        session.remove::<Drawn>();
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut MeshToolContext) -> ToolStep {
        let drawn = ctx.tool.session.remove::<Drawn>();
        let Some(mut drawn) = drawn else {
            return start(ui, ctx);
        };
        let help = tr(
            "Release or click to accept, Escape cancels. Shift for equal sides, Alt from the center, Ctrl for the \
             steps.",
        );
        ctx.hint(ui, tr(drawn.shape.label), help);
        let is_given_up =
            ui.input(|input| input.key_pressed(Key::Escape) || input.pointer.secondary_pressed());
        if is_given_up {
            return ToolStep::Done;
        }
        let had_height = drawn.height.is_some();
        drawn.follow_mouse(ui, ctx.tool);
        let extent = drawn.extent(ui.input(|input| input.modifiers));
        drawn.show(ui, ctx.tool, extent);
        let has_base = !had_height && ui.input(|input| !input.pointer.primary_down());
        if has_base && !drawn.has_base(ui) {
            return ToolStep::Waits;
        }
        let is_accepted = match had_height {
            true => {
                ctx.press(ui, true).is_some() || ui.input(|input| input.key_pressed(Key::Enter))
            }
            false => has_base && drawn.outline.is_flat,
        };
        if is_accepted {
            drawn.add(ctx, extent);
            return ToolStep::Done;
        }
        if has_base {
            drawn.height = Some(0.0);
        }
        ctx.tool.session.insert(drawn);
        ToolStep::Busy
    }
}

/// Waits for the user to press the mouse where the base starts.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - Where the user works.
fn start(ui: &mut Ui, ctx: &mut MeshToolContext) -> ToolStep {
    let Some(mut shape) = ctx.tool.session.get::<ShapeToDraw>().cloned() else {
        return ToolStep::Done;
    };
    let Some(place) = ctx.press(ui, false) else {
        return ToolStep::Waits;
    };
    let choices = ctx.tool.session.get_or_default::<ToolChoices>();
    choices.fill(shape.kind, &mut shape.settings);
    match Drawn::start(ctx.tool, shape, place) {
        Some(drawn) => {
            ctx.tool.session.insert(drawn);
            ToolStep::Busy
        }
        None => ToolStep::Waits,
    }
}

/// Where a shape goes in a mesh, for it to be in the world as it was drawn.
///
/// # Arguments
///
/// * `object` - Where the object of the mesh is.
/// * `place` - From the shape to the world.
fn placement(object: &Affine3A, place: Affine3A) -> Value {
    let (scale, turn, center) = place.to_scale_rotation_translation();
    let (z, y, x) = turn.to_euler(EulerRot::ZYX);
    json!({
        "center": object.inverse().transform_point3(center),
        "turn": Vec3::new(x, y, z).map(f32::to_degrees),
        "scale": scale,
        "stretch": Mat3::from(object.matrix3),
    })
}

impl Drawn {
    /// Starts a base under the mouse. `None` if the user looks away from the plane, or if the shape cannot
    /// be drawn.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where the user works.
    /// * `shape` - What to draw.
    /// * `pointer` - Where the mouse is.
    fn start(ctx: &mut ToolContext, shape: ShapeToDraw, pointer: Pos2) -> Option<Self> {
        let outline = Arc::new(Outline::of(ctx.world, &shape)?);
        let plane = WorkPlane::under(ctx, pointer);
        let start = plane.hit(&ctx.projection.ray(pointer))?;
        Some(Self {
            shape,
            outline,
            plane,
            pressed: pointer,
            start,
            end: start,
            height: None,
        })
    }

    /// Draws the edges of the shape where it will be.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `ctx` - Where the user works.
    /// * `extent` - What it fills.
    fn show(&self, ui: &Ui, ctx: &ToolContext, extent: Extent) {
        let sketch = Sketch::new(ui, ctx, Sketch::DRAWN);
        let in_world = |point: Vec3| self.plane.turn * (extent.center + point * extent.size);
        for ends in &self.outline.edges {
            sketch.line(ends.map(in_world));
        }
        let size = extent.size.to_array().map(|size| format!("{size:.2}"));
        sketch.text(self.plane.turn * extent.center, &size.join(" × "));
    }

    /// Adds the shape: to the mesh that the user changes, or as another object.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where the user works.
    /// * `extent` - What it fills.
    fn add(self, ctx: &mut MeshToolContext, extent: Extent) {
        let to_world = extent.place(self.plane, self.outline.is_flat) * self.outline.to_box;
        let mut settings = self.shape.settings;
        if let Some(edited) = &ctx.edited {
            if let Some(at) = settings.get_mut("at") {
                *at = placement(&edited.place, to_world);
            }
            let action = edited.operate(self.shape.kind, settings);
            return ctx.tool.commands.act(&action);
        }
        let (scale, rotation, translation) = to_world.to_scale_rotation_translation();
        ctx.tool.commands.act(&AddMesh {
            kind: self.shape.kind.to_owned(),
            settings: ActionSettings(settings),
            transform: Transform {
                translation,
                rotation,
                scale,
            },
            ..AddMesh::default()
        });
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
    /// From the box of one meter that a shape fills to the world. A shape that the user gave no height still
    /// gets a very small one, for its sides to face somewhere. A flat one is not made any thinner.
    ///
    /// # Arguments
    ///
    /// * `plane` - The plane that has the axes of the box.
    /// * `is_flat` - Whether the shape itself has no height.
    fn place(self, plane: WorkPlane, is_flat: bool) -> Affine3A {
        const THINNEST: f32 = 1e-3;
        let thinnest = Vec3::splat(self.size.max_element() * THINNEST);
        let mut size = self.size.max(thinnest);
        if is_flat {
            size.y = 1.0;
        }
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
            shape: ShapeToDraw {
                label: "Shape",
                kind: "test.shape",
                settings: Value::Null,
            },
            outline: Arc::new(Outline {
                edges: Vec::new(),
                to_box: Affine3A::IDENTITY,
                is_flat: false,
            }),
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
        for (is_flat, height) in [(false, 2e-3), (true, 1.0)] {
            let place = extent.place(plane, is_flat);
            let (size, ..) = place.to_scale_rotation_translation();
            assert!((size - Vec3::new(2.0, height, 1.0)).length() < 1e-5);
        }
    }
}
