use crate::gizmo::{Gizmo, Handle, LENGTH};
use crate::shapes::Drawn;
use crate::tool::Kind;
use editor_api::egui::{Pos2, Vec2};
use engine_api::ecs::Resource;
use glam::Vec3;
use scene_editor_types::{
    ObjectBefore, ObjectChange, Projection, Snap, snap_angle, snap_move, snap_scale,
};

/// What the user is holding. It is in the session.
#[derive(Resource)]
#[resource(id = "gizmo.drag")]
pub struct Drag {
    kind: Kind,
    pub handle: Handle,
    /// As it was at the start.
    gizmo: Gizmo,
    pub objects: Vec<ObjectBefore>,
    start: Pos2,
    /// See [`Gizmo::held`].
    held: Vec3,
    /// The direction on the screen that turns objects.
    tangent: Vec2,
    /// The last frame where it was held.
    pub frame: u64,
}

impl Drag {
    /// Starts to hold a handle.
    ///
    /// # Arguments
    ///
    /// * `kind` - What the tool does.
    /// * `drawn` - The handle.
    /// * `gizmo` - The gizmo that it is a part of.
    /// * `objects` - The objects, as they are before.
    /// * `start` - Where the mouse was when its button went down.
    /// * `projection` - Where things are on the screen.
    /// * `frame` - The number of the frame.
    pub fn start(
        kind: Kind,
        drawn: &Drawn,
        gizmo: Gizmo,
        objects: Vec<ObjectBefore>,
        start: Pos2,
        projection: &Projection,
        frame: u64,
    ) -> Self {
        let handle = drawn.handle;
        let held = gizmo.held(handle, projection.ray(start));
        Self {
            kind,
            handle,
            gizmo,
            objects,
            start,
            held: held.unwrap_or_default(),
            tangent: drawn.tangent(start).unwrap_or_default(),
            frame,
        }
    }

    /// Whether this is a drag of a tool.
    ///
    /// # Arguments
    ///
    /// * `kind` - What the tool does.
    pub fn is_of(&self, kind: Kind) -> bool {
        self.kind == kind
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
            (Kind::Turn, _) => ObjectChange::Turn {
                center: self.gizmo.center,
                axis: self.gizmo.around(self.handle),
                angle: snap_angle((pointer - self.start).dot(self.tangent) / LENGTH, steps),
            },
            (Kind::Move, _) => {
                let moved = snap_move(held()? - self.held, steps);
                ObjectChange::Move(self.gizmo.axes * moved)
            }
            (Kind::Scale, Handle::All) => {
                let moved = pointer - self.start;
                let factor = 1.0 + (moved.x - moved.y) / LENGTH;
                ObjectChange::Scale(snap_scale(Vec3::splat(factor), steps))
            }
            (Kind::Scale, _) => {
                let grown = (held()? - self.held) / (LENGTH * self.gizmo.unit);
                ObjectChange::Scale(snap_scale(Vec3::ONE + grown, steps))
            }
        })
    }
}
