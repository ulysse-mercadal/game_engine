//! The script as blocks that the user puts together, like toys.

mod canvas;
mod declare;
mod library;
mod palette;
mod value;

use canvas::Canvas;
use editor_api::PanelContext;
use editor_api::egui::{
    Align2, FontId, Id, LayerId, Order, Pos2, Rect, ScrollArea, Sense, StrokeKind, Ui, UiBuilder,
    vec2,
};
use editor_api::ui_kit::{Category, Theme, text_width, tr_with};
use library::Library;
use network_script_types::{Block, BlockKind, Edit, Path, Script};
use network_types::NetworkError;
use palette::Rank;
use std::ops::Range;

const PALETTE: f32 = 210.0;

/// What the user does with blocks, from one frame to the next.
#[derive(Default)]
pub struct BlockEditor {
    dragged: Option<Dragged>,
    /// New blocks go after this one.
    selected: Option<Path>,
    /// Why the last change was refused.
    problem: Option<String>,
}

/// What the mouse carries.
#[derive(Clone, Debug)]
struct Dragged {
    item: Item,
    label: String,
    category: Category,
}

#[derive(Clone, Debug)]
enum Item {
    /// The text of a new block.
    New(String),
    /// The text of a new value.
    Value(String),
    /// One of the script.
    Block(Path),
}

/// Where something can be dropped.
#[derive(Default)]
struct Places {
    blocks: Vec<(Path, Rect)>,
    values: Vec<(Range<usize>, Rect)>,
}

#[derive(Default)]
pub struct Edited {
    pub text: Option<String>,
    /// Changes with the same one are undone together.
    pub gesture: Option<Id>,
    /// The user wants to see the text.
    pub wants_code: bool,
}

impl BlockEditor {
    pub fn ui(&mut self, ui: &mut Ui, script: &Script, ctx: &PanelContext) -> Edited {
        if let Some(problem) = &self.problem {
            ui.colored_label(Theme::of(ui).error, problem);
        }
        if self
            .selected
            .as_ref()
            .is_some_and(|it| script.block(it).is_none())
        {
            self.selected = None;
        }
        let library = Library::new(script, ctx);
        let area = ui.available_rect_before_wrap();
        let palette = area.with_max_x(area.left() + PALETTE);
        let mut inside = ui.new_child(UiBuilder::new().max_rect(palette).id_salt("palette"));
        let mut edit = self.palette(&mut inside, script, &library);
        let space = area.with_min_x(palette.right() + 12.0);
        let mut inside = ui.new_child(UiBuilder::new().max_rect(space).id_salt("blocks"));
        inside.set_clip_rect(space.intersect(ui.clip_rect()));
        let mut canvas = Canvas::new(script, &library, self.selected.clone());
        ScrollArea::both()
            .auto_shrink(false)
            .show(&mut inside, |ui| canvas.script(ui));
        let result = canvas.finish();
        self.selected = result.selected;
        self.dragged = result.dragged.or(self.dragged.take());
        edit = edit.or(result.edit);
        edit = edit.or(self.drop(ui, palette, space, &result.places));
        ui.allocate_rect(area, Sense::hover());
        Edited {
            text: edit.and_then(|edit| self.apply(script, &edit)),
            gesture: result.gesture,
            wants_code: result.wants_code,
        }
    }

    fn apply(&mut self, script: &Script, edit: &Edit) -> Option<String> {
        let result: Result<_, NetworkError> = script.edit(edit);
        self.problem = result.as_ref().err().map(|error| {
            let problem = [("problem", error as _)];
            tr_with("This is not possible: {problem}", &problem)
        });
        let text = result.ok()?.text().to_owned();
        (text != script.text()).then_some(text)
    }

    /// A new block that is clicked goes after the one that is selected, or at the end.
    fn palette(&mut self, ui: &mut Ui, script: &Script, library: &Library) -> Option<Edit> {
        let chosen = palette::show(ui, script, library)?;
        if chosen.is_dragged {
            self.dragged = Some(chosen.dragged);
            return None;
        }
        let Item::New(text) = chosen.dragged.item else {
            return None;
        };
        let place = match &self.selected {
            Some(selected) if chosen.rank == Rank::Action => selected.after(1),
            _ => usual_place(script, chosen.rank)?,
        };
        self.selected = Some(place.clone());
        Some(Edit::Insert(place, text))
    }

    /// Shows what is carried and where it would go, until the mouse lets it go.
    fn drop(&mut self, ui: &Ui, palette: Rect, space: Rect, places: &Places) -> Option<Edit> {
        let dragged = self.dragged.as_ref()?;
        let (pointer, is_down) = ui.input(|input| {
            let pointer = &input.pointer;
            (pointer.latest_pos(), pointer.any_down())
        });
        let pointer = pointer?;
        show_carried(ui, pointer, dragged);
        let is_over = space.contains(pointer);
        let edit = match &dragged.item {
            Item::Value(text) => {
                let mut values = places.values.iter().rev();
                let value = values.find(|(_, area)| is_over && area.contains(pointer));
                value.map(|(span, area)| {
                    mark(ui, *area);
                    Edit::Value(span.clone(), text.clone())
                })
            }
            Item::Block(from) if palette.contains(pointer) => Some(Edit::Remove(from.clone())),
            Item::New(_) | Item::Block(_) => {
                let from = match &dragged.item {
                    Item::Block(from) => Some(from),
                    _ => None,
                };
                let place = closest(places, pointer, from).filter(|_| is_over);
                place.map(|(path, area)| {
                    mark(ui, area);
                    match &dragged.item {
                        Item::Block(from) => Edit::Move(from.clone(), path),
                        Item::New(text) | Item::Value(text) => Edit::Insert(path, text.clone()),
                    }
                })
            }
        };
        if is_down {
            ui.request_repaint();
            return None;
        }
        self.dragged = None;
        self.selected = None;
        edit
    }
}

/// Where a block of a rank makes sense. Nothing for an action if there is no event.
fn usual_place(script: &Script, rank: Rank) -> Option<Path> {
    let blocks = &script.body().blocks;
    let is_declaration = |block: &Block| {
        matches!(
            block.kind,
            BlockKind::Transport(_) | BlockKind::Rate(_) | BlockKind::Message(_)
        )
    };
    let is_event = |block: &Block| matches!(block.kind, BlockKind::Event { .. });
    match rank {
        Rank::Declaration => {
            let last = blocks.iter().rposition(is_declaration);
            Some(Path::top(last.map_or(0, |last| last + 1)))
        }
        Rank::Event => Some(Path::top(blocks.len())),
        Rank::Action => {
            let index = blocks.iter().rposition(is_event)?;
            let count = blocks[index].bodies().next()?.blocks.len();
            Some(Path::top(index).inside(0, count))
        }
    }
}

/// The place for a block, but not in the one that moves.
fn closest(places: &Places, pointer: Pos2, moved: Option<&Path>) -> Option<(Path, Rect)> {
    let places = places.blocks.iter();
    let places = places.filter(|(path, _)| {
        let is_itself = |moved: &Path| path.is_in(moved) && path != moved;
        !moved.is_some_and(is_itself)
    });
    let distance = |area: &Rect| {
        let aside = (area.left() - pointer.x).max(0.0);
        (area.center().y - pointer.y).abs() + aside
    };
    let closest = places.min_by(|a, b| distance(&a.1).total_cmp(&distance(&b.1)));
    closest.cloned()
}

fn mark(ui: &Ui, area: Rect) {
    let theme = Theme::of(ui);
    let painter = ui.painter();
    if area.height() > 8.0 {
        let radius = area.height() / 2.0;
        let kind = StrokeKind::Outside;
        painter.rect_stroke(area, radius, (2.0, theme.green_text), kind);
    } else {
        painter.rect_filled(area, 2.0, theme.green_text);
    }
}

fn show_carried(ui: &Ui, pointer: Pos2, dragged: &Dragged) {
    let theme = Theme::of(ui);
    let layer = LayerId::new(Order::Tooltip, Id::unique("network.dragged"));
    let painter = ui.ctx().layer_painter(layer);
    let font = FontId::proportional(12.0);
    let width = text_width(ui, &dragged.label, font.clone()) + 24.0;
    let area = Rect::from_min_size(pointer + vec2(10.0, 4.0), vec2(width, 26.0));
    painter.rect_filled(area, 8.0, theme.category(dragged.category));
    let place = area.left_center() + vec2(12.0, 0.0);
    painter.text(place, Align2::LEFT_CENTER, &dragged.label, font, theme.text);
}
