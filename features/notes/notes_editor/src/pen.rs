use crate::actions::DrawNote;
use crate::lessons;
use edit_mesh_types::EditMesh;
use editor_api::egui::{Key, KeyboardShortcut, Modifiers, Pos2, Ui};
use editor_api::ui_kit::{Icon, tr};
use engine_api::ResourceMap;
use engine_api::ecs::Resource;
use glam::Vec3;
use modeling_editor_types::Drawn as Shown;
use modeling_editor_types::{
    Cursor, MeshInView, MeshTool, MeshToolContext, MeshToolLook, Sketch, ToolStep, families,
    sections,
};
use scene_editor_types::{Projection, ToolContext};

/// Draws a line on what is under the mouse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PenTool {
    /// It follows the mouse.
    Free,
    /// A straight one, from where the mouse is pressed to where it is released.
    Straight,
    /// Goes from click to click.
    Polygon,
}

/// The line that the user is drawing: places of the screen, with those of the scene for a free one.
#[derive(Resource, Default)]
#[resource(id = "notes.drawn")]
struct Drawn {
    corners: Vec<Pos2>,
    places: Vec<Vec3>,
}

/// What the user does in a frame while they draw.
enum Next {
    GoesOn,
    Ends,
    Cancels,
}

impl MeshTool for PenTool {
    fn look(&self) -> MeshToolLook {
        let look = |id, icon, order| {
            MeshToolLook::new(id, self.name(), icon, &sections::MEASURE, order)
                .in_family(&families::NOTE)
        };
        match self {
            Self::Free => {
                let key = KeyboardShortcut::new(Modifiers::NONE, Key::D);
                look("notes.free", Icon::Note, 20).shortcut(key)
            }
            Self::Straight => look("notes.straight", Icon::NoteLine, 21),
            Self::Polygon => look("notes.polygon", Icon::NotePolygon, 22),
        }
        .taught_by(match self {
            Self::Free => lessons::FREE,
            Self::Straight => lessons::STRAIGHT,
            Self::Polygon => lessons::POLYGON,
        })
    }

    fn drawn(&self, _: &EditMesh, places: &[Vec3], _: &Projection) -> Option<Shown> {
        const CLOSE: f32 = 1e-3;
        let mut line = places.to_vec();
        let is_there =
            places.len() > 1 && places[places.len() - 2].distance(places[places.len() - 1]) < CLOSE;
        if *self == Self::Polygon && places.len() > 4 && is_there {
            line.push(places[0]);
        }
        Some(Shown::Line(line))
    }

    fn leave(&self, session: &mut ResourceMap) {
        session.remove::<Drawn>();
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut MeshToolContext) -> ToolStep {
        let drawn = ctx.tool.session.remove::<Drawn>();
        if drawn.is_some() {
            ctx.hint(ui, tr(self.name()), tr(self.help()));
        }
        let pressed = ctx.press(ui, drawn.is_some());
        let Some(mut drawn) = drawn else {
            let Some(start) = pressed else {
                return ToolStep::Waits;
            };
            let mut drawn = Drawn::default();
            drawn.add(ctx.tool, start);
            ctx.tool.session.insert(drawn);
            return ToolStep::Busy;
        };
        let pointer = ui.input(|input| input.pointer.latest_pos());
        let end = pointer.unwrap_or(drawn.corners[0]);
        match self.follow(ui, ctx.tool, &mut drawn, pressed, end) {
            Next::GoesOn => {
                self.show(ui, ctx.tool, &drawn, end);
                ctx.tool.session.insert(drawn);
                return ToolStep::Busy;
            }
            Next::Ends => {
                let points = match self {
                    Self::Free => drawn.places,
                    Self::Straight | Self::Polygon => laid(ctx.tool, &drawn.corners),
                };
                if points.len() > 1 {
                    let notes = None;
                    ctx.tool.commands.act(&DrawNote { notes, points });
                }
            }
            Next::Cancels => {}
        }
        ToolStep::Done
    }
}

impl PenTool {
    pub const ALL: [Self; 3] = [Self::Free, Self::Straight, Self::Polygon];
    /// How far from each other the points of a line are, in points of the screen.
    const STEP: f32 = 3.0;

    /// What the user reads for the tool, in English.
    fn name(self) -> &'static str {
        match self {
            Self::Free => "Draw a note",
            Self::Straight => "Straight note",
            Self::Polygon => "Polygon note",
        }
    }

    /// What tells how to use the tool, in English.
    fn help(self) -> &'static str {
        match self {
            Self::Free => "Drag to draw on what is under the mouse. Escape cancels.",
            Self::Straight => "Drag from an end to the other one. Escape cancels.",
            Self::Polygon => {
                "Click to add corners, on the first one to close the line. Enter ends, Escape cancels."
            }
        }
    }

    /// Adds what the user draws in this frame.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `ctx` - Where the user works.
    /// * `drawn` - The line.
    /// * `pressed` - Where the user presses the mouse.
    /// * `end` - Where the mouse is.
    fn follow(
        self,
        ui: &Ui,
        ctx: &mut ToolContext,
        drawn: &mut Drawn,
        pressed: Option<Pos2>,
        end: Pos2,
    ) -> Next {
        let (is_cancelled, is_accepted, is_held) = ui.input(|input| {
            let is_accepted = input.key_pressed(Key::Enter) || input.pointer.secondary_pressed();
            let is_held = input.pointer.primary_down();
            (input.key_pressed(Key::Escape), is_accepted, is_held)
        });
        if is_cancelled {
            return Next::Cancels;
        }
        match self {
            Self::Free => {
                if drawn.is_far(end, Self::STEP) {
                    drawn.add(ctx, end);
                }
                if is_held { Next::GoesOn } else { Next::Ends }
            }
            Self::Straight if is_held => Next::GoesOn,
            Self::Straight => {
                if drawn.is_far(end, Self::STEP) {
                    drawn.corners.push(end);
                }
                Next::Ends
            }
            Self::Polygon if is_accepted => Next::Ends,
            Self::Polygon => pressed.map_or(Next::GoesOn, |corner| drawn.turn(corner)),
        }
    }

    /// Draws the line before it is done.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `ctx` - Where the user works.
    /// * `drawn` - The line.
    /// * `end` - Where the mouse is.
    fn show(self, ui: &Ui, ctx: &ToolContext, drawn: &Drawn, end: Pos2) {
        let last = (self != Self::Free).then_some(end);
        let corners: Vec<_> = drawn.corners.iter().copied().chain(last).collect();
        let sketch = Sketch::new(ui, ctx, Sketch::DRAWN);
        let lines = corners.windows(2).map(|ends| [ends[0], ends[1]]);
        sketch.lines(&lines.collect::<Vec<_>>());
    }
}

impl Drawn {
    /// Goes on to a place, on what is there.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where the user works.
    /// * `corner` - The place on the screen.
    fn add(&mut self, ctx: &mut ToolContext, corner: Pos2) {
        self.corners.push(corner);
        let depth = self.places.last().copied();
        self.places.extend(place(ctx, corner, depth));
    }

    /// Whether a place is not where the line is already.
    ///
    /// # Arguments
    ///
    /// * `corner` - The place on the screen.
    /// * `reach` - How far it has to be, in points of the screen.
    fn is_far(&self, corner: Pos2, reach: f32) -> bool {
        let last = self.corners.last();
        last.is_none_or(|last| last.distance(corner) >= reach)
    }

    /// Adds a corner to a polygon. It ends on its first corner, or with two clicks at the same place.
    ///
    /// # Arguments
    ///
    /// * `corner` - Where the user clicks.
    fn turn(&mut self, corner: Pos2) -> Next {
        let is_first = self.corners[0].distance(corner) <= MeshInView::REACH;
        if self.corners.len() > 2 && is_first {
            self.corners.push(self.corners[0]);
            return Next::Ends;
        }
        if !self.is_far(corner, PenTool::STEP) {
            return Next::Ends;
        }
        self.corners.push(corner);
        Next::GoesOn
    }
}

/// The point of the scene at a place of the screen.
///
/// # Arguments
///
/// * `ctx` - Where the user works.
/// * `pointer` - The place.
/// * `depth` - The point is as far as this one if nothing is there, or as the cursor without one.
fn place(ctx: &mut ToolContext, pointer: Pos2, depth: Option<Vec3>) -> Option<Vec3> {
    if let Some(place) = (ctx.surface)(pointer) {
        return Some(place);
    }
    let depth = depth.unwrap_or_else(|| ctx.session.get_or_default::<Cursor>().0);
    ctx.projection.level_with(pointer, depth)
}

/// A line of the screen, laid on what is under it.
///
/// # Arguments
///
/// * `ctx` - Where the user works.
/// * `corners` - The corners of the line.
fn laid(ctx: &mut ToolContext, corners: &[Pos2]) -> Vec<Vec3> {
    const STEP: f32 = 8.0;
    const MOST: f32 = 64.0;
    let mut points = Vec::new();
    points.extend(corners.first().and_then(|start| place(ctx, *start, None)));
    for ends in corners.windows(2) {
        let count = (ends[0].distance(ends[1]) / STEP).ceil().clamp(1.0, MOST);
        for step in 1..=count as u32 {
            let at = ends[0].lerp(ends[1], step as f32 / count);
            points.extend(place(ctx, at, points.last().copied()));
        }
    }
    points
}
