//! What the example of a tool needs from it: its operation, its handles, and how to read what they give.

use crate::operation_handles::{Anchor, Around, Seen, handles};
use crate::operations::{Choice, apply, axes_of_view, follow, set};
use crate::state::Modeling;
use edit_mesh_types::{Domain, EditMesh};
use editor_api::egui::KeyboardShortcut;
use editor_api::{PanelContext, WorldView};
use engine_api::Extensions;
use engine_api::ecs::Value;
use glam::{Affine3A, Vec3};
use mesh_tools_types::Selection;
use modeling_editor_types::{
    Given, Gizmo, Grab, Handle, HeldTool, Lesson, MeshTool, MeshToolLook, MeshTools, MotionHandle,
    StartMotion, Target, ToolChoices,
};
use modeling_types::Gesture;
use scene_editor_types::Projection;
use serde_json::json;
use std::sync::Arc;

/// The example of the tool that the user holds.
pub struct Example<'a> {
    world: WorldView<'a>,
    extensions: &'a Extensions,
    pub look: MeshToolLook,
    pub lesson: Lesson,
    pub choice: Choice,
}

/// What the mouse pulls in an example.
pub struct Held {
    /// The settings before the mouse moves.
    pub start: Value,
    /// The point that the operation is around.
    pub center: Vec3,
    /// Where the mouse presses.
    pub grip: Vec3,
    pub motion: StartMotion,
    /// Every handle of the operation.
    pub handles: Vec<Handle>,
    /// The number of the one that is pulled. `None` if it is an edge of the mesh.
    pub handle: Option<usize>,
}

impl<'a> Example<'a> {
    /// The one of the tool that the user holds. `None` if there is nothing to show.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the editor gives to a box.
    pub fn of_held(ctx: &PanelContext<'a>) -> Option<Self> {
        let state = ctx.session.get::<Modeling>()?;
        let (look, choice) = match &state.held_operation {
            Some(choice) => (choice.entry.tool.clone()?, choice.clone()),
            None => {
                let id = ctx.session.get::<HeldTool>()?.id?;
                let looks = ctx.extensions.get::<MeshTools>();
                let mut looks = looks.filter_map(|tool| tool.call(|tool| tool.look()));
                let look = looks.find(|look| look.id == id && look.lesson.is_some())?;
                let choice = Choice::of_tool(ctx.extensions, &look)?;
                let chosen = ctx.session.get::<ToolChoices>();
                let chosen = chosen.map_or(&[][..], |choices| choices.of(id));
                (look, choice.with(chosen))
            }
        };
        Some(Self {
            world: ctx.world,
            extensions: ctx.extensions,
            lesson: look.lesson?,
            look,
            choice,
        })
    }

    /// The keys of the tool, or those of its operation if both have the same name.
    pub fn shortcuts(&self) -> &[KeyboardShortcut] {
        let entries = self.choice.look.entries.iter();
        let same = entries.filter(|entry| entry.label == self.look.label);
        let same = same.map(|entry| &entry.shortcuts);
        let own = [&self.choice.entry.shortcuts, &self.look.shortcuts];
        let mut all = own.into_iter().chain(same);
        all.find(|keys| !keys.is_empty()).map_or(&[], Vec::as_slice)
    }

    /// What the mouse pulls. `None` if it is not there, or if the plugin of the operation is gone.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh before the operation.
    /// * `projection` - How the picture shows the mesh.
    pub fn held(&self, mesh: &EditMesh, projection: &Projection) -> Option<Held> {
        let start = self.first_settings(projection)?;
        if let Grab::Edge(place) = self.lesson.grab {
            return self.edge(mesh, start, Vec3::from(place));
        }
        let (center, handles) = self.handles(mesh, projection)?;
        let forward = projection.forward();
        let is_ours = |handle: &Handle| {
            let is_for_it = handle.motion.operation == self.choice.look.id();
            self.lesson.grab.is(handle) && (is_for_it || self.choice.entry.handle.is_some())
        };
        let near = handles.iter().enumerate();
        let near = near.filter(|(_, handle)| is_ours(handle));
        let near = near.map(|(index, handle)| (index, handle.grip()));
        let (handle, grip) =
            near.min_by(|(_, a), (_, b)| a.dot(forward).total_cmp(&b.dot(forward)))?;
        Some(Held {
            start,
            center,
            grip,
            motion: handles[handle].motion,
            handles,
            handle: Some(handle),
        })
    }

    /// An edge of the mesh. `None` if there is none, or if the operation takes none.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh before the operation.
    /// * `start` - The settings that the operation starts with.
    /// * `place` - The middle of the edge.
    fn edge(&self, mesh: &EditMesh, mut start: Value, place: Vec3) -> Option<Held> {
        const CLOSE: f32 = 1e-4;
        let Some(Target::Edge(setting)) = self.choice.entry.target else {
            return None;
        };
        let edge = mesh.edges().iter().position(|ends| {
            let [a, b] = ends.map(|end| mesh.position(end));
            a.midpoint(b).distance(place) < CLOSE
        });
        set(&mut start, setting, edge?.into());
        Some(Held {
            start,
            center: place,
            grip: place,
            motion: StartMotion {
                operation: self.choice.look.id(),
                center: None,
                limit: None,
                is_straight: false,
            },
            handles: Vec::new(),
            handle: None,
        })
    }

    /// The settings that the operation starts with. `None` if its plugin is gone.
    ///
    /// # Arguments
    ///
    /// * `projection` - How the picture shows the mesh.
    fn first_settings(&self, projection: &Projection) -> Option<Value> {
        let mut settings = self.choice.settings(self.world, None)?;
        for (name, given) in &self.choice.entry.given {
            if *given == Given::View {
                let axes = axes_of_view(projection, &Affine3A::IDENTITY);
                set(&mut settings, name, json!(axes));
            }
        }
        Some(settings)
    }

    /// The handles on a mesh, and the point that they are around.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `projection` - How the picture shows it.
    pub fn handles(&self, mesh: &EditMesh, projection: &Projection) -> Option<(Vec3, Vec<Handle>)> {
        const SIZE: f32 = 0.5;
        let place = Affine3A::IDENTITY;
        let kind = self.choice.entry.handle;
        let anchor = Anchor::of(
            mesh,
            Around::Selection,
            kind.unwrap_or(MotionHandle::Middle),
        )?;
        if let Some(kind) = kind {
            let seen = Seen {
                projection,
                is_local: false,
                size: SIZE,
            };
            return Some((anchor.center(), handles(seen, kind, &place, &anchor)));
        }
        let cursor = self.lesson.cursor.map(Vec3::from);
        let center = cursor.unwrap_or_else(|| anchor.center());
        let gizmo = Gizmo {
            center,
            place,
            eye: -projection.forward(),
            unit: projection.length_at(center)? * SIZE,
            is_local: false,
            grows_local: false,
        };
        let bounds = bounds(mesh)?;
        let handles = self.with_tool(|tool| tool.handles(&gizmo, bounds));
        Some((center, handles?))
    }

    /// The settings for a line that the mouse draws. `None` if the tool draws none.
    ///
    /// # Arguments
    ///
    /// * `places` - What the line goes through.
    /// * `projection` - How the picture shows the mesh.
    pub fn drawn(&self, places: &[Vec3], projection: &Projection) -> Option<Value> {
        let found = self.with_tool(|tool| tool.drawn(places, projection))??;
        let mut settings = self.choice.settings(self.world, None)?;
        let found = found.as_object()?.iter();
        found.for_each(|(name, value)| set(&mut settings, name, value.clone()));
        Some(settings)
    }

    /// Asks something to the tool. `None` if it is not one of a plugin.
    ///
    /// # Arguments
    ///
    /// * `ask` - What to ask.
    fn with_tool<R>(&self, ask: impl Fn(&dyn MeshTool) -> R) -> Option<R> {
        let mut tools = self.extensions.get::<MeshTools>();
        tools.find_map(|tool| {
            let is_it = |tool: &dyn MeshTool| tool.look().id == self.look.id;
            tool.call(|tool| is_it(tool).then(|| ask(tool)))?
        })
    }

    /// The settings of the operation once the mouse moved. `None` if it cannot follow this movement.
    ///
    /// # Arguments
    ///
    /// * `start` - The settings before.
    /// * `mesh` - The mesh before the operation.
    /// * `gesture` - The movement.
    pub fn follow(&self, start: &Value, mesh: &EditMesh, gesture: &Gesture) -> Option<Value> {
        follow(self.world, self.choice.look.id(), start, mesh, gesture).ok()
    }

    /// What the operation does to a mesh. `None` if it cannot be done.
    ///
    /// # Arguments
    ///
    /// * `settings` - Its settings.
    /// * `mesh` - The mesh.
    pub fn apply(&self, settings: &Value, mesh: &EditMesh) -> Option<Arc<EditMesh>> {
        apply(self.world, self.choice.look.id(), settings, mesh).ok()
    }
}

/// The ends of the box around what is selected. `None` if nothing is.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn bounds(mesh: &EditMesh) -> Option<[Vec3; 2]> {
    let selection = Selection::of(mesh);
    let places = selection.elements(Domain::Vertex);
    let ends = places.map(|vertex| [mesh.position(vertex); 2]);
    ends.reduce(|[low, high], [place, _]| [low.min(place), high.max(place)])
}
