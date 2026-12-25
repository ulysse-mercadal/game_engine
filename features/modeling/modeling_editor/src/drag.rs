//! An operation whose settings follow the mouse until the user accepts them.

use crate::motion::{End, Motion, in_mesh};
use crate::operations::{Choice, apply, follow, replace, set};
use crate::pick::{Cage, Picker};
use crate::state::Edited;
use edit_mesh_types::{Domain, EditMesh};
use editor_api::ActionSettings;
use editor_api::egui::{Pos2, Ui};
use engine_api::ecs::Value;
use glam::Affine3A;
use mesh_tools_types::Selection;
use modeling_editor_types::{KeptSettings, Operate, ReadyOperation, Target};
use modeling_types::Gesture;
use scene_editor_types::{Snap, ToolContext};
use std::sync::Arc;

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
    aim: Aim,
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
    /// `None` if the operation cannot be done. The user is told why by the action, which fails too.
    pub fn start(
        ctx: &mut ToolContext,
        choice: Choice,
        edited: Edited,
        settings: Value,
        pointer: Pos2,
    ) -> Option<Self> {
        let center = Selection::of(&edited.mesh).center(&edited.mesh);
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
            aim,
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

    /// Follows the mouse. Returns what goes on, until the user accepts it or gives up. What cannot
    /// be done now cannot be accepted.
    pub fn follow(
        mut self,
        ui: &Ui,
        ctx: &mut ToolContext,
        cage: &mut Cage,
        sees_through: bool,
        steps: Option<Snap>,
        is_local: bool,
    ) -> Followed {
        let current = Edited::of(ctx.world, self.edited.object);
        let current = current.filter(|current| Arc::ptr_eq(&current.mesh, &self.shown));
        let Some(current) = current else {
            // Something else changed the mesh, such as an undo.
            return Followed::Ended;
        };
        self.edited.place = current.place;
        let mut end = ui.input(|input| self.motion.follow(input, ctx.projection, is_local));
        let gives_up = end == Some(End::Cancel);
        if let Aim::Choosing { setting, edge } = &mut self.aim {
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
                None => self.show(ctx, self.edited.mesh.clone()),
            }
        } else {
            let gesture = match end {
                // The line that was chosen stays, in the middle.
                Some(End::Cancel) if self.aim == Aim::Chosen => {
                    end = Some(End::Accept);
                    self.motion.still_gesture(ctx.projection)
                }
                _ => self
                    .motion
                    .gesture(ctx.projection, &self.edited.place, steps),
            };
            self.update(ctx, gesture, false);
        }
        match end {
            None => Followed::GoesOn(self),
            Some(End::Accept) if self.error.is_some() && !gives_up => Followed::GoesOn(self),
            Some(_) if self.error.is_some() || end == Some(End::Cancel) => {
                self.take_back(ctx);
                Followed::Ended
            }
            Some(_) => {
                self.accept(ctx);
                Followed::Ended
            }
        }
    }

    /// Shows what the operation does with a gesture of the world.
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
                    self.show(ctx, result);
                }
            }
            Err(error) => self.error = Some(error),
        }
    }

    fn show(&mut self, ctx: &mut ToolContext, mesh: Arc<EditMesh>) {
        if !Arc::ptr_eq(&mesh, &self.shown) {
            ctx.commands
                .preview(replace(&self.edited.path, mesh.clone()));
            self.shown = mesh;
        }
    }

    fn take_back(&mut self, ctx: &mut ToolContext) {
        self.show(ctx, self.edited.mesh.clone());
    }

    /// Does what the user sees, from the mesh as it was.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where the user works.
    fn accept(mut self, ctx: &mut ToolContext) {
        let result = self.shown.clone();
        self.take_back(ctx);
        let kept = ctx.session.get_or_default::<KeptSettings>();
        kept.keep(&self.settings, &self.choice.look.kept);
        ctx.session.insert(ReadyOperation {
            action: self.action(),
            mesh: self.edited.mesh.clone(),
            base: self.edited.mesh.clone(),
            result: Ok(result),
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

    pub fn label(&self) -> &'static str {
        self.choice.entry.label
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn motion(&self) -> &Motion {
        &self.motion
    }

    pub fn place(&self) -> &Affine3A {
        &self.edited.place
    }
}

/// What comes after a frame of an operation.
#[expect(clippy::large_enum_variant, reason = "there is only one at a time")]
pub enum Followed {
    GoesOn(Drag),
    /// The user accepted it, or gave up.
    Ended,
}
