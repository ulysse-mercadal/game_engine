use egui::{Popup, Pos2, Response, Ui};

/// Whether the button went down on a view, and nothing over it. It may have gone up since, even in
/// the same frame. While a menu is open, the button only closes it.
///
/// # Arguments
///
/// * `ui` - Where the view is.
/// * `view` - What the user works on.
/// * `place` - Where the button went down, on the screen.
pub fn is_pressed_on(ui: &Ui, view: &Response, place: Pos2) -> bool {
    let Response { id, layer_id, .. } = *view;
    let is_beside = !view.rect.contains(place) || Popup::is_any_open(ui.ctx());
    if is_beside || ui.ctx().layer_id_at(place) != Some(layer_id) {
        return false;
    }
    let is_over = |margin: f32| {
        ui.ctx().viewport(|viewport| {
            let widgets = viewport.prev_pass.widgets.get_layer(layer_id);
            let mut above = widgets.skip_while(|it| it.id != id).skip(1);
            above.any(|it| {
                let is_interactive = it.sense.senses_click() || it.sense.senses_drag();
                is_interactive && it.interact_rect.expand(margin).contains(place)
            })
        })
    };
    let is_given = view.is_pointer_button_down_on() || view.clicked();
    let reach = ui.style().interaction.interact_radius;
    !is_over(0.0) && (is_given || !is_over(reach))
}
