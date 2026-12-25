//! Chooses what each light looks at to find what it does not reach.

use crate::atlas::{Atlas, SIDE};
use glam::{Affine3A, Vec3};
use light_render_types::{CASCADES, MAX_SHADOW_MAPS, ShadowMap, ShadowUniform};
use light_types::{DirectionalLight, PointLight, ShadowQuality, Shadows};
use render_api::{Lens, Viewpoint};

/// Sides of a cube around a point light, with the direction that is up in each map.
const SIDES: [(Vec3, Vec3); 6] = [
    (Vec3::X, Vec3::Y),
    (Vec3::NEG_X, Vec3::Y),
    (Vec3::Y, Vec3::Z),
    (Vec3::NEG_Y, Vec3::Z),
    (Vec3::Z, Vec3::Y),
    (Vec3::NEG_Z, Vec3::Y),
];

/// Tangent of half the angle of a side. A little more than the 45 degrees that it needs,
/// for the blur to find the neighbors.
const SIDE_TANGENT: f32 = 1.05;
/// Nothing closer to a point light has a shadow.
const CLOSEST: f32 = 0.02;
/// Around what the eye sees, for the maps of the sun. Their edge is not used, see
/// `INSIDE` in `shadows.wgsl`.
const MARGIN: f32 = 1.06;
/// How far towards the sun objects still have a shadow.
const TOWARDS_SUN: f32 = 1000.0;
/// The maps of a sun move by a fraction of their size, or their edges would shimmer when
/// the eye moves. It is a whole number of pixels for every quality.
const STEPS: f32 = 128.0;

/// Eye that the maps of the sun follow.
#[derive(Clone, Copy)]
pub struct Eye {
    pub viewpoint: Viewpoint,
    /// Width of the image over its height.
    pub ratio: f32,
}

/// The shadow maps of a frame.
#[derive(Default)]
pub struct ShadowPlan {
    maps: Vec<Planned>,
}

struct Planned {
    eye: Viewpoint,
    /// In parts of the atlas, see [`SIDE`].
    size: u32,
    width: f32,
    softness: f32,
    layers: u32,
    reach: Option<(Vec3, f32)>,
}

/// Which maps belong to a light.
#[derive(Clone, Copy, Default)]
pub struct MapRange {
    pub first: u32,
    pub count: u32,
}

impl ShadowPlan {
    /// Adds the maps of a light that comes from one direction, and returns which ones
    /// they are. The first map covers what is closest to the eye, and each next one is
    /// larger.
    ///
    /// Adds none, and returns an empty range, if the light has no shadows, if its
    /// shadow distance is not positive and finite, without an eye, or if there is not
    /// enough room for all of them.
    ///
    /// # Arguments
    ///
    /// * `light` - The light.
    /// * `direction` - Where the light goes.
    /// * `layers` - The layers that the light reaches, one bit for each.
    /// * `eye` - What the camera sees. Without one, there are no shadows.
    pub fn sun(
        &mut self,
        light: &DirectionalLight,
        direction: Vec3,
        layers: u32,
        eye: Option<Eye>,
    ) -> MapRange {
        let distance = light.shadow_distance;
        let Some(eye) = eye.filter(|_| distance > 0.0 && distance.is_finite()) else {
            return MapRange::default();
        };
        let maps = spheres(eye, distance).map(|(center, radius)| {
            let sphere = (center, radius * MARGIN);
            Planned {
                size: cells(light.shadows.quality, SIDE / 2),
                softness: light.shadows.softness,
                layers,
                reach: None,
                width: 2.0 * sphere.1,
                eye: from_sun(sphere, direction),
            }
        });
        self.add(&light.shadows, maps)
    }

    /// Adds the maps of a light that goes in every direction, one for each side of it,
    /// and returns which ones they are.
    ///
    /// Adds none, and returns an empty range, if the light has no shadows, or if there
    /// is not enough room for all of them.
    ///
    /// # Arguments
    ///
    /// * `light` - The light.
    /// * `position` - Where the light is.
    /// * `layers` - The layers that the light reaches, one bit for each.
    pub fn point(&mut self, light: &PointLight, position: Vec3, layers: u32) -> MapRange {
        let maps = SIDES.map(|(forward, up)| Planned {
            size: cells(light.shadows.quality, SIDE / 4),
            softness: light.shadows.softness,
            layers,
            reach: Some((position, light.range)),
            width: 2.0 * SIDE_TANGENT,
            eye: Viewpoint {
                place: looking(position, forward, up),
                lens: Lens::Perspective {
                    field_of_view: 2.0 * SIDE_TANGENT.atan(),
                },
                near: light.radius.max(CLOSEST),
            },
        });
        self.add(&light.shadows, maps)
    }

    /// Adds the maps of a light. Does nothing if it has no shadows, or if there is not
    /// enough room for all of them.
    ///
    /// # Arguments
    ///
    /// * `shadows` - The settings of the shadows.
    /// * `maps` - The maps.
    fn add<const N: usize>(&mut self, shadows: &Shadows, maps: [Planned; N]) -> MapRange {
        if !shadows.is_on || self.maps.len() + N > MAX_SHADOW_MAPS {
            return MapRange::default();
        }
        let first = self.maps.len() as u32;
        self.maps.extend(maps);
        let count = N as u32;
        MapRange { first, count }
    }

    /// Gives each map its place in the texture.
    pub fn finish(self) -> (Vec<ShadowMap>, Vec<ShadowUniform>) {
        let sizes: Vec<_> = self.maps.iter().map(|map| map.size).collect();
        let areas = Atlas::pack(sizes);
        let maps = self.maps.into_iter().zip(areas).map(|(map, area)| {
            let projection = map.eye.projection(1.0);
            let uniform = ShadowUniform {
                projection: projection.to_cols_array_2d(),
                area: area.to_array(),
                width: map.width,
                softness: map.softness.clamp(0.0, 1.0),
                padding: [0.0; 2],
            };
            let map = ShadowMap {
                projection,
                area,
                layers: map.layers,
                reach: map.reach,
            };
            (map, uniform)
        });
        maps.unzip()
    }
}

/// Size of a map, from the one for the best quality.
///
/// # Arguments
///
/// * `quality` - The quality that the light asks for.
/// * `best` - Size for the best quality.
fn cells(quality: ShadowQuality, best: u32) -> u32 {
    match quality {
        ShadowQuality::High => best,
        ShadowQuality::Medium => best / 2,
        ShadowQuality::Low => best / 4,
    }
}

/// How far each map goes. What is close to the eye needs more precision, but not all of
/// it.
///
/// # Arguments
///
/// * `near` - Where what the eye sees starts.
/// * `far` - Where the shadows stop.
fn splits(near: f32, far: f32) -> [f32; CASCADES] {
    std::array::from_fn(|index| {
        let part = (index + 1) as f32 / CASCADES as f32;
        let even = near + (far - near) * part;
        let by_ratio = near * (far / near).powf(part);
        even * 0.25 + by_ratio * 0.75
    })
}

/// Center and radius of what each map covers.
///
/// With an orthographic camera, everything has the same size on the image, so what
/// matters is in the middle of what the eye sees. Every map is around that point, and
/// each one goes twice as far as the one before.
///
/// # Arguments
///
/// * `eye` - What the camera sees.
/// * `distance` - How far from the eye the shadows go. Not used with an orthographic camera.
fn spheres(eye: Eye, distance: f32) -> [(Vec3, f32); CASCADES] {
    let Eye { viewpoint, ratio } = eye;
    let position: Vec3 = viewpoint.place.translation.into();
    let ahead = |distance: f32| position + viewpoint.forward() * distance;
    let diagonal = (1.0 + ratio * ratio).sqrt();
    match viewpoint.lens {
        Lens::Perspective { field_of_view } => {
            let corner = (field_of_view / 2.0).tan() * diagonal;
            let mut start = 0.0;
            splits(viewpoint.near.max(distance * 1e-3), distance).map(|end| {
                let (middle, radius) = around(start, end, corner);
                start = end;
                (ahead(middle), radius)
            })
        }
        Lens::Orthographic { height, far } => {
            let middle = ahead((viewpoint.near + far) / 2.0);
            let smallest = height / 2.0 * diagonal;
            std::array::from_fn(|index| (middle, smallest * (1 << index) as f32))
        }
    }
}

/// A sphere around what the eye sees between two distances, as its own distance and its
/// radius. The sphere stays the same when the eye turns.
///
/// # Arguments
///
/// * `start` - The first distance.
/// * `end` - The second distance.
/// * `corner` - How far a corner of the image is from its center, at a distance of 1.
fn around(start: f32, end: f32, corner: f32) -> (f32, f32) {
    let middle = (start + end) / 2.0 * (1.0 + corner * corner);
    let middle = middle.min(end);
    (middle, (end - middle).hypot(end * corner))
}

/// Looks at a sphere in the direction of the light.
///
/// # Arguments
///
/// * `center` - Center of the sphere.
/// * `radius` - Radius of the sphere.
/// * `direction` - Where the light goes.
fn from_sun((center, radius): (Vec3, f32), direction: Vec3) -> Viewpoint {
    let up = match direction.cross(Vec3::Y).length_squared() < 1e-6 {
        true => Vec3::Z,
        false => Vec3::Y,
    };
    let turned = looking(Vec3::ZERO, direction, up);
    let step = 2.0 * radius / STEPS;
    let place = turned.inverse().transform_point3(center);
    let place = (place / step).round() * step;
    let center = turned.transform_point3(place);
    Viewpoint {
        place: looking(center - direction * (TOWARDS_SUN + radius), direction, up),
        lens: Lens::Orthographic {
            height: 2.0 * radius,
            far: TOWARDS_SUN + 2.0 * radius,
        },
        near: 0.0,
    }
}

/// The place of something that looks in a direction.
///
/// # Arguments
///
/// * `from` - Where it is.
/// * `direction` - Where it looks.
/// * `up` - What is above it.
fn looking(from: Vec3, direction: Vec3, up: Vec3) -> Affine3A {
    let eye = glam::camera::rh::view::look_to_mat4(from, direction, up);
    Affine3A::from_mat4(eye).inverse()
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{Vec3Swizzles, Vec4Swizzles};

    /// A camera that looks towards negative Z.
    ///
    /// # Arguments
    ///
    /// * `from` - Where it is.
    fn eye(from: Vec3) -> Eye {
        Eye {
            viewpoint: Viewpoint {
                place: Affine3A::from_translation(from),
                lens: Lens::Perspective { field_of_view: 1.0 },
                near: 0.1,
            },
            ratio: 1.5,
        }
    }

    /// Where a point is in a map, from -1 to 1.
    ///
    /// # Arguments
    ///
    /// * `map` - The map.
    /// * `point` - The point, in the world.
    fn place(map: &ShadowMap, point: Vec3) -> Vec3 {
        let place = map.projection * point.extend(1.0);
        place.xyz() / place.w
    }

    /// The smallest map of the sun that has a point.
    ///
    /// # Arguments
    ///
    /// * `eye` - What the camera sees.
    /// * `distance` - How far the shadows go.
    /// * `point` - The point.
    fn map_around(eye: Eye, distance: f32, point: Vec3) -> Option<ShadowMap> {
        let mut plan = ShadowPlan::default();
        let light = DirectionalLight {
            shadow_distance: distance,
            ..DirectionalLight::default()
        };
        let direction = Vec3::new(-1.0, -2.0, -0.5).normalize();
        plan.sun(&light, direction, 1, Some(eye));
        plan.finish().0.into_iter().find(|map| {
            let place = place(map, point);
            let is_deep = place.z > 0.0 && place.z < 1.0;
            is_deep && place.xy().abs().max_element() < 0.95
        })
    }

    #[test]
    fn the_maps_of_the_sun_cover_what_the_eye_sees() {
        let from = Vec3::new(3.0, 4.0, 5.0);
        for (distance, far) in [(0.2, 100.0), (12.0, 100.0), (99.0, 100.0), (4900.0, 5000.0)] {
            let height = distance * 0.5_f32.tan();
            for [x, y] in [[1.0, 1.0], [-1.0, 1.0], [1.0, -1.0], [0.0, 0.0]] {
                let point = from + Vec3::new(x * height * 1.5, y * height, -distance);
                let map = map_around(eye(from), far, point);
                assert!(map.is_some(), "{point} at {distance}");
            }
        }
    }

    /// The width is that of what the map covers.
    #[test]
    fn a_plan_has_precise_shadows() {
        let mut plan = eye(Vec3::ZERO);
        plan.viewpoint.near = -1000.0;
        plan.viewpoint.lens = Lens::Orthographic {
            height: 10.0,
            far: 1000.0,
        };
        let map = map_around(plan, 100.0, Vec3::new(7.0, 5.0, 0.0)).unwrap();
        let width = 2.0 / map.projection.transpose().x_axis.xyz().length();
        assert!(width < 25.0, "{width}");
    }

    #[test]
    fn a_small_move_does_not_move_the_maps() {
        let light = DirectionalLight::default();
        let map = |from| {
            let mut plan = ShadowPlan::default();
            plan.sun(&light, Vec3::NEG_Y, 1, Some(eye(from)));
            plan.finish().0.remove(3).projection
        };
        assert_eq!(map(Vec3::ZERO), map(Vec3::splat(0.01)));
        assert_ne!(map(Vec3::ZERO), map(Vec3::splat(50.0)));
    }

    #[test]
    fn a_point_light_sees_every_direction() {
        let mut plan = ShadowPlan::default();
        plan.point(&PointLight::default(), Vec3::ONE, 1);
        let (maps, _) = plan.finish();
        for (map, (direction, _)) in maps.iter().zip(SIDES) {
            let place = place(map, Vec3::ONE + direction * 3.0);
            assert!(place.xy().length() < 1e-5, "{place}");
            assert!(place.z > 0.0 && place.z < 1.0, "{place}");
        }
    }

    #[test]
    fn lights_without_room_have_no_shadow() {
        let mut plan = ShadowPlan::default();
        let light = PointLight::default();
        let all = [(); 8].map(|()| plan.point(&light, Vec3::ZERO, 1).count);
        assert_eq!(all, [6, 6, 6, 6, 6, 6, 0, 0]);
        let mut off = light;
        off.shadows.is_on = false;
        assert_eq!(ShadowPlan::default().point(&off, Vec3::ZERO, 1).count, 0);
    }
}
