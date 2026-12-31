use crate::lessons;
use crate::selected::{Bounds, Known, corners_of};
use editor_api::egui::Ui;
use editor_api::ui_kit::Icon;
use engine_api::ResourceMap;
use glam::Vec3;
use modeling_editor_types::{
    Gizmo, Handle, HeldAxis, MeshTool, MeshToolContext, MeshToolLook, Shape, Sketch, StartMotion,
    ToolStep, along, color_of, families, sections, use_handles,
};

/// A box around what is selected. Its corners resize everything, and its sides along one axis. The
/// other side does not move.
pub struct CageTool;

impl MeshTool for CageTool {
    fn look(&self) -> MeshToolLook {
        MeshToolLook::new(
            "transform_tools.cage",
            "Scale cage",
            Icon::Cage,
            &sections::TRANSFORM,
            40,
        )
        .does("mesh.resize", &["factors", "center"])
        .selects()
        .in_family(&families::SIZE)
        .taught_by(lessons::CAGE)
    }

    fn handles(&self, gizmo: &Gizmo, bounds: [Vec3; 2]) -> Vec<Handle> {
        let bounds = Bounds {
            axes: gizmo.axes,
            is_local: gizmo.is_local,
            ends: bounds,
        };
        handles(&bounds)
    }

    fn leave(&self, session: &mut ResourceMap) {
        session.remove::<Known>();
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut MeshToolContext) -> ToolStep {
        let Some(bounds) = Bounds::of(ctx) else {
            return ToolStep::Waits;
        };
        let sketch = Sketch::new(ui, ctx.tool, Sketch::STILL);
        let corners = corners_of(bounds.ends);
        for (start, axis) in (0..8).flat_map(|start| (0..3).map(move |axis| (start, axis))) {
            let end = start | 1 << axis;
            if end != start {
                let ends = [corners[start], corners[end]];
                sketch.line(ends.map(|corner| bounds.axes.transform_point3(corner)));
            }
        }
        let mut handles = handles(&bounds);
        handles.retain(|handle| handle.is_apart(ctx.tool.projection));
        use_handles(ui, ctx, &handles)
    }
}

/// The handles of the cage.
///
/// # Arguments
///
/// * `bounds` - The box.
fn handles(bounds: &Bounds) -> Vec<Handle> {
    const FLATTEST: f32 = 1e-5;
    let [low, high] = bounds.ends;
    if (high - low).max_element() < FLATTEST {
        return Vec::new();
    }
    let resize = |from: Vec3, center: Vec3, limit: Option<HeldAxis>| Handle {
        shape: match limit {
            Some(_) => Shape::Dot(bounds.axes.transform_point3(from)),
            None => Shape::Square(bounds.axes.transform_point3(from)),
        },
        color: limit.map_or(Sketch::STILL, |limit| color_of(limit.axis)),
        motion: StartMotion {
            operation: "mesh.resize",
            center: Some(bounds.axes.transform_point3(center)),
            limit,
            is_straight: false,
        },
    };
    let middle = low.midpoint(high);
    let wide = (0..3).filter(|axis| high[*axis] - low[*axis] >= FLATTEST);
    let sides = wide.flat_map(|axis| {
        let ends = bounds.ends.map(|end| {
            let mut side = middle;
            side[axis] = end[axis];
            side
        });
        [(ends[0], ends[1]), (ends[1], ends[0])].map(|(from, center)| {
            let limit = Some(along(axis, bounds.is_local));
            resize(from, center, limit)
        })
    });
    let corners = corners_of(bounds.ends);
    let corners = (0..8).map(|index| resize(corners[index], corners[7 - index], None));
    sides.chain(corners).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Affine3A;

    /// Where the center of a handle is.
    ///
    /// # Arguments
    ///
    /// * `handle` - The handle.
    fn ends(handle: &Handle) -> [Vec3; 2] {
        let (Shape::Dot(place) | Shape::Square(place)) = handle.shape else {
            panic!("it is not a point");
        };
        [place, handle.motion.center.unwrap()]
    }

    #[test]
    fn each_handle_keeps_the_other_side() {
        let handles = |place: Vec3, ends: [Vec3; 2]| {
            handles(&Bounds {
                axes: Affine3A::from_translation(place),
                is_local: true,
                ends,
            })
        };
        let all = handles(Vec3::X, [Vec3::ZERO, Vec3::new(1.0, 2.0, 3.0)]);
        assert_eq!(all.len(), 14);
        let middle = Vec3::new(1.5, 1.0, 1.5);
        for handle in &all {
            let [place, center] = ends(handle);
            assert!(place.midpoint(center).distance(middle) < 1e-5);
        }
        let flat = handles(Vec3::ZERO, [Vec3::ZERO, Vec3::new(1.0, 0.0, 1.0)]);
        assert_eq!(flat.len(), 12);
        assert!(handles(Vec3::ZERO, [Vec3::ONE; 2]).is_empty());
    }
}
