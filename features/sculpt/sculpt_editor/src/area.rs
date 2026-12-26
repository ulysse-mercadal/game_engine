use crate::actions::unknown;
use crate::symmetry_panel;
use crate::target::Target;
use crate::texture::View;
use crate::whole::{Changed, Job, edited};
use bevy_reflect::Reflect;
use edit_mesh_types::{EditMesh, Topology};
use editor_api::ui_kit::{tr, tr_with};
use editor_api::{Action, ActionContext, ActionError, ActionLook, Prepared};
use engine_api::Task;
use engine_api::ecs::{Component, Entity};
use glam::{Vec2, Vec3};
use sculpt_editor_types::{AreaShape, AreaTool, area_tools};
use sculpt_types::{Area, AreaInput, AreaStart, Outline, SculptSymmetry};
use std::sync::Arc;

/// Does something to the part of a sculpture that is behind an outline, such as protecting it. It goes through the whole
/// mesh, however far its surface is.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "sculpt.area")]
pub struct SculptArea {
    /// The mesh, or the last selected object. It must be one that can be edited.
    pub object: Option<Entity>,
    /// What to do: `sculpt.area_mask` protects, `sculpt.area_hide` puts faces away, `sculpt.area_group` puts them in a new
    /// group, `sculpt.area_trim` cuts the volume or adds it to the mesh, and `sculpt.area_flatten` lays what is beside a
    /// line on it. Other plugins can add more.
    pub tool: String,
    /// The outline, in the world, in order. Two points make a line, and what is on its right counts. More points go
    /// around what counts.
    pub outline: Vec<Vec3>,
    /// How the user sees the outline.
    pub view: View,
    /// For a line, leaves out what is beyond its ends. Otherwise it goes on without an end.
    pub is_limited: bool,
    /// Takes what is out of the outline instead. For a line, what is on its left.
    pub is_outside: bool,
    /// Leaves out what does not face the user. A tool that works on the volume, such as `sculpt.area_trim`, ignores it.
    pub is_front_only: bool,
    /// Does the opposite: frees, shows again, takes out of the groups, or adds instead of cutting.
    pub is_opposite: bool,
    /// A place on the surface, in the world, for a tool that follows the surface there or only works around it.
    pub start: Option<AreaStart>,
    /// What to choose for each option of the tool, in the order of its panel: the number of the choice, from 0. The first
    /// one is taken for those that are left out. A wrong number is answered with the names of the choices.
    pub options: Vec<u32>,
    /// Where else the same is done. Only its mirrors and its copies count.
    pub symmetry: SculptSymmetry,
}

impl Default for SculptArea {
    fn default() -> Self {
        Self {
            object: None,
            tool: "sculpt.area_mask".to_owned(),
            outline: Vec::new(),
            view: View::default(),
            is_limited: false,
            is_outside: false,
            is_front_only: false,
            is_opposite: false,
            start: None,
            options: Vec::new(),
            symmetry: SculptSymmetry::NONE,
        }
    }
}

/// How the action is shown.
pub fn look() -> ActionLook<SculptArea> {
    ActionLook::new("Change an area").field(symmetry_panel::look())
}

impl SculptArea {
    /// The tool, and what it is used on.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What runs the action.
    ///
    /// # Errors
    ///
    /// Fails if there is no such tool, if it cannot use the outline, or if nothing can be sculpted.
    fn target(&self, ctx: &ActionContext) -> Result<(Target, AreaTool), ActionError> {
        ctx.check_stopped()?;
        let all = area_tools(ctx.extensions);
        let Some(tool) = all.iter().find(|tool| tool.id == self.tool) else {
            let known: Vec<_> = all.iter().map(|tool| tool.id).collect();
            return Err(unknown(&self.tool, &known));
        };
        let has_line = tool.shapes.contains(&AreaShape::Line);
        let has_loop = tool.shapes.iter().any(|shape| *shape != AreaShape::Line);
        match self.outline.len() {
            0 | 1 => {
                return Err(ActionError::new(tr(
                    "The outline needs at least two points",
                )));
            }
            2 if !has_line => return Err(ActionError::new(tr("This tool does not use a line"))),
            3.. if !has_loop => return Err(ActionError::new(tr("This tool only uses a line"))),
            _ => {}
        }
        let options = self.options.iter().zip(tool.options);
        for (chosen, option) in options {
            if *chosen as usize >= option.choices.len() {
                let choices = option.choices.iter().enumerate();
                let choices = choices.map(|(index, name)| format!("{index} {}", tr(name)));
                let choices = choices.collect::<Vec<_>>().join(", ");
                return Err(ActionError::new(tr_with(
                    "The option `{name}` is one of: {choices}",
                    &[("name", &tr(option.label)), ("choices", &choices)],
                )));
            }
        }
        let object = ctx.object(self.object)?;
        let target = Target::find(ctx.world, Some(object));
        let target = target.map_err(|missing| ActionError::new(missing.help()))?;
        Ok((target, *tool))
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
        let (target, tool) = self.target(ctx)?;
        let camera = self.view.camera(&target.space);
        let to_mesh = target.space.to_world.inverse();
        let points = self.outline.iter().map(|point| {
            let seen = camera.to_eye * to_mesh;
            let seen = seen.transform_point3(*point);
            match camera.is_flat {
                true => Some(seen.truncate()),
                false => (seen.z < 0.0).then(|| seen.truncate() / -seen.z),
            }
        });
        let Some(points) = points.collect::<Option<Vec<Vec2>>>() else {
            return Err(ActionError::new(tr(
                "The user does not see all the outline",
            )));
        };
        let outline = match points[..] {
            [start, end] => Outline::Line {
                ends: match self.is_outside {
                    true => [end, start],
                    false => [start, end],
                },
                is_limited: self.is_limited,
            },
            _ => Outline::Loop(points),
        };
        let mut area = Area::new(outline, camera, &self.symmetry);
        area.is_outside = self.is_outside;
        area.is_front_only = self.is_front_only;
        let is_opposite = self.is_opposite && tool.has_opposite;
        let start = self.start.map(|start| AreaStart {
            place: to_mesh.transform_point3(start.place),
            normal: target.space.normal(start.normal),
            ..start
        });
        let options: Vec<_> = self.options.iter().map(|it| *it as usize).collect();
        let work = move |mesh: &Arc<EditMesh>, topology: &Arc<Topology>| {
            let mut mesh = EditMesh::clone(mesh);
            let object = edited(&mut mesh, topology, |sculpture| {
                (tool.change)(&AreaInput {
                    sculpture,
                    area: &area,
                    is_opposite,
                    start,
                    options: &options,
                })
            })?;
            Ok(Changed { mesh, object })
        };
        Ok(Job {
            target,
            label: tool.label,
            work: Box::new(work),
        })
    }
}

impl Action for SculptArea {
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
