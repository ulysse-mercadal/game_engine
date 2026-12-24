use crate::orbit::Orbit;
use crate::overlay::{self, Repair};
use crate::picking::{Ray, bounds_of_all, pick};
use crate::projection::Projection;
use editor_api::egui::{
    Align, Image, Key, Layout, PointerButton, Pos2, Rect, Response, Sense, Ui, UiBuilder, vec2,
};
use editor_api::ui_kit::{Entry, Icon, menu, size};
use editor_api::{Panel, PanelContext, ViewRequest, Viewpoint};
use engine_api::ecs::Entity;
use glam::Vec2;
use scene_render_types::camera_viewpoint;

/// The scene as it is drawn, seen from a free camera or from the one of the game.
pub struct SceneView {
    orbit: Orbit,
    uses_scene_camera: bool,
    /// Lines around the selected entity, and the axes.
    shows_marks: bool,
    under: Option<Under>,
}

/// What is under the mouse, and from where. It takes time to find.
struct Under {
    pointer: Pos2,
    eye: Viewpoint,
    entity: Option<Entity>,
}

impl Default for SceneView {
    fn default() -> Self {
        Self {
            orbit: Orbit::default(),
            uses_scene_camera: false,
            shows_marks: true,
            under: None,
        }
    }
}

impl Panel for SceneView {
    fn title(&self) -> &str {
        "Scène"
    }

    fn icon(&self) -> Icon {
        Icon::Mesh
    }

    fn is_full(&self) -> bool {
        true
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let space = ui.available_size();
        let response = ui.allocate_response(space, Sense::click_and_drag());
        if !self.uses_scene_camera {
            self.navigate(ui, &response, ctx);
        }
        let area = response.rect;
        let viewpoint = (!self.uses_scene_camera).then(|| self.orbit.viewpoint());
        draw(ui, area, viewpoint, ctx);
        let eye = viewpoint.or_else(|| camera_viewpoint(&ctx.world.query()));
        match eye {
            Some(eye) => self.show_marks(ui, &response, &eye, ctx),
            None => overlay::no_camera(&mut ui.new_child(UiBuilder::new().max_rect(area))),
        }
        self.controls(ui, area);
        show_errors(ui, area, ctx);
    }
}

/// What the player sees.
pub struct GameView;

impl Panel for GameView {
    fn title(&self) -> &str {
        "Jeu"
    }

    fn icon(&self) -> Icon {
        Icon::Play
    }

    fn is_full(&self) -> bool {
        true
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        if camera_viewpoint(&ctx.world.query()).is_none() {
            return overlay::no_camera(ui);
        }
        let area = ui.available_rect_before_wrap();
        draw(ui, area, None, ctx);
        show_errors(ui, area, ctx);
    }
}

impl SceneView {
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
            let around = || bounds_of_all(ctx.world, ctx.selection.entities());
            if let Some((center, radius)) = wants_focus.then(around).flatten() {
                self.orbit.focus(center, radius);
            }
        }
    }

    /// The buttons at the top left of the image.
    fn controls(&mut self, ui: &mut Ui, area: Rect) {
        let place = Rect::from_min_size(area.min + vec2(10.0, 10.0), vec2(area.width(), 28.0));
        let layout = Layout::left_to_right(Align::Center);
        let mut ui = ui.new_child(UiBuilder::new().max_rect(place).layout(layout));
        let cameras = [("Perspective", false), ("Caméra du jeu", true)];
        let current = cameras[usize::from(self.uses_scene_camera)].0;
        let button = overlay::menu_button(&mut ui, Icon::Camera, current, "Caméra");
        menu(&button, |ui| {
            for (label, uses_scene_camera) in cameras {
                let is_current = self.uses_scene_camera == uses_scene_camera;
                if Entry::new(label).checked(is_current).show(ui).clicked() {
                    self.uses_scene_camera = uses_scene_camera;
                }
            }
        });
        overlay::toggle(&mut ui, Icon::Gizmo, "Repères", &mut self.shows_marks);
    }

    /// Shows what is selected and what is under the mouse, and lets the user select.
    fn show_marks(
        &mut self,
        ui: &Ui,
        response: &Response,
        eye: &Viewpoint,
        ctx: &mut PanelContext,
    ) {
        let area = response.rect;
        let is_free = ui.input(|input| !input.pointer.any_down());
        let pointer = response
            .hover_pos()
            .filter(|_| is_free || response.clicked());
        if response.clicked() {
            // The scene may have changed while the mouse stayed there.
            self.under = None;
        }
        let under = pointer.and_then(|pointer| self.under(eye, area, pointer, ctx));
        if let Some(entity) = under {
            ctx.selection.hover(entity);
        }
        if response.clicked() {
            let adds = ui.input(|input| input.modifiers.command || input.modifiers.shift);
            match under {
                Some(entity) if adds => ctx.selection.toggle(entity),
                Some(entity) => ctx.selection.select(entity),
                None if adds => {}
                None => ctx.selection.clear(),
            }
        }
        let projection = Projection::new(eye, area);
        if self.shows_marks {
            for entity in ctx.selection.entities().to_vec() {
                overlay::outlines(ui, ctx, &projection, entity);
            }
            overlay::orientation(ui, area, &projection);
        }
        let is_new =
            |entity: &Entity| ctx.world.is_alive(*entity) && !ctx.selection.contains(*entity);
        if let Some(entity) = ctx.selection.hovered().filter(is_new) {
            overlay::name_tag(ui, area, ctx, &projection, entity);
        }
    }
}

impl SceneView {
    /// Looks for it only when the mouse or the eye moved.
    fn under(
        &mut self,
        eye: &Viewpoint,
        area: Rect,
        pointer: Pos2,
        ctx: &PanelContext,
    ) -> Option<Entity> {
        let known = self.under.as_ref();
        if let Some(known) = known.filter(|it| it.pointer == pointer && it.eye == *eye) {
            return known.entity.filter(|entity| ctx.world.is_alive(*entity));
        }
        let ray = Ray::through(eye, inside(area, pointer), area.aspect_ratio());
        let entity = pick(ctx.world, ray);
        self.under = Some(Under {
            pointer,
            eye: *eye,
            entity,
        });
        entity
    }
}

/// Shows the image of the scene, with round corners.
fn draw(ui: &Ui, area: Rect, viewpoint: Option<Viewpoint>, ctx: &mut PanelContext) {
    let pixels = area.size() * ui.pixels_per_point();
    let size = [pixels.x.round() as u32, pixels.y.round() as u32];
    let texture = ctx.view.draw(ViewRequest::new(size, viewpoint));
    if let Some(texture) = texture {
        Image::new((texture, area.size()))
            .corner_radius(size::PANEL_RADIUS)
            .paint_at(ui, area);
    }
}

fn show_errors(ui: &mut Ui, area: Rect, ctx: &mut PanelContext) {
    if ctx.view.errors().is_empty() {
        return;
    }
    match overlay::error_card(ui, area, ctx.view.errors()) {
        Some(Repair::Restart) => ctx.view.restart(),
        Some(Repair::CopyReport) => ui.ctx().copy_text(ctx.view.errors().join("\n")),
        None => {}
    }
}

/// Where a point is in an area, from (0, 0) to (1, 1).
fn inside(area: Rect, point: Pos2) -> Vec2 {
    let offset = (point - area.min) / area.size();
    Vec2::new(offset.x, offset.y)
}
