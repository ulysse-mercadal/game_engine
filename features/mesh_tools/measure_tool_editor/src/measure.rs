use crate::lessons;
use crate::ruler::{HeldPart, Part, Ruler, Rulers};
use edit_mesh_types::EditMesh;
use editor_api::egui::{Key, KeyboardShortcut, Modifiers, Pos2, Ui};
use editor_api::ui_kit::{Icon, tr};
use engine_api::ResourceMap;
use glam::Vec3;
use modeling_editor_types::{
    Drawn, MeshInView, MeshTool, MeshToolContext, MeshToolLook, Sketch, ToolStep, readable_length,
    sections,
};
use scene_editor_types::{Projection, ToolContext};

/// Lays rulers in the view. The user drags for a new one, or moves the ends of another one. Its middle
/// bends it, to read an angle.
pub struct MeasureTool;

impl MeshTool for MeasureTool {
    fn look(&self) -> MeshToolLook {
        MeshToolLook::new(
            "measure_tool.measure",
            "Measure",
            Icon::Measure,
            &sections::MEASURE,
            10,
        )
        .taught_by(lessons::MEASURE)
    }

    fn drawn(&self, _: &EditMesh, places: &[Vec3], _: &Projection) -> Option<Drawn> {
        let ruler = Ruler {
            ends: [*places.first()?, *places.last()?],
            bend: None,
        };
        Some(Drawn::Text(ruler.text()))
    }

    /// The rulers stay for the next time.
    fn leave(&self, session: &mut ResourceMap) {
        session.get_or_default::<Rulers>().held = None;
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut MeshToolContext) -> ToolStep {
        let help = tr(
            "Drag to measure, from a corner to another. Drag the middle for an angle, Delete removes.",
        );
        ctx.hint(ui, tr("Measure"), help);
        let mut rulers = ctx.tool.session.get_or_default::<Rulers>().clone();
        let pointer = ui.input(|input| input.pointer.latest_pos());
        let step = match pointer {
            Some(pointer) if rulers.held.is_some() => follow(ui, ctx, &mut rulers, pointer),
            _ => wait(ui, ctx, &mut rulers),
        };
        show(ui, ctx.tool, &rulers);
        ctx.tool.session.insert(rulers);
        step
    }
}

/// Moves what the user holds until they release the mouse. A click only chooses the ruler.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - Where the user works.
/// * `rulers` - The rulers.
/// * `pointer` - Where the mouse is.
fn follow(ui: &Ui, ctx: &MeshToolContext, rulers: &mut Rulers, pointer: Pos2) -> ToolStep {
    const SHORTEST: f32 = 4.0;
    let held = rulers.held.take().zip(rulers.chosen);
    let ruler = held.and_then(|(held, index)| Some((held, rulers.all.get_mut(index)?)));
    let Some((mut held, ruler)) = ruler else {
        return ToolStep::Done;
    };
    held.pressed = held
        .pressed
        .filter(|pressed| pressed.distance(pointer) < SHORTEST);
    if held.pressed.is_none()
        && let Some(place) = aim(ui, ctx, pointer, ruler.place(held.part))
    {
        ruler.move_part(held.part, place);
    }
    let is_given_up =
        ui.input(|input| input.key_pressed(Key::Escape) || input.pointer.secondary_pressed());
    if !is_given_up && ui.input(|input| input.pointer.primary_down()) {
        rulers.held = Some(held);
        return ToolStep::Busy;
    }
    match held.before {
        Some(before) if is_given_up => *ruler = before,
        None if is_given_up || ruler.ends[0] == ruler.ends[1] => remove_chosen(rulers),
        _ => {}
    }
    ToolStep::Done
}

/// Takes a ruler or starts another one where the user presses the mouse, and removes the last one that
/// they touched when they ask for it.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - Where the user works.
/// * `rulers` - The rulers.
fn wait(ui: &Ui, ctx: &mut MeshToolContext, rulers: &mut Rulers) -> ToolStep {
    if rulers.chosen.is_some() && is_removed(ui, ctx) {
        remove_chosen(rulers);
        return ToolStep::Done;
    }
    let Some(pointer) = ctx.press(ui, false) else {
        return ToolStep::Waits;
    };
    if let Some((index, part)) = under(ctx.tool, rulers, pointer) {
        rulers.chosen = Some(index);
        rulers.held = Some(HeldPart {
            part,
            pressed: Some(pointer),
            before: rulers.all.get(index).copied(),
        });
        return ToolStep::Busy;
    }
    let depth = ctx
        .edited
        .as_ref()
        .map_or(Vec3::ZERO, |edited| edited.place.translation.into());
    let Some(place) = aim(ui, ctx, pointer, depth) else {
        return ToolStep::Waits;
    };
    rulers.all.push(Ruler {
        ends: [place; 2],
        bend: None,
    });
    rulers.chosen = Some(rulers.all.len() - 1);
    rulers.held = Some(HeldPart {
        part: Part::End,
        pressed: Some(pointer),
        before: None,
    });
    ToolStep::Busy
}

/// Whether the user presses a key that removes. These keys are not for the editor meanwhile.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - Where the user works.
fn is_removed(ui: &Ui, ctx: &mut MeshToolContext) -> bool {
    let keys = [Key::Delete, Key::X];
    for key in keys.into_iter().filter(|_| ctx.has_keys) {
        let shortcut = KeyboardShortcut::new(Modifiers::NONE, key);
        ctx.tool.commands.hold_shortcut(shortcut);
    }
    keys.into_iter().any(|key| ctx.is_pressed(ui, key))
}

/// Removes the last ruler that the user touched.
///
/// # Arguments
///
/// * `rulers` - The rulers.
fn remove_chosen(rulers: &mut Rulers) {
    if let Some(index) = rulers
        .chosen
        .take()
        .filter(|index| *index < rulers.all.len())
    {
        rulers.all.remove(index);
    }
}

/// The part of a ruler that is under the mouse.
///
/// # Arguments
///
/// * `ctx` - Where the user works.
/// * `rulers` - The rulers.
/// * `pointer` - Where the mouse is.
fn under(ctx: &ToolContext, rulers: &Rulers, pointer: Pos2) -> Option<(usize, Part)> {
    let parts = [Part::Start, Part::End, Part::Middle];
    let all = rulers.all.iter().enumerate();
    let all = all.flat_map(|(index, ruler)| parts.map(|part| (index, part, ruler.place(part))));
    let near = all.filter_map(|(index, part, place)| {
        let distance = ctx.projection.point(place)?.distance(pointer);
        (distance <= MeshInView::REACH).then_some((index, part, distance))
    });
    let closest = near.min_by(|(.., a), (.., b)| a.total_cmp(b));
    closest.map(|(index, part, _)| (index, part))
}

/// The point that the user means: a vertex or an edge of the mesh that they change, or else what is
/// under the mouse. Ctrl only takes what is under it.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - Where the user works.
/// * `pointer` - Where the mouse is.
/// * `depth` - The point is as far as this one if nothing is there.
fn aim(ui: &Ui, ctx: &MeshToolContext, pointer: Pos2, depth: Vec3) -> Option<Vec3> {
    let modifiers = ui.input(|input| input.modifiers);
    let edited = ctx.edited.as_ref().filter(|_| !modifiers.command);
    let aimed = edited.and_then(|edited| {
        let aimed = edited.aim(ctx.tool, pointer, modifiers.shift)?;
        aimed.on?;
        Some(edited.place.transform_point3(aimed.place))
    });
    let surface = || (ctx.tool.surface)(pointer);
    let beside = || ctx.tool.projection.level_with(pointer, depth);
    aimed.or_else(surface).or_else(beside)
}

/// Draws the rulers, with what they tell.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - Where the user works.
/// * `rulers` - The rulers.
fn show(ui: &Ui, ctx: &ToolContext, rulers: &Rulers) {
    for (index, ruler) in rulers.all.iter().enumerate() {
        let is_chosen = rulers.chosen == Some(index);
        let color = if is_chosen {
            Sketch::DRAWN
        } else {
            Sketch::STILL
        };
        let sketch = Sketch::new(ui, ctx, color);
        let line = ruler.line();
        sketch.path(&line);
        line.iter().for_each(|place| sketch.dot(*place, 3.0));
        sketch.text(ruler.place(Part::Middle), &ruler.text());
        for ends in line.windows(2).filter(|_| ruler.bend.is_some()) {
            let place = ends[0].midpoint(ends[1]);
            sketch.text(place, &readable_length(ends[0].distance(ends[1])));
        }
    }
}
