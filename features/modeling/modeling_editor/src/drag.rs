//! An operation whose settings follow the mouse until the user accepts them.

use crate::magnet::{Magnet, Stops};
use crate::motion::{End, Motion, in_mesh};
use crate::object_drag::Kind;
use crate::operation_handles::{pieces, value};
use crate::operations::{Choice, apply, follow, replace, set};
use crate::pick::{Cage, Picker};
use crate::state::Edited;
use crate::targets::{Sight, Targets};
use edit_mesh_types::{Domain, EditMesh};
use editor_api::egui::{Event, InputState, Key, KeyboardShortcut, Pos2, Ui};
use editor_api::{ActionSettings, WorldView};
use engine_api::ecs::Value;
use glam::{Affine3A, Vec3};
use mesh_tools_types::Selection;
use modeling_editor_types::{
    Carried, Cursor, Facing, HeldAxis, KeptSettings, Operate, Pivot, ReadyOperation, StartMotion,
    Switch, Target, active_place, chosen_axes,
};
use modeling_types::Gesture;
use scene_editor_types::{Projection, ToolContext};
use std::sync::Arc;

/// The setting that turns and resizes each piece of the selection from its own middle.
const EACH_ALONE: &str = "is_each_alone";

pub struct Drag {
    choice: Choice,
    /// As it was before. Its mesh is the one to go back to.
    edited: Edited,
    /// The mesh that the user sees now.
    shown: Arc<EditMesh>,
    /// Without what the mouse did.
    start: Value,
    settings: Value,
    /// Why the operation cannot be done now.
    error: Option<String>,
    motion: Motion,
    /// What gives the local axes.
    axes: Affine3A,
    aim: Aim,
    /// The point that the user chose to turn around, in the world, even for an operation that does not turn.
    pivot: Vec3,
    /// The last selected element, in the world.
    active: Option<Vec3>,
    /// What the movement can stop on, once it is looked for.
    targets: Option<Targets>,
}

/// For an operation that needs an edge.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Aim {
    None,
    /// The user moves over the edges to choose one, whose number goes in this setting.
    Choosing {
        setting: &'static str,
        edge: Option<u32>,
    },
    Chosen,
}

impl Drag {
    /// Starts an operation that follows the mouse. `None` if it cannot be done. The
    /// user is told why by the action, which fails too.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the tool can read and change.
    /// * `choice` - The operation, with its line in the menus.
    /// * `edited` - The mesh to change.
    /// * `settings` - The settings that the operation starts with.
    /// * `pointer` - Where the mouse is.
    /// * `selects` - The kind of the elements that the user selects.
    pub fn start(
        ctx: &mut ToolContext,
        choice: Choice,
        edited: Edited,
        mut settings: Value,
        pointer: Pos2,
        selects: Domain,
    ) -> Option<Self> {
        let facing = || Facing::of(&edited.mesh);
        let axes = chosen_axes(ctx, edited.object, &edited.place, Some(&facing));
        let cursor = ctx.session.get_or_default::<Cursor>().place;
        let cursor = edited.place.inverse().transform_point3(cursor);
        let pivot = *ctx.session.get_or_default::<Pivot>();
        if pivot == Pivot::Each {
            set(&mut settings, EACH_ALONE, true.into());
        }
        let pivot = pivot.in_mesh(&edited.mesh, selects, cursor);
        let center = match settings.get("center").is_some() {
            true => pivot,
            false => Selection::of(&edited.mesh).center(&edited.mesh),
        };
        let pivot = edited.place.transform_point3(pivot);
        let active = active_place(&edited.mesh, selects);
        let active = active.map(|active| edited.place.transform_point3(active));
        let center = edited.place.transform_point3(center);
        let aim = match choice.entry.target {
            Some(Target::Edge(setting)) => Aim::Choosing {
                setting,
                edge: None,
            },
            _ => Aim::None,
        };
        let mut drag = Self {
            shown: edited.mesh.clone(),
            choice,
            edited,
            start: settings.clone(),
            settings,
            error: None,
            motion: Motion::new(center, pointer),
            axes,
            aim,
            pivot,
            active,
            targets: None,
        };
        if aim == Aim::None {
            drag.update(ctx, drag.motion.still_gesture(ctx.projection), true);
        }
        match drag.error.take() {
            Some(_) => {
                drag.act(ctx);
                None
            }
            None => Some(drag),
        }
    }

    /// The same operation, for a handle that the user pressed.
    ///
    /// # Arguments
    ///
    /// * `asked` - What the handle does.
    /// * `pressed` - Where they pressed it.
    /// * `projection` - How the view shows the world.
    pub fn held_by(mut self, asked: &StartMotion, pressed: Pos2, projection: &Projection) -> Self {
        if asked.center.is_some() {
            set(&mut self.start, EACH_ALONE, false.into());
        }
        let motion = self.motion.held_by(asked);
        self.motion = motion.started_at(pressed, projection);
        self
    }

    /// The same operation, for a tool that the user drags: it ends when they release the mouse. One that needs
    /// an edge takes the one where they pressed. `None` if there is none.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the tool can read and change.
    /// * `cage` - What finds the edges under the mouse.
    /// * `sees_through` - Whether what is behind the mesh can be chosen.
    /// * `pressed` - Where the user pressed the mouse.
    pub fn held_from(
        mut self,
        ctx: &mut ToolContext,
        cage: &mut Cage,
        sees_through: bool,
        pressed: Pos2,
    ) -> Option<Self> {
        if let Aim::Choosing { setting, .. } = self.aim {
            let picker = Picker::new(cage, &self.edited, ctx.projection, sees_through);
            let edge = picker.at(Domain::Edge, pressed)?;
            set(&mut self.start, setting, edge.into());
            self.motion.restart(self.edited.edge_center(edge));
            self.aim = Aim::Chosen;
            self.update(ctx, self.motion.still_gesture(ctx.projection), true);
        }
        let asked = StartMotion {
            operation: self.choice.look.id(),
            center: None,
            limit: None,
            is_straight: false,
        };
        Some(self.held_by(&asked, pressed, ctx.projection))
    }

    /// Follows the mouse. Returns what goes on, until the user accepts it or gives up. What
    /// cannot be done now cannot be accepted. It also ends when something else changes the
    /// mesh, such as an undo.
    ///
    /// Some operations start by choosing an edge, and others make elements that follow the mouse. If the
    /// user gives up then, the operation is still done, as if the mouse had not moved since.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `ctx` - What the tool can read and change.
    /// * `cage` - What finds the edges under the mouse.
    /// * `sees_through` - Whether what is behind the mesh can be chosen.
    /// * `stops` - What to stop on. `None` to move freely.
    /// * `is_local` - Whether the first axis that the user holds to is a local one.
    pub fn follow(
        mut self,
        ui: &Ui,
        ctx: &mut ToolContext,
        cage: &mut Cage,
        sees_through: bool,
        stops: Option<Stops>,
        is_local: bool,
    ) -> Followed {
        let current = Edited::of(ctx.world, self.edited.object);
        let current = current.filter(|current| Arc::ptr_eq(&current.mesh, &self.shown));
        let Some(current) = current else {
            return Followed::Ended;
        };
        self.edited.place = current.place;
        let (axes, motion) = (&self.axes, &mut self.motion);
        let mut end = ui.input(|input| motion.follow(input, ctx.projection, axes, is_local));
        let is_switched = ui.input(|input| self.switch(input));
        let gives_up = end == Some(End::Cancel);
        if matches!(self.aim, Aim::Choosing { .. }) {
            end = self.choose_edge(ctx, cage, sees_through, end);
        } else {
            let gesture = match end {
                Some(End::Cancel) if self.stays() => {
                    end = Some(End::Accept);
                    self.motion.no_gesture(ctx.projection)
                }
                _ => {
                    let steps = stops.map(|stops| stops.steps);
                    let gesture = self.motion.gesture(ctx.projection, &self.axes, steps);
                    self.stopped(ctx, gesture, stops, sees_through)
                }
            };
            self.update(ctx, gesture, is_switched);
        }
        if end.is_none() && !matches!(self.aim, Aim::Choosing { .. }) {
            self.motion.keep_inside(ui, ctx.view.rect);
        }
        match end {
            None => Followed::GoesOn(self),
            Some(End::Accept) if self.error.is_some() && !gives_up && !self.motion.is_held() => {
                Followed::GoesOn(self)
            }
            Some(_) if self.error.is_some() || end == Some(End::Cancel) => {
                let has_handles = self.choice.entry.handle.is_some();
                let is_click = has_handles && self.motion.is_click() && !is_stopped(ui);
                let pressed = self.motion.start();
                let before = self.give_up();
                match is_click {
                    true => Followed::Clicked(before, pressed),
                    false => Followed::Ended,
                }
            }
            Some(_) => {
                self.accept(ctx);
                Followed::Ended
            }
        }
    }

    /// Whether what the operation made stays once the user gives up. A handle that they release where they
    /// pressed it makes nothing.
    fn stays(&self) -> bool {
        self.aim == Aim::Chosen || (self.makes_copy() && !self.motion.is_held())
    }

    /// Whether the operation makes the elements that follow the mouse.
    fn makes_copy(&self) -> bool {
        self.choice.entry.carried == Some(Carried::Copy)
    }

    /// Changes the settings whose keys are pressed. Returns whether there is one.
    ///
    /// # Arguments
    ///
    /// * `input` - What the user did.
    fn switch(&mut self, input: &InputState) -> bool {
        let keys = input.events.iter().filter_map(|event| match event {
            Event::Key {
                key,
                pressed: true,
                repeat: false,
                modifiers,
                ..
            } if !modifiers.any() => Some(*key),
            _ => None,
        });
        let keys: Vec<_> = keys.collect();
        let is_pressed = |switch: &&Switch| switch.key().is_some_and(|key| keys.contains(&key));
        let pressed = self.choice.entry.switches.iter().filter(is_pressed);
        let pressed: Vec<_> = pressed.collect();
        for switch in &pressed {
            switch.turn(&mut self.start, &self.choice.look.settings.fields);
        }
        !pressed.is_empty()
    }

    /// The same gesture, which ends on what is under the mouse if the magnet finds something.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where the user works.
    /// * `gesture` - The gesture, in the world.
    /// * `stops` - What to stop on.
    /// * `sees_through` - Whether what is behind a mesh can be found.
    fn stopped(
        &mut self,
        ctx: &ToolContext,
        gesture: Gesture,
        stops: Option<Stops>,
        sees_through: bool,
    ) -> Gesture {
        let magnet = stops.map(|stops| stops.magnet);
        let magnet = magnet.filter(Magnet::finds_meshes);
        let Some((magnet, carried)) = magnet.zip(self.choice.entry.carried) else {
            self.targets.iter_mut().for_each(Targets::let_go);
            return gesture;
        };
        let targets = self.targets.get_or_insert_with(|| {
            Targets::of_mesh(ctx.world, &self.edited, carried, self.pivot, self.active)
        });
        let sight = Sight {
            world: ctx.world,
            projection: ctx.projection,
            sees_through,
            pointer: self.motion.pointer_in_view(),
        };
        targets.stop(gesture, &magnet, sight)
    }

    /// What the movement stops on, in the world. `None` if it follows the mouse.
    pub fn target(&self) -> Option<Vec3> {
        self.targets.as_ref()?.found()
    }

    /// Shows the operation on the edge that is under the mouse, until the user clicks it. Then the
    /// mouse changes the settings. Returns how the operation ends, if it does.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the tool can read and change.
    /// * `cage` - What finds the edges under the mouse.
    /// * `sees_through` - Whether what is behind the mesh can be chosen.
    /// * `end` - What the user asks for, if they click or press a key.
    fn choose_edge(
        &mut self,
        ctx: &mut ToolContext,
        cage: &mut Cage,
        sees_through: bool,
        mut end: Option<End>,
    ) -> Option<End> {
        let Aim::Choosing { setting, edge } = &mut self.aim else {
            return end;
        };
        let picker = Picker::new(cage, &self.edited, ctx.projection, sees_through);
        let found = picker.at(Domain::Edge, self.motion.pointer());
        let is_new = found != *edge;
        *edge = found;
        if let Some(found) = found {
            set(&mut self.start, setting, found.into());
        }
        if end == Some(End::Accept) {
            end = None;
            if let Some(center) = found.map(|edge| self.edited.edge_center(edge)) {
                self.motion.restart(center);
                self.aim = Aim::Chosen;
            }
        }
        match found {
            Some(_) => {
                self.update(ctx, self.motion.still_gesture(ctx.projection), is_new);
            }
            None => self.shown = self.edited.mesh.clone(),
        }
        end
    }

    /// Shows what the operation does with a gesture. If it fails, the error is kept,
    /// and the last mesh stays on the screen.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the tool can read and change.
    /// * `gesture` - The gesture, in the world.
    /// * `is_new` - Whether the operation starts from other settings, and must be done again.
    fn update(&mut self, ctx: &mut ToolContext, gesture: Gesture, is_new: bool) {
        let gesture = in_mesh(gesture, &self.edited.place);
        let (id, mesh) = (self.choice.look.id(), &self.edited.mesh);
        let settings = follow(ctx.world, id, &self.start, mesh, &gesture);
        let result = settings.and_then(|settings| {
            if settings == self.settings && !is_new && self.error.is_none() {
                return Ok(None);
            }
            let result = apply(ctx.world, id, &settings, mesh)?;
            self.settings = settings;
            Ok(Some(result))
        });
        match result {
            Ok(result) => {
                self.error = None;
                if let Some(result) = result {
                    self.shown = result;
                }
            }
            Err(error) => self.error = Some(error),
        }
    }

    /// Shows the result in place of the mesh of the file, until the next frame. The editor takes it back by
    /// itself once the operation ends, and before anything else uses the mesh.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the tool can read and change.
    pub fn show(&self, ctx: &mut ToolContext) {
        if !Arc::ptr_eq(&self.shown, &self.edited.mesh) {
            ctx.commands
                .hold(replace(&self.edited.path, self.shown.clone()));
        }
    }

    /// Does what the user sees, from the mesh as it was.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where the user works.
    fn accept(self, ctx: &mut ToolContext) {
        let kept = ctx.session.get_or_default::<KeptSettings>();
        kept.keep(&self.settings, &self.choice.look.kept);
        ctx.session.insert(ReadyOperation {
            action: self.action(),
            mesh: self.edited.mesh.clone(),
            base: self.edited.mesh.clone(),
            result: Ok(self.shown.clone()),
        });
        self.act(ctx);
    }

    /// The operation with its settings.
    fn action(&self) -> Operate {
        Operate {
            object: Some(self.edited.object),
            kind: self.choice.look.id().to_owned(),
            settings: ActionSettings(self.settings.clone()),
            ..Operate::default()
        }
    }

    /// Asks for the operation.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where the user works.
    fn act(&self, ctx: &mut ToolContext) {
        ctx.commands.act(&self.action());
    }

    /// The same operation, held to an axis.
    ///
    /// # Arguments
    ///
    /// * `limit` - The axis. `None` to go anywhere.
    pub fn held_to(mut self, limit: Option<HeldAxis>) -> Self {
        self.motion = self.motion.held_to(limit);
        self
    }

    /// Whether the user can move, turn or resize the same elements in place of what they do. They cannot if
    /// something else changed the mesh.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    pub fn can_turn_into_motion(&self, world: WorldView) -> bool {
        let current = Edited::of(world, self.edited.object);
        let is_motion = Kind::of(self.choice.look.id()).is_some();
        let is_shown = current.is_some_and(|current| Arc::ptr_eq(&current.mesh, &self.shown));
        is_shown && !self.motion.is_held() && (is_motion || self.makes_copy())
    }

    /// Ends for another motion of the same elements. Those that the operation made stay, and the others go
    /// back where they were.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the tool can read and change.
    pub fn make_way(mut self, ctx: &mut ToolContext) {
        if self.makes_copy() {
            self.update(ctx, self.motion.no_gesture(ctx.projection), false);
        }
        if self.makes_copy() && self.error.is_none() {
            self.accept(ctx);
        }
    }

    /// The keys that start another operation in place of this one, if there is one.
    pub fn again(&self) -> &[KeyboardShortcut] {
        match self.choice.entry.again.is_empty() {
            true => &[],
            false => &self.choice.entry.shortcuts,
        }
    }

    /// The mesh as it was before, with the operations to try in place of this one.
    pub fn next(&self) -> (&EditMesh, &'static [&'static str]) {
        (&self.edited.mesh, self.choice.entry.again)
    }

    /// Ends without a change. Returns the mesh as it was.
    pub fn give_up(self) -> Edited {
        self.edited
    }

    /// What the mouse gives now, to read beside it. It is only how many cuts there are until the user chooses the
    /// edge.
    ///
    /// # Errors
    ///
    /// Why the operation cannot be done.
    pub fn value(&self) -> Result<Option<String>, &str> {
        match (&self.error, self.aim) {
            (Some(error), _) => Err(error),
            (None, Aim::Choosing { edge, .. }) => Ok(edge.and_then(|_| pieces(&self.settings))),
            (None, _) => Ok(value(&self.choice, &self.settings)),
        }
    }

    /// The operation, with its line in the menus.
    pub fn choice(&self) -> &Choice {
        &self.choice
    }

    /// The settings that the mouse gives now.
    pub fn settings(&self) -> &Value {
        &self.settings
    }

    /// The mesh as it was before.
    pub fn before(&self) -> &Edited {
        &self.edited
    }

    /// How the mouse moved.
    pub fn motion(&self) -> &Motion {
        &self.motion
    }

    /// What gives the local axes.
    pub fn axes(&self) -> &Affine3A {
        &self.axes
    }
}

/// What comes after a frame of an operation.
#[expect(clippy::large_enum_variant, reason = "there is only one at a time")]
pub enum Followed {
    GoesOn(Drag),
    /// The user accepted it, or gave up.
    Ended,
    /// The user only clicked on a handle, there. The mesh is as it was before.
    Clicked(Edited, Pos2),
}

/// Whether the user gives up with a key or with the right button.
///
/// # Arguments
///
/// * `ui` - The view.
fn is_stopped(ui: &Ui) -> bool {
    ui.input(|input| input.key_pressed(Key::Escape) || input.pointer.secondary_pressed())
}
