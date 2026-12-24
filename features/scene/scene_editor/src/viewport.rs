use crate::orbit::Orbit;
use crate::picking::{Ray, bounds, pick};
use editor_api::egui::{
    Color32, Image, Key, PointerButton, Pos2, Rect, Response, Sense, Ui, Vec2 as Size,
};
use editor_api::{Panel, PanelContext, ViewRequest, Viewpoint};
use glam::Vec2;
use scene_types::Camera;

/// The scene as it is drawn, seen from a free camera or from the one of the game.
#[derive(Default)]
pub struct Viewport {
    orbit: Orbit,
    uses_scene_camera: bool,
}

impl Panel for Viewport {
    fn title(&self) -> &str {
        "View"
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        ui.checkbox(&mut self.uses_scene_camera, "Camera of the scene");
        let space = ui.available_size();
        let response = ui.allocate_response(space, Sense::click_and_drag());
        if !self.uses_scene_camera {
            self.navigate(ui, &response, ctx);
        }
        self.draw(ui, response.rect, ctx);
        self.select(&response, ctx);
    }
}

impl Viewport {
    fn navigate(&mut self, ui: &Ui, response: &Response, ctx: &PanelContext) {
        let is_held = |button| response.dragged_by(button);
        let (shift, alt) = ui.input(|input| (input.modifiers.shift, input.modifiers.alt));
        let moved = response.drag_delta() / response.rect.height().max(1.0);
        let moved = Vec2::new(moved.x, moved.y);
        let is_moving = is_held(PointerButton::Middle)
            || is_held(PointerButton::Secondary)
            || (alt && is_held(PointerButton::Primary));
        if is_moving && shift {
            self.orbit.slide(moved);
        } else if is_moving {
            self.orbit.turn(moved);
        }
        if response.contains_pointer() {
            let scrolled = ui.input(|input| input.smooth_scroll_delta.y);
            self.orbit.zoom(scrolled * 0.005);
            let wants_focus =
                !ui.ctx().text_edit_focused() && ui.input(|input| input.key_pressed(Key::F));
            let selected = ctx.selection.entity().filter(|_| wants_focus);
            if let Some((center, radius)) = selected.and_then(|it| bounds(ctx.world, it)) {
                self.orbit.focus(center, radius);
            }
        }
    }

    fn draw(&self, ui: &mut Ui, area: Rect, ctx: &mut PanelContext) {
        let pixels = area.size() * ui.pixels_per_point();
        let size = [pixels.x.round() as u32, pixels.y.round() as u32];
        let viewpoint = (!self.uses_scene_camera).then(|| self.orbit.viewpoint());
        let texture = ctx.view.draw(ViewRequest::new(size, viewpoint));
        if let Some(texture) = texture {
            Image::new((texture, area.size())).paint_at(ui, area);
        }
        if !ctx.view.errors().is_empty() {
            let errors = ctx.view.errors().join("\n");
            let corner = area.min + Size::splat(8.0);
            let space = Rect::from_min_max(corner, area.max);
            ui.put(space, |ui: &mut Ui| {
                ui.colored_label(Color32::LIGHT_RED, errors)
            });
        }
    }

    fn eye(&self, ctx: &PanelContext) -> Option<Viewpoint> {
        match self.uses_scene_camera {
            true => Camera::active(&ctx.world.query()),
            false => Some(self.orbit.viewpoint()),
        }
    }

    fn select(&self, response: &Response, ctx: &mut PanelContext) {
        let clicked = response.interact_pointer_pos();
        let Some(position) = clicked.filter(|_| response.clicked()) else {
            return;
        };
        let Some(eye) = self.eye(ctx) else {
            return;
        };
        let area = response.rect;
        let ray = Ray::through(&eye, inside(area, position), area.aspect_ratio());
        match pick(ctx.world, ray) {
            Some(entity) => ctx.selection.select(entity),
            None => ctx.selection.clear(),
        }
    }
}

/// Where a point is in an area, from (0, 0) to (1, 1).
fn inside(area: Rect, point: Pos2) -> Vec2 {
    let offset = (point - area.min) / area.size();
    Vec2::new(offset.x, offset.y)
}
