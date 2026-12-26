use crate::gizmo::{Gizmo, GizmoKind, Handle, LENGTH};
use crate::shapes::Drawn;
use editor_api::egui::{Pos2, Vec2};
use glam::Vec3;
use scene_editor_types::{ObjectChange, Projection, Snap, snap_angle, snap_move, snap_scale};

/// A handle that the user holds.
#[derive(Clone, Copy, Debug)]
pub struct Grip {
    pub kind: GizmoKind,
    pub handle: Handle,
    /// As it was at the start.
    pub gizmo: Gizmo,
    start: Pos2,
    /// See [`Gizmo::held`].
    held: Vec3,
    /// The direction on the screen that turns.
    tangent: Vec2,
}

impl Grip {
    /// Starts to hold a handle.
    ///
    /// # Arguments
    ///
    /// * `drawn` - The handle.
    /// * `gizmo` - The gizmo that it is a part of.
    /// * `start` - Where the mouse was when its button went down.
    /// * `projection` - Where things are on the screen.
    pub fn new(drawn: &Drawn, gizmo: Gizmo, start: Pos2, projection: &Projection) -> Self {
        let handle = drawn.handle;
        let held = gizmo.held(handle, projection.ray(start));
        Self {
            kind: drawn.kind,
            handle,
            gizmo,
            start,
            held: held.unwrap_or_default(),
            tangent: drawn.tangent(start).unwrap_or_default(),
        }
    }

    /// What was done since the start. `None` where the mouse shows no point.
    ///
    /// # Arguments
    ///
    /// * `pointer` - Where the mouse is.
    /// * `projection` - Where things are on the screen.
    /// * `steps` - What to round to, if the user wants steps.
    pub fn change(
        &self,
        pointer: Pos2,
        projection: &Projection,
        steps: Option<Snap>,
    ) -> Option<ObjectChange> {
        let held = || self.gizmo.held(self.handle, projection.ray(pointer));
        Some(match (self.kind, self.handle) {
            (GizmoKind::Turn, _) => ObjectChange::Turn {
                center: self.gizmo.center,
                axis: self.gizmo.around(self.handle),
                angle: snap_angle((pointer - self.start).dot(self.tangent) / LENGTH, steps),
            },
            (GizmoKind::Move, _) => {
                let moved = snap_move(held()? - self.held, steps);
                ObjectChange::Move(self.gizmo.axes * moved)
            }
            (GizmoKind::Scale, Handle::All) => {
                let moved = pointer - self.start;
                let factor = 1.0 + (moved.x - moved.y) / LENGTH;
                ObjectChange::Scale(snap_scale(Vec3::splat(factor), steps))
            }
            (GizmoKind::Scale, _) => {
                let grown = (held()? - self.held) / (LENGTH * self.gizmo.unit);
                ObjectChange::Scale(snap_scale(Vec3::ONE + grown, steps))
            }
        })
    }
}
