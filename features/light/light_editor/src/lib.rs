//! How the editor shows lights.

use editor_api::ui_kit::{Icon, Language};
use editor_api::{
    ComponentLook, CountLabel, CountLabels, EditorPlugin, EditorRegistrar, FieldKind, FieldLook,
    WorldView, export_editor_plugin,
};
use engine_api::Manifest;
use engine_api::ecs::Entity;
use glam::Vec3;
use light_types::{ACTIVE_LIGHTS, LEFT_OUT_LIGHTS, PointLight};
use scene_types::GlobalTransform;
use std::f32::consts::TAU;

#[derive(Default)]
struct LightEditor;

export_editor_plugin!(LightEditor);

impl EditorPlugin for LightEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("light_editor", env!("CARGO_PKG_VERSION")).depends_on("light")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        register_counts(registrar);
        let color = FieldLook::new("color", "Color").kind(FieldKind::Color);
        let shadows = shadows();
        let layers = FieldLook::new("layers", "Lit layers").kind(FieldKind::Layer);
        let layers = layers.absent("All layers").closed();
        let temperature = FieldLook::new("temperature", "Temperature")
            .unit("K")
            .decimals(0)
            .limits(1000.0, 15000.0)
            .starts_at(6500.0)
            .absent("From the color");
        registrar.component(
            ComponentLook::new("light.point", Icon::PointLight)
                .named("Point light")
                .group("Source", &["temperature", "radius", "mask"])
                .field(color.clone())
                .field(temperature.clone())
                .field(
                    FieldLook::new("intensity", "Intensity")
                        .unit("lm")
                        .at_least(0.0)
                        .decimals(0),
                )
                .field(FieldLook::new("range", "Range").unit("m").at_least(0.0))
                .field(FieldLook::new("radius", "Radius").unit("m").at_least(0.0))
                .field(shadows.clone())
                .field(FieldLook::new("mask", "Mask").kind(FieldKind::File("asset.image")))
                .field(layers.clone())
                .outline(range),
        );
        registrar.component(
            ComponentLook::new("light.directional", Icon::Sun)
                .named("Sun light")
                .field(color)
                .field(temperature)
                .field(
                    FieldLook::new("illuminance", "Illuminance")
                        .unit("lx")
                        .at_least(0.0),
                )
                .field(shadows)
                .field(
                    FieldLook::new("shadow_distance", "Range of the shadows")
                        .unit("m")
                        .at_least(0.0),
                )
                .field(layers),
        );
    }
}

/// Names the counts of lights, for the panel of the statistics.
///
/// # Arguments
///
/// * `registrar` - Where to add the names.
fn register_counts(registrar: &mut EditorRegistrar) {
    for (count, label) in [
        (ACTIVE_LIGHTS, "Active lights"),
        (LEFT_OUT_LIGHTS, "Lights left out"),
    ] {
        registrar.provide::<CountLabels>(Box::new(CountLabel { count, label }));
    }
}

fn shadows() -> FieldLook {
    let quality = FieldLook::new("quality", "Quality");
    let quality = quality.variants(&[("Low", "Low"), ("Medium", "Medium"), ("High", "High")]);
    FieldLook::new("shadows", "Shadows")
        .field(FieldLook::new("is_on", "Cast"))
        .field(quality)
        .field(FieldLook::new("softness", "Softness").limits(0.0, 1.0))
}

const CIRCLE_POINTS: u16 = 96;

/// Three circles where the light stops. Empty if the entity has no such light.
///
/// # Arguments
///
/// * `world` - The world.
/// * `entity` - The light.
fn range(world: WorldView, entity: Entity) -> Vec<Vec<[f32; 3]>> {
    let light = world.get::<PointLight>(entity);
    let place = world.get::<GlobalTransform>(entity);
    let (Some(light), Some(place)) = (light, place) else {
        return Vec::new();
    };
    let axes = [(Vec3::X, Vec3::Y), (Vec3::Y, Vec3::Z), (Vec3::Z, Vec3::X)];
    let circles = axes.map(|(right, up)| {
        let points = (0..=CIRCLE_POINTS).map(|point| {
            let angle = f32::from(point) / f32::from(CIRCLE_POINTS) * TAU;
            let direction = right * angle.cos() + up * angle.sin();
            (place.position() + direction * light.range).to_array()
        });
        points.collect()
    });
    circles.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_api::ecs::World;
    use glam::Affine3A;

    #[test]
    fn the_circles_are_where_the_light_stops() {
        let mut world = World::new();
        let light = PointLight {
            range: 3.0,
            ..PointLight::default()
        };
        let affine = Affine3A::from_translation(Vec3::X);
        let entity = world.spawn((light, GlobalTransform { affine })).unwrap();
        let circles = range(WorldView::new(&world), entity);
        assert_eq!(circles.len(), 3);
        for point in circles.into_iter().flatten() {
            assert!((Vec3::from(point).distance(Vec3::X) - 3.0).abs() < 1e-4);
        }
    }
}
