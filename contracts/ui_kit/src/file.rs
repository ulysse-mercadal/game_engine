use crate::paint::{field, image_shape, ink, line_text, outline, pill};
use crate::property::side_button;
use crate::{Icon, SEVERAL, SMALL, Theme, size, tr, tr_with};
use egui::{Align2, FontId, Rect, Response, Role, Sense, TextureId, Ui, Vec2, WidgetInfo, vec2};

/// Side of the picture of the file.
const PICTURE: f32 = 20.0;

/// A field for the path of a file. The user chooses one in a list, or drops one on it.
pub struct FileField<'a> {
    pub name: &'a str,
    pub icon: Icon,
    /// In place of the icon.
    pub picture: Option<TextureId>,
    /// Empty for no file. `None` for several ones.
    pub path: Option<&'a str>,
    /// Why the file cannot be used.
    pub problem: Option<&'a str>,
    /// A file that is dragged would go there.
    pub is_target: bool,
}

/// What the user did with a [`FileField`].
pub struct FileResponse {
    /// The whole field. A click opens the list of files.
    pub field: Response,
    pub is_removed: bool,
}

impl FileField<'_> {
    /// Draws the field, with the name of the file and a button to remove it.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    pub fn show(&self, ui: &mut Ui) -> FileResponse {
        let space = vec2(ui.available_width(), size::FIELD);
        let (area, response) = ui.allocate_exact_size(space, Sense::click());
        let is_empty = self.path == Some("");
        let shown = match (self.path, self.problem) {
            (None, _) => tr(SEVERAL),
            (Some(""), _) => tr("None"),
            (_, Some(problem)) => problem,
            (Some(path), None) => path.rsplit('/').next().unwrap_or(path),
        };
        let enabled = ui.is_enabled();
        response.widget_info(|| {
            let mut info = WidgetInfo::labeled(Role::ComboBox, enabled, self.name);
            info.current_text_value = Some(shown.to_owned());
            info
        });
        self.background(ui, area, &response);
        let theme = Theme::of(ui);
        let color = match (self.problem, is_empty || self.path.is_none()) {
            (Some(_), false) if enabled => theme.error,
            (_, true) if enabled => theme.muted,
            _ => ink(ui),
        };
        let icon = if is_empty { Icon::File } else { self.icon };
        let place = area.left_center() + vec2(17.0, 0.0);
        match self.picture.filter(|_| !is_empty && self.problem.is_none()) {
            Some(picture) => {
                let place = Rect::from_center_size(place, Vec2::splat(PICTURE));
                ui.painter().add(image_shape(picture, place, 3.0));
            }
            None => icon.paint(ui, place, SMALL, color),
        }
        let removes = !is_empty && enabled && ui.rect_contains_pointer(area);
        let right = area.right_center() - vec2(17.0, 0.0);
        let is_removed = removes && self.remove_button(ui, right - vec2(20.0, 0.0));
        Icon::Folder.paint(ui, right, SMALL, theme.secondary);
        let room = if removes { 48.0 } else { 30.0 };
        let text = area.with_min_x(area.left() + 30.0);
        let text = text.with_max_x(area.right() - room);
        let font = FontId::proportional(12.0);
        line_text(ui, text, shown, font, color, Align2::LEFT_CENTER);
        let path = self.path.filter(|path| !path.is_empty());
        FileResponse {
            field: match path {
                Some(path) => response.on_hover_text(path),
                None => response,
            },
            is_removed,
        }
    }

    /// The same in a square, beside the value that the file goes with. Without a file it only
    /// shows an icon, and the menu of the field is the place to take the file away.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    pub fn show_small(&self, ui: &mut Ui) -> Response {
        let (area, response) = ui.allocate_exact_size(Vec2::splat(size::FIELD), Sense::click());
        let is_empty = self.path == Some("");
        let path = self.path.unwrap_or(tr(SEVERAL));
        let enabled = ui.is_enabled();
        response.widget_info(|| {
            let mut info = WidgetInfo::labeled(Role::ComboBox, enabled, self.name);
            info.current_text_value = Some(path.to_owned());
            info
        });
        self.background(ui, area, &response);
        let theme = Theme::of(ui);
        match self.picture.filter(|_| self.problem.is_none()) {
            Some(picture) => {
                let place = Rect::from_center_size(area.center(), Vec2::splat(PICTURE));
                ui.painter().add(image_shape(picture, place, 5.0));
            }
            None => {
                let color = match (self.problem, is_empty) {
                    (Some(_), _) => theme.error,
                    (None, true) => theme.muted,
                    (None, false) => ink(ui),
                };
                self.icon.paint(ui, area.center(), SMALL, color);
            }
        }
        let shown = match (self.problem, is_empty) {
            (Some(problem), _) => format!("{path}\n{problem}"),
            (None, true) => tr("None").to_owned(),
            (None, false) => path.to_owned(),
        };
        response.on_hover_text(shown)
    }

    /// Draws the shape behind the name, which tells if a file can be dropped here or if
    /// there is a problem.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `area` - The field.
    /// * `response` - What the user does with it.
    fn background(&self, ui: &Ui, area: Rect, response: &Response) {
        let theme = Theme::of(ui);
        field(ui, area, response);
        if self.is_target {
            pill(ui, area, theme.drop);
            outline(ui, area, (1.0, theme.green_text));
        } else if response.has_focus() {
            outline(ui, area, theme.focus());
        } else if self.problem.is_some() {
            outline(ui, area, (1.0, theme.error));
        }
    }

    /// Draws the button that removes the file. Returns whether it was clicked.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `center` - The middle of the button.
    fn remove_button(&self, ui: &Ui, center: egui::Pos2) -> bool {
        let area = Rect::from_center_size(center, Vec2::splat(size::GUTTER));
        let id = ui.scope_id().with(("remove", self.name));
        let name = tr_with("Remove: {name}", &[("name", &self.name)]);
        side_button(ui, id, area, Icon::Close, &name, tr("Remove"))
    }
}
