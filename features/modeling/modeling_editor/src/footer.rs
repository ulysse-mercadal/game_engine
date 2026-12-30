//! The line at the bottom of the window: what the keys and the mouse do now, and how many elements there are.

use crate::readout::{Count, counts};
use crate::search::search_window;
use crate::state::Modeling;
use editor_api::egui::text::LayoutJob;
use editor_api::egui::{
    Align, CursorIcon, FontId, Key, Layout, Popup, Role, Sense, TextFormat, Ui, WidgetInfo, pos2,
};
use editor_api::ui_kit::{KeyHelp, KeyPart, Theme, line_top, semibold, tr};
use editor_api::{ActionContext, FooterPart};
use modeling_editor_types::MODELING;

/// Between two things of the line.
const GAP: f32 = 18.0;

const SEARCH: KeyHelp = KeyHelp {
    keys: &[KeyPart::Key(Key::F3)],
    effect: "Search",
};
const MENU: KeyHelp = KeyHelp {
    keys: &[KeyPart::RightButton],
    effect: "Menu",
};
const TURN: KeyHelp = KeyHelp {
    keys: &[KeyPart::MiddleButton],
    effect: "Turn",
};

/// While the user changes a mesh.
const ON_MESH: [KeyHelp; 5] = [
    KeyHelp {
        keys: &[KeyPart::Key(Key::Tab)],
        effect: "Finish",
    },
    KeyHelp {
        keys: &[
            KeyPart::Key(Key::Num1),
            KeyPart::Key(Key::Num2),
            KeyPart::Key(Key::Num3),
        ],
        effect: "Vertices, edges, faces",
    },
    MENU,
    KeyHelp {
        keys: &[KeyPart::Alt, KeyPart::LeftButton],
        effect: "Loop",
    },
    TURN,
];

/// While the user works on whole objects.
const ON_OBJECTS: [KeyHelp; 5] = [
    KeyHelp {
        keys: &[KeyPart::Key(Key::Tab)],
        effect: "Edit the mesh",
    },
    KeyHelp {
        keys: &[KeyPart::LeftButton],
        effect: "Choose",
    },
    MENU,
    TURN,
    KeyHelp {
        keys: &[KeyPart::Shift, KeyPart::MiddleButton],
        effect: "Slide the view",
    },
];

/// While something follows the mouse.
const IN_MOTION: [KeyHelp; 4] = [
    KeyHelp {
        keys: &[
            KeyPart::Key(Key::X),
            KeyPart::Key(Key::Y),
            KeyPart::Key(Key::Z),
        ],
        effect: "Locks to an axis",
    },
    KeyHelp {
        keys: &[KeyPart::Digits],
        effect: "Exact value",
    },
    KeyHelp {
        keys: &[KeyPart::Shift],
        effect: "Goes slowly",
    },
    KeyHelp {
        keys: &[KeyPart::Key(Key::Escape)],
        effect: "Cancels",
    },
];

/// What is written there while the user works on meshes.
pub struct KeysAndCounts;

impl FooterPart for KeysAndCounts {
    fn workspace(&self) -> Option<&str> {
        Some(MODELING)
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut ActionContext) {
        ui.spacing_mut().item_spacing.x = GAP;
        let state = ctx.session.get::<Modeling>();
        let is_moving = state.is_some_and(Modeling::has_motion);
        let is_editing =
            state.is_some_and(|it| it.edited(ctx.world, ctx.selection.main()).is_some());
        let keys: &[KeyHelp] = match (is_moving, is_editing) {
            (true, _) => &IN_MOTION,
            (false, true) => &ON_MESH,
            (false, false) => &ON_OBJECTS,
        };
        for help in keys {
            help.show_in_row(ui);
        }
        if !is_moving {
            search_button(ui);
        }
        let counts = counts(ctx);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            show_counts(ui, &counts);
        });
    }
}

/// Tells the key of the search, and opens it with a click.
///
/// # Arguments
///
/// * `ui` - The line.
fn search_button(ui: &mut Ui) {
    let place = SEARCH.show_in_row(ui).rect;
    let button = ui.interact(place, ui.scope_id().with("search"), Sense::click());
    button.widget_info(|| WidgetInfo::labeled(Role::Button, true, tr(SEARCH.effect)));
    let button = button.on_hover_cursor(CursorIcon::PointingHand);
    if button.clicked() {
        Popup::open_id(ui.ctx(), search_window());
    }
}

/// Writes how many elements there are, with those that are selected in front. Nothing is written if there is not
/// enough room.
///
/// # Arguments
///
/// * `ui` - What is left of the line.
/// * `counts` - The numbers.
fn show_counts(ui: &mut Ui, counts: &[Count]) {
    if counts.is_empty() {
        return;
    }
    let theme = Theme::of(ui);
    let mut text = LayoutJob::default();
    for (index, count) in counts.iter().enumerate() {
        let before = if index == 0 { 0.0 } else { GAP };
        let faint = TextFormat::simple(FontId::proportional(12.0), theme.muted);
        let strong = TextFormat::simple(semibold(12.0), theme.text);
        text.append(&format!("{} ", tr(count.name)), before, faint.clone());
        text.append(
            &count.selected.unwrap_or(count.all).to_string(),
            0.0,
            strong,
        );
        if count.selected.is_some() {
            text.append(&format!(" / {}", count.all), 0.0, faint);
        }
    }
    let galley = ui.painter().layout_job(text);
    if galley.size().x > ui.available_width() {
        return;
    }
    let (area, response) = ui.allocate_exact_size(galley.size(), Sense::hover());
    let said: Vec<_> = counts.iter().map(Count::text).collect();
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, said.join("   ")));
    let place = pos2(area.left(), line_top(ui, &galley, area.center().y));
    ui.painter().galley(place, galley, theme.text);
}

impl Count {
    /// What the user reads.
    fn text(&self) -> String {
        let name = tr(self.name);
        match self.selected {
            Some(selected) => format!("{name} {selected} / {}", self.all),
            None => format!("{name} {}", self.all),
        }
    }
}
