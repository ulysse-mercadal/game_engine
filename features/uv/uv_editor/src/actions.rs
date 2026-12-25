//! What the user and AIs can do to texture coordinates.

use crate::changes::{Change, EDIT, SELECT};
use crate::shape::{Edited, Shape};
use bevy_reflect::Reflect;
use edit_mesh_types::{EditMesh, ReplaceMesh};
use editor_api::ui_kit::tr;
use editor_api::{Action, ActionContext, ActionError, ActionLook, EditorRegistrar};
use engine_api::ecs::{Component, Entity};
use glam::Vec2;
use serde_json::json;

/// Adds all of them.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    registrar.action(ActionLook::<ReadUvs>::new("Read the texture coordinates"));
    registrar.action(ActionLook::<SelectUvs>::new("Select texture coordinates"));
    registrar.action(ActionLook::<EditUvs>::new("Edit texture coordinates"));
    registrar.action(ActionLook::<PlaceUvs>::new("Move texture coordinates"));
}

/// Gives the points of the texture coordinates of a mesh, and changes nothing. A point is a corner of
/// one or several faces that are together on the image. The answer has the `places` of the points, and
/// the positions of the points that are `selected` and `pinned`. On an image, 0, 0 is the top left
/// and 1, 1 the bottom right.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "uv.read")]
pub struct ReadUvs {
    /// What has the mesh, or the last selected object.
    pub object: Option<Entity>,
}

impl Action for ReadUvs {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        edited_of(ctx, self.object).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let (_, shape) = shape_of(ctx, self.object)?;
        let positions = |points: &[bool]| {
            let points = points.iter().enumerate();
            let points = points.filter_map(|(index, is_in)| is_in.then_some(index));
            points.collect::<Vec<_>>()
        };
        ctx.answer = json!({
            "places": shape.points.places,
            "selected": positions(&shape.selected),
            "pinned": positions(&shape.pinned),
        });
        Ok(())
    }
}

/// Selects points of texture coordinates, for the next changes. Without any setting, selects
/// nothing.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "uv.select")]
pub struct SelectUvs {
    /// What has the mesh, or the last selected object.
    pub object: Option<Entity>,
    /// The positions of the points, from 0, as `uv.read` gives them.
    pub points: Vec<u32>,
    /// How to start instead of with nothing.
    pub from: SelectFrom,
    /// Selects everything that is joined to those too.
    pub whole_islands: bool,
}

/// What a selection starts with.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SelectFrom {
    /// Only the points that are given.
    #[default]
    Nothing,
    /// Every point.
    Everything,
    /// What is selected now.
    Current,
    /// What is not selected now.
    Opposite,
}

impl Action for SelectUvs {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        edited_of(ctx, self.object).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let (path, shape) = shape_of(ctx, self.object)?;
        check_points(&shape, &self.points)?;
        let old = &shape.selected;
        let mut selected: Vec<_> = match self.from {
            SelectFrom::Nothing => vec![false; old.len()],
            SelectFrom::Everything => vec![true; old.len()],
            SelectFrom::Current => old.clone(),
            SelectFrom::Opposite => old.iter().map(|is_in| !is_in).collect(),
        };
        for point in &self.points {
            selected[*point as usize] = true;
        }
        if self.whole_islands {
            selected = shape.points.linked(&shape.mesh, &shape.topology, &selected);
        }
        replace(ctx, path, "Select", shape.with_selected(&selected));
        Ok(())
    }
}

/// Changes the selected points of texture coordinates at once: joins, aligns, flips or pins them.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "uv.edit")]
pub struct EditUvs {
    /// What has the mesh, or the last selected object.
    pub object: Option<Entity>,
    /// What to do to them.
    pub change: Change,
}

impl Action for EditUvs {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        edited_of(ctx, self.object).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let (path, shape) = shape_of(ctx, self.object)?;
        let mut looks = SELECT.iter().chain(EDIT);
        let look = looks.find(|look| look.change == self.change);
        let label = look.map_or("Edit", |look| look.label);
        replace(ctx, path, label, self.change.apply(&shape));
        Ok(())
    }
}

/// Moves, turns and resizes the selected points of texture coordinates, or puts points at exact
/// places.
#[derive(Component, Reflect, Clone, Debug)]
#[component(id = "uv.move")]
pub struct PlaceUvs {
    /// What has the mesh, or the last selected object.
    pub object: Option<Entity>,
    /// Points to move instead of the selected ones: their positions, from 0.
    pub points: Vec<u32>,
    /// Where each of these points goes. Then nothing else does anything.
    pub places: Vec<Vec2>,
    /// How far they go, as a part of the image. To the right, then to the bottom.
    pub by: Vec2,
    /// How much they turn, in degrees, on the image as it is shown.
    pub angle: f32,
    /// What multiplies their size, across then down.
    pub scale: Vec2,
    /// What they turn and grow around, or their middle.
    pub center: Option<Vec2>,
}

impl Default for PlaceUvs {
    fn default() -> Self {
        Self {
            object: None,
            points: Vec::new(),
            places: Vec::new(),
            by: Vec2::ZERO,
            angle: 0.0,
            scale: Vec2::ONE,
            center: None,
        }
    }
}

impl Action for PlaceUvs {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        edited_of(ctx, self.object)?;
        if !self.places.is_empty() && self.places.len() != self.points.len() {
            let text = tr("There must be as many places as points");
            return Err(ActionError::new(text));
        }
        Ok(())
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let size = edited_of(ctx, self.object)?.size(ctx.world);
        let (path, shape) = shape_of(ctx, self.object)?;
        check_points(&shape, &self.points)?;
        if self.points.is_empty() && !shape.selected.contains(&true) {
            return Err(ActionError::new(tr("No point is selected")));
        }
        let label = match (self.angle != 0.0, self.scale != Vec2::ONE) {
            (true, _) => "Turn",
            (_, true) => "Resize",
            _ => "Move",
        };
        let places = self.places_in(&shape, size);
        let mesh = (places != shape.points.places).then(|| shape.with_places(&places));
        replace(ctx, path, label, mesh);
        Ok(())
    }
}

impl PlaceUvs {
    /// Where all the points of a mesh go.
    ///
    /// # Arguments
    ///
    /// * `shape` - Its points.
    /// * `size` - The one of the image, in pixels: things keep their shape when they turn.
    pub fn places_in(&self, shape: &Shape, size: Vec2) -> Vec<Vec2> {
        let mut places = shape.points.places.clone();
        if !self.places.is_empty() {
            for (point, place) in self.points.iter().zip(&self.places) {
                places[*point as usize] = *place;
            }
            return places;
        }
        let selected = shape.selected.iter().enumerate();
        let selected = selected.filter_map(|(index, is_in)| is_in.then_some(index));
        let moved: Vec<_> = match self.points.is_empty() {
            true => selected.collect(),
            false => self.points.iter().map(|point| *point as usize).collect(),
        };
        let low = moved.iter().map(|index| places[*index]).reduce(Vec2::min);
        let high = moved.iter().map(|index| places[*index]).reduce(Vec2::max);
        let middle = (low.unwrap_or_default() + high.unwrap_or_default()) / 2.0;
        let center = self.center.unwrap_or(middle) * size;
        let turn = Vec2::from_angle(self.angle.to_radians());
        for index in moved {
            let from_center = (places[index] * size - center) * self.scale;
            places[index] = (center + turn.rotate(from_center)) / size + self.by;
        }
        places
    }
}

/// The mesh of an object, that has texture coordinates. This is fast, unlike [`shape_of`].
///
/// # Arguments
///
/// * `ctx` - What runs the action.
/// * `object` - The one of the settings.
fn edited_of(ctx: &ActionContext, object: Option<Entity>) -> Result<Edited, ActionError> {
    ctx.check_stopped()?;
    let edited = Edited::of(ctx.world, ctx.object(object)?);
    let no_mesh = || ActionError::new(tr("Select an object whose mesh can be edited."));
    let edited = edited.ok_or_else(no_mesh)?;
    match edited.mesh.drawn_uv() {
        Some(_) => Ok(edited),
        None => Err(no_map()),
    }
}

/// The texture coordinates of an object, with the path of its mesh.
///
/// # Arguments
///
/// * `ctx` - What runs the action.
/// * `object` - The one of the settings.
fn shape_of(ctx: &ActionContext, object: Option<Entity>) -> Result<(String, Shape), ActionError> {
    let edited = edited_of(ctx, object)?;
    let shape = Shape::new(edited.mesh);
    Ok((edited.path, shape.ok_or_else(no_map)?))
}

/// Tells that a mesh cannot be edited on an image.
fn no_map() -> ActionError {
    ActionError::new(tr("The mesh has no texture coordinates. Unfold it first."))
}

/// Refuses points that the mesh does not have.
///
/// # Arguments
///
/// * `shape` - The mesh.
/// * `points` - Their positions, from 0.
fn check_points(shape: &Shape, points: &[u32]) -> Result<(), ActionError> {
    let count = shape.points.places.len();
    match points.iter().all(|point| (*point as usize) < count) {
        true => Ok(()),
        false => Err(ActionError::new(tr("The mesh has fewer points"))),
    }
}

/// Changes the mesh. Does nothing without a new one.
///
/// # Arguments
///
/// * `ctx` - What runs the action.
/// * `path` - The file of the mesh.
/// * `label` - What the user reads, in English.
/// * `mesh` - The new mesh.
fn replace(ctx: &mut ActionContext, path: String, label: &'static str, mesh: Option<EditMesh>) {
    if let Some(mesh) = mesh {
        ctx.commands.run(tr(label), ReplaceMesh::new(&path, mesh));
    }
}
