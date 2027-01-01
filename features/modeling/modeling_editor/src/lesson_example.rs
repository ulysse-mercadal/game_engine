//! What the example of a tool needs from it: its operation, its handles, and how to read what they give.

use crate::held_tool::Tool;
use crate::operation_handles::{Anchor, Around, OnEdge, handles, on_edge, value};
use crate::operations::{Choice, apply, axes_of_view, follow, set};
use crate::own_tool::OwnTool;
use crate::state::Modeling;
use edit_mesh_types::{Domain, EditMesh};
use editor_api::egui::KeyboardShortcut;
use editor_api::{PanelContext, WorldView};
use engine_api::Extensions;
use engine_api::ecs::Value;
use glam::{Affine3A, Vec3};
use mesh_tools_types::Selection;
use modeling_editor_types::{
    Drawn, Given, Gizmo, Grab, Handle, HeldTool, Lesson, MeshTool, MeshToolLook, MeshTools,
    MotionHandle, StartMotion, Switch, Target, ToolChoices, WorkOn,
};
use modeling_types::Gesture;
use scene_editor_types::Projection;
use serde_json::json;
use std::sync::Arc;

/// The example of a tool.
pub struct Example<'a> {
    world: WorldView<'a>,
    extensions: &'a Extensions,
    look: MeshToolLook,
    pub lesson: Lesson,
    /// What the user reads for the tool or for the way to use it, in English.
    pub name: &'static str,
    /// The one of the workspace that it is.
    pub own: Option<OwnTool>,
    /// The operation that it does. `None` for a tool that changes nothing.
    choice: Option<Choice>,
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
    /// The one of the operation that the user started with a key and that follows the mouse, or else of the tool that
    /// they hold. `None` if they only select, or if there is nothing to show.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the editor gives to a box.
    pub fn of_used(ctx: &PanelContext<'a>) -> Option<Self> {
        let state = ctx.session.get::<Modeling>()?;
        let held = ctx.session.get::<HeldTool>().copied();
        let held = held.unwrap_or_default();
        let running = state.running();
        if running.is_none() && held.id.is_none() {
            return None;
        }
        let work_on = match state.edited(ctx.world, ctx.selection.main()) {
            Some(_) => WorkOn::Mesh,
            None => WorkOn::Objects,
        };
        let tools = Tool::all(ctx.world, ctx.extensions, work_on);
        let started = running.and_then(|running| {
            let mut tools = tools.iter();
            tools.find_map(|tool| Self::of(ctx, tool, tool.way_of(ctx.extensions, running)?))
        });
        if started.is_some() || held.id.is_none() {
            return started;
        }
        let tool = tools.iter().find(|tool| tool.is_held(held))?;
        let way = ctx.session.get::<ToolChoices>();
        let way = way.and_then(|choices| choices.way(tool.look.id));
        Self::of(ctx, tool, way)
    }

    /// The one of a tool. `None` if there is nothing to show.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the editor gives to a panel.
    /// * `tool` - The tool.
    /// * `way` - The label of the way to use it. `None` for the usual one.
    pub fn of(ctx: &PanelContext<'a>, tool: &Tool, way: Option<&'static str>) -> Option<Self> {
        let selects = ctx.session.get::<Modeling>()?.selects;
        let ways = tool.ways(selects);
        let way = ways.iter().find(|it| Some(it.entry.label) == way);
        let choice = match way {
            Some(way) => Some((*way).clone()),
            None => tool.usual(ctx.extensions),
        };
        let choice = choice.map(|choice| match ctx.session.get::<ToolChoices>() {
            Some(chosen) => choice.with(chosen.of(tool.look.id)),
            None => choice,
        });
        Some(Self {
            world: ctx.world,
            extensions: ctx.extensions,
            lesson: tool.look.lesson?,
            name: way.map_or(tool.look.label, |way| way.entry.label),
            own: tool.own(),
            look: tool.look.clone(),
            choice,
        })
    }

    /// The keys of the tool, or those of its operation if both have the same name.
    pub fn shortcuts(&self) -> &[KeyboardShortcut] {
        let entries = self.choice.iter().flat_map(|choice| &choice.look.entries);
        let same = entries.filter(|entry| entry.label == self.name);
        let own = self.choice.iter().map(|choice| &choice.entry.shortcuts);
        let all = own.chain([&self.look.shortcuts]);
        let mut all = all.chain(same.map(|entry| &entry.shortcuts));
        all.find(|keys| !keys.is_empty()).map_or(&[], Vec::as_slice)
    }

    /// The keys that change the settings of its operation while the mouse moves.
    pub fn switches(&self) -> &'static [Switch] {
        self.choice.as_ref().map_or(&[], |it| it.entry.switches)
    }

    /// Whether the view has handles for this tool. Those of the other operations only tell where the mouse starts.
    pub fn shows_handles(&self) -> bool {
        let kind = self.choice.as_ref().and_then(|it| it.entry.handle);
        kind.is_none_or(|kind| kind == MotionHandle::Stem)
    }

    /// What the mouse pulls. `None` if it is not there, or if the plugin of the operation is gone.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh before the operation.
    /// * `projection` - How the picture shows the mesh.
    pub fn held(&self, mesh: &EditMesh, projection: &Projection) -> Option<Held> {
        let choice = self.choice.as_ref()?;
        let start = self.first_settings(projection)?;
        if let Grab::Edge(place) = self.lesson.grab {
            return self.edge(mesh, start, Vec3::from(place));
        }
        let (center, handles) = self.handles(mesh, projection)?;
        let forward = projection.forward();
        let is_ours = |handle: &Handle| {
            let is_for_it = handle.motion.operation == choice.look.id();
            let is_grabbed = handles.len() == 1 || self.lesson.grab.is(handle);
            is_grabbed && (is_for_it || choice.entry.handle.is_some())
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
        let choice = self.choice.as_ref()?;
        let Some(Target::Edge(setting)) = choice.entry.target else {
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
                operation: choice.look.id(),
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
        let choice = self.choice.as_ref()?;
        let mut settings = choice.settings(self.world, None)?;
        for (name, given) in &choice.entry.given {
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
        let kind = self.choice.as_ref()?.entry.handle;
        let anchor = Anchor::of(
            mesh,
            Around::Selection,
            kind.unwrap_or(MotionHandle::Middle),
        )?;
        if let Some(kind) = kind {
            let handles = handles(projection, SIZE, kind, &place, &anchor);
            return Some((anchor.center(), handles));
        }
        let cursor = self.lesson.cursor.map(Vec3::from);
        let center = cursor.unwrap_or_else(|| anchor.center());
        let gizmo = Gizmo {
            center,
            axes: place,
            object: None,
            eye: -projection.forward(),
            unit: projection.length_at(center)? * SIZE,
            is_local: false,
        };
        let bounds = bounds(mesh)?;
        let handles = self.with_tool(|tool| tool.handles(&gizmo, bounds));
        Some((center, handles?))
    }

    /// What a line of the mouse gives: every setting of the operation, or a text. `None` if the tool draws none.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh before the operation.
    /// * `places` - What the line goes through.
    /// * `projection` - How the picture shows the mesh.
    pub fn drawn(
        &self,
        mesh: &EditMesh,
        places: &[Vec3],
        projection: &Projection,
    ) -> Option<Drawn> {
        let drawn = self.with_tool(|tool| tool.drawn(mesh, places, projection))??;
        let Drawn::Settings(found) = &drawn else {
            return Some(drawn);
        };
        let mut settings = self.choice.as_ref()?.settings(self.world, None)?;
        let found = found.as_object()?.iter();
        found.for_each(|(name, value)| set(&mut settings, name, value.clone()));
        Some(Drawn::Settings(settings))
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
        let operation = self.choice.as_ref()?.look.id();
        follow(self.world, operation, start, mesh, gesture).ok()
    }

    /// What the operation does to a mesh. `None` if it cannot be done.
    ///
    /// # Arguments
    ///
    /// * `settings` - Its settings.
    /// * `mesh` - The mesh.
    pub fn apply(&self, settings: &Value, mesh: &EditMesh) -> Option<Arc<EditMesh>> {
        let operation = self.choice.as_ref()?.look.id();
        apply(self.world, operation, settings, mesh).ok()
    }

    /// What the mouse gives to the operation, to read beside it.
    ///
    /// # Arguments
    ///
    /// * `settings` - The settings now.
    pub fn value(&self, settings: &Value) -> Option<String> {
        value(self.choice.as_ref()?, settings)
    }

    /// The edge that the operation slides along.
    ///
    /// # Arguments
    ///
    /// * `settings` - The settings now.
    /// * `mesh` - The mesh before the operation.
    pub fn on_edge(&self, settings: &Value, mesh: &EditMesh) -> Option<OnEdge> {
        on_edge(self.choice.as_ref()?, settings, mesh, &Affine3A::IDENTITY)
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
