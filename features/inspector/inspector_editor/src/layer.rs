use crate::run_all;
use editor_api::PanelContext;
use editor_api::egui::{Id, Rect, Sense, Ui, vec2};
use editor_api::ui_kit::{Written, choice, size, tr, write_over};
use engine_api::ecs::Entity;
use engine_api::{RemoveComponent, SetComponent};
use scene_editor_types::{layer_label, layer_names, layer_of, parent_of};
use scene_types::Layer;

/// The last lines of the list.
const NEW: &str = "New layer…";
const INHERIT: &str = "Same as the parent";

/// A list to choose the layer of the entities, or to write the name of a new one.
pub fn layer_field(ui: &mut Ui, ctx: &mut PanelContext, entities: &[Entity]) {
    let writing = ui.scope_id().with("new layer");
    if ui.data(|data| data.get_temp(writing)).unwrap_or(false) {
        return new_layer(ui, ctx, entities, writing);
    }
    let names = layer_names(ctx.world);
    let mut labels: Vec<_> = names.iter().map(|name| layer_label(name)).collect();
    labels.push(tr(NEW));
    let own: Vec<_> = entities
        .iter()
        .copied()
        .filter(|it| can_inherit(ctx, *it))
        .collect();
    if !own.is_empty() {
        labels.push(tr(INHERIT));
    }
    let current = shared_layer(ctx, entities);
    let shown = current.as_deref().map(layer_label);
    let Some(chosen) = choice(ui, tr("Layer"), shown, &labels) else {
        return;
    };
    match names.get(chosen) {
        Some(name) => set_layer(ctx, entities, name),
        None if labels[chosen] == tr(INHERIT) => {
            let changes = own.into_iter().map(RemoveComponent::new::<Layer>);
            run_all(ctx, tr("Change the layer"), changes);
        }
        None => {
            ui.data_mut(|data| data.insert_temp(writing, true));
        }
    }
}

/// Whether the entity has a layer of its own instead of the one of its parent.
fn can_inherit(ctx: &PanelContext, entity: Entity) -> bool {
    ctx.world.get::<Layer>(entity).is_some() && parent_of(ctx.world, entity).is_some()
}

/// `None` if they are not all in the same one.
fn shared_layer(ctx: &PanelContext, entities: &[Entity]) -> Option<String> {
    let mut layers = entities.iter().map(|it| layer_of(ctx.world, *it));
    let first = layers.next()?;
    layers.all(|layer| layer == first).then_some(first)
}

fn new_layer(ui: &mut Ui, ctx: &mut PanelContext, entities: &[Entity], writing: Id) {
    let space = vec2(ui.available_width(), size::FIELD);
    let (area, _): (Rect, _) = ui.allocate_exact_size(space, Sense::hover());
    let written = write_over(ui, writing.with("text"), area, "");
    if written == Written::NotYet {
        return;
    }
    ui.data_mut(|data| data.remove::<bool>(writing));
    if let Written::Done(name) = written
        && !name.trim().is_empty()
    {
        set_layer(ctx, entities, name.trim());
    }
}

fn set_layer(ctx: &mut PanelContext, entities: &[Entity], name: &str) {
    let layer = Layer(name.to_owned());
    let changes = entities.iter().map(|it| SetComponent::new(*it, &layer));
    run_all(ctx, tr("Change the layer"), changes);
}
