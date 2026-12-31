use crate::actions::unknown;
use crate::colors::cover;
use crate::sculptor::Sculptor;
use crate::settings::SculptSettings;
use crate::target::Target;
use crate::whole::{Changed, Job, edited};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology};
use editor_api::egui::Ui;
use editor_api::ui_kit::tr;
use editor_api::{Action, ActionContext, ActionError, ActionLook, FieldLook, Prepared};
use engine_api::Task;
use engine_api::ecs::{Component, Entity};
use glam::{Vec3, Vec4};
use sculpt_editor_types::{SculptCommand, sculpt_commands};
use sculpt_types::{SculptEdit, SculptInput};

/// The most times that a command can be done at once.
const MOST_TIMES: u32 = 100;

/// Changes a whole sculpture at once: what is protected from the brushes, its groups of faces, its colors, or what is
/// put away. It can also take a part of it away, or copy it into another object.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "sculpt.change")]
pub struct ChangeSculpture {
    /// The mesh, or the last selected object. It must be one that can be edited.
    pub object: Option<Entity>,
    /// What to do. For the mask: `mask_all`, `mask_none`, `mask_invert`, `mask_smooth`, `mask_sharpen`, `mask_grow`,
    /// `mask_shrink`, `mask_more_contrast`, `mask_less_contrast`, or a new one from `mask_hollows`, `mask_borders`,
    /// `mask_group_borders`, `mask_random`, `mask_random_groups`, `mask_random_parts`, and `mask_color` that protects
    /// what has the color of `face`. A new group of faces from `group_mask`, `group_visible`, `group_selected`. The
    /// group of `face`: `group_grow`, `group_shrink`, and `group_fair` that makes the surface inside it as smooth as its
    /// border allows, or `group_fair_slopes` that also keeps where the surface goes at this border. All the groups again: `group_parts`, `group_borders`,
    /// `group_materials`, `group_normals`, `group_seams`, `group_creases`, `group_bevels`, `group_sharp`,
    /// `group_colors`. What is visible: `show_all`, `show_group`, `hide_group`, `show_others`, `hide_masked`,
    /// `show_more`, `show_less`. What takes a part of the mesh: `mask_extract` and `group_extract` copy it into another
    /// object, `mask_split` moves it there, `mask_slice` and `group_slice` remove it, and `mask_slice_closed` also closes the holes. For
    /// the colors: `colors_fill` covers what the mask leaves free with `color`, and `colors_none` uncovers it. They all
    /// start with `sculpt.`. Other plugins can add more.
    pub command: String,
    /// The face whose group counts, for what needs one. Without it, the last one that the user pointed at.
    pub face: Option<u32>,
    /// How many times to do it. A mask grows by one edge each time. What takes a part of the mesh is only done once.
    pub times: u32,
    /// Another number gives another result, for what is at random.
    pub seed: u32,
    /// How thick what is copied into another object is, in meters. 0 for only a surface. If the object is not scaled the
    /// same along each axis, it is so on average.
    pub thickness: f32,
    /// What a command lays if it adds a color, as red, green and blue on a screen, from 0 to 1. Without it, what the user chose.
    pub color: Option<Vec3>,
    /// How far from a color another one can be to count as the same, from 0 to 1.
    pub tolerance: f32,
}

/// What a command needs that the action finds first.
#[derive(Clone, Copy)]
struct Given {
    /// The one that the user points at.
    face: Option<u32>,
    /// The one of what is copied, in the mesh.
    thickness: f32,
    /// What covers the mesh, see [`cover`].
    color: Vec4,
}

impl Default for ChangeSculpture {
    fn default() -> Self {
        Self {
            object: None,
            command: "sculpt.mask_invert".to_owned(),
            face: None,
            times: 1,
            seed: 0,
            thickness: 0.1,
            color: None,
            tolerance: 0.2,
        }
    }
}

/// How the action is shown.
pub fn look() -> ActionLook<ChangeSculpture> {
    let times = FieldLook::new("times", "Times").limits(1.0, f64::from(MOST_TIMES));
    let thickness = FieldLook::new("thickness", "Thickness").limits(0.0, 1000.0);
    ActionLook::new("Change the sculpture")
        .field(times)
        .field(thickness)
        .field(FieldLook::new("tolerance", "Tolerance").limits(0.0, 1.0))
}

impl ChangeSculpture {
    /// A command for the selected object, done once.
    ///
    /// # Arguments
    ///
    /// * `command` - The command.
    /// * `face` - The one that the user points at, if there is one.
    pub fn new(command: &SculptCommand, face: Option<u32>) -> Self {
        Self {
            command: command.id.to_owned(),
            face,
            ..Self::default()
        }
    }

    /// The same, with what the user chose. What is at random is not the same each time.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where they ask for it.
    /// * `command` - The command.
    /// * `face` - The one that they point at, if there is one.
    /// * `settings` - What they chose.
    pub fn asked(
        ui: &Ui,
        command: &SculptCommand,
        face: Option<u32>,
        settings: &SculptSettings,
    ) -> Self {
        Self {
            thickness: settings.thickness,
            tolerance: settings.tolerance,
            seed: ui.ctx().cumulative_frame_nr() as u32,
            ..Self::new(command, face)
        }
    }

    /// What to change, and how.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What runs the action.
    fn target(&self, ctx: &ActionContext) -> Result<(Target, SculptCommand), ActionError> {
        ctx.check_stopped()?;
        let all = sculpt_commands(ctx.extensions);
        let Some(command) = all.iter().find(|command| command.id == self.command) else {
            let known: Vec<_> = all.iter().map(|command| command.id).collect();
            return Err(unknown(&self.command, &known));
        };
        let object = ctx.object(self.object)?;
        let target = Target::now(ctx.world, object)?;
        let count = target.mesh.count(Domain::Face);
        if self.face.is_some_and(|face| face as usize >= count) {
            return Err(ActionError::new(tr("The mesh does not have this face")));
        }
        Ok((target, *command))
    }

    /// The face to point at, if there is one.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What runs the action.
    /// * `target` - The mesh.
    fn pointed(&self, ctx: &ActionContext, target: &Target) -> Option<u32> {
        let sculptor = ctx.session.get::<Sculptor>();
        let last = || sculptor.and_then(|it| it.pointed(target.object));
        let face = self.face.or_else(last);
        face.filter(|face| (*face as usize) < target.mesh.count(Domain::Face))
    }

    /// The work to do.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What runs the action.
    ///
    /// # Errors
    ///
    /// Fails if the action cannot be done.
    fn job(&self, ctx: &ActionContext) -> Result<Job, ActionError> {
        let (target, command) = self.target(ctx)?;
        let face = self.pointed(ctx, &target);
        let action = self.clone();
        let given = Given {
            face,
            thickness: target.space.length(self.thickness),
            color: cover(self.color, ctx.session),
        };
        Ok(Job {
            target,
            label: command.label,
            work: Box::new(move |mesh, topology| action.changed(mesh, topology, command, given)),
        })
    }

    /// The mesh once it is changed. It stops early if the command cannot be done as many times.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `topology` - What is around each element of the mesh.
    /// * `command` - What to do.
    /// * `given` - What the command can need.
    ///
    /// # Errors
    ///
    /// Fails if the command cannot be done at all, with the reason, to translate.
    fn changed(
        &self,
        mesh: &EditMesh,
        topology: &Topology,
        command: SculptCommand,
        given: Given,
    ) -> Result<Changed, &'static str> {
        let mut mesh = mesh.clone();
        let mut object = None;
        let mut is_replaced = false;
        for time in 0..self.times {
            let edited = edited(&mut mesh, topology, |input| {
                let edit = (command.change)(&SculptInput {
                    face: given.face,
                    seed: self.seed,
                    thickness: given.thickness,
                    color: given.color,
                    tolerance: self.tolerance,
                    ..input
                })?;
                is_replaced = matches!(edit, SculptEdit::Mesh(_) | SculptEdit::Split { .. });
                Ok(edit)
            });
            match edited {
                Err(reason) if time == 0 => return Err(reason),
                Err(_) => break,
                Ok(piece) => object = piece,
            }
            if is_replaced {
                break;
            }
        }
        Ok(Changed { mesh, object })
    }
}

impl Action for ChangeSculpture {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        self.target(ctx).map(drop)
    }

    fn prepare(&self, ctx: &ActionContext) -> Option<Task<Prepared>> {
        let job = self.job(ctx).ok()?;
        Some(job.prepare(ctx, self.clone()))
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.job(ctx)?.finish(ctx, &self)
    }
}
