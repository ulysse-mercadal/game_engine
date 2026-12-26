use crate::dab::DabPlace;
use crate::symmetry::Side;
use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use glam::{Affine3A, Quat, Vec2, Vec3, Vec3Swizzles};
use std::f32::consts::TAU;
use std::fmt;
use std::sync::Arc;

/// How bright each color looks, from red to blue.
const BRIGHTNESS: Vec3 = Vec3::new(0.2126, 0.7152, 0.0722);

/// The color of a pattern at a place, where 0 to 1 is once the pattern, from its bottom left. It goes on around.
pub type Pattern = Arc<dyn Fn(Vec2) -> Vec3 + Send + Sync>;

/// How the image of a brush is laid on the surface.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum Laying {
    /// It goes with the brush, as the user sees it.
    #[default]
    View,
    /// It goes with the brush, flat on the surface.
    Surface,
    /// It does not move on the screen while the brush goes over it.
    Screen,
    /// It does not move on the object, from its three sides.
    Object,
    /// As `View`, but from another part of the image each time that the brush touches the surface.
    Random,
}

/// How an image changes what a brush does.
#[derive(Reflect, Clone, Copy, Debug, PartialEq)]
#[reflect(Default)]
pub struct TextureLook {
    pub laying: Laying,
    /// How much it turns, in degrees, counterclockwise.
    pub angle: f32,
    /// Whether its top goes where the brush goes. Not with `Screen` or `Object`.
    pub follows: bool,
    /// Whether it turns at random each time that the brush touches the surface. Not with `Screen` or `Object`.
    pub is_random: bool,
    /// How large it is: 1 for the width of the brush, or for a meter with `Object`. With `Screen`, the width where the
    /// stroke starts. The last one is only for `Object`.
    pub size: Vec3,
    /// The colors say which way the surface goes: red to the right, green to the top and blue outside, and the middle
    /// for no move. Otherwise what is dark is weaker. Only for the brushes that can, and not with `Object`.
    pub is_relief: bool,
}

/// What the user sees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SculptCamera {
    /// From the mesh to the eye: X is the right of the screen, Y its top, and Z goes to the user.
    pub to_eye: Affine3A,
    /// Whether what is far looks as large as what is close.
    pub is_flat: bool,
}

/// The texture of a brush.
#[derive(Clone)]
pub struct SculptTexture {
    pub pattern: Pattern,
    pub look: TextureLook,
    /// `None` if nobody looks.
    pub camera: Option<SculptCamera>,
    /// How many meters a length of 1 along each axis of the mesh is.
    pub meters: Vec3,
    /// Another one gives another chance.
    pub seed: u32,
}

/// What a stroke did before it touches the surface again, for its texture.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Trace {
    /// Where the user moves the brush. Zero until they do.
    pub way: Vec3,
    /// How many times the brush touched the surface.
    pub count: u32,
    /// See [`SculptTexture::size_on_screen`].
    pub on_screen: f32,
}

/// A texture for one time that the brush touches the surface, on one side of the symmetry.
pub(crate) struct Laid<'a> {
    texture: &'a SculptTexture,
    look: TextureLook,
    side: Side,
    /// Where the user holds the brush.
    place: DabPlace,
    right: Vec3,
    up: Vec3,
    outside: Vec3,
    /// See [`Trace::on_screen`].
    on_screen: f32,
    /// -1 for a mesh that is drawn as in a mirror, or 1.
    hand: f32,
    /// How far the pattern is moved.
    offset: Vec2,
}

impl Default for TextureLook {
    fn default() -> Self {
        Self {
            laying: Laying::default(),
            angle: 0.0,
            follows: false,
            is_random: false,
            size: Vec3::ONE,
            is_relief: false,
        }
    }
}

impl fmt::Debug for SculptTexture {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut shown = formatter.debug_struct("SculptTexture");
        shown.field("look", &self.look).finish_non_exhaustive()
    }
}

impl TextureLook {
    /// The settings that count for how it is laid. What does not go with the brush does not turn with it, and an image
    /// that is laid from three sides cannot say where the surface goes.
    pub fn used(self) -> Self {
        let goes_along = !matches!(self.laying, Laying::Screen | Laying::Object);
        Self {
            follows: self.follows && goes_along,
            is_random: self.is_random && goes_along,
            is_relief: self.is_relief && self.laying != Laying::Object,
            ..self
        }
    }
}

impl SculptCamera {
    /// Whether the mesh is drawn as in a mirror, because its object has a size below zero.
    fn is_mirrored(&self) -> bool {
        self.to_eye.matrix3.determinant() < 0.0
    }

    /// A direction of the eye, in the mesh, with a length of 1.
    ///
    /// # Arguments
    ///
    /// * `way` - The direction.
    fn way(&self, way: Vec3) -> Vec3 {
        let way = self.to_eye.matrix3.inverse() * way;
        way.normalize_or_zero()
    }

    /// How much larger than in the mesh a length looks at a place.
    ///
    /// # Arguments
    ///
    /// * `place` - The place.
    fn scale_at(&self, place: Vec3) -> f32 {
        let size = self.to_eye.matrix3.determinant().abs().cbrt();
        size / self.depth(self.to_eye.transform_point3(place))
    }

    /// Where a place is on the screen, from its middle.
    ///
    /// # Arguments
    ///
    /// * `place` - The place.
    fn on_screen(&self, place: Vec3) -> Vec2 {
        let seen = self.to_eye.transform_point3(place);
        seen.xy() / self.depth(seen)
    }

    /// What the size of something is divided by, for how far it is.
    ///
    /// # Arguments
    ///
    /// * `seen` - Where it is for the eye.
    fn depth(&self, seen: Vec3) -> f32 {
        if self.is_flat {
            1.0
        } else {
            (-seen.z).max(f32::EPSILON)
        }
    }
}

impl SculptTexture {
    /// How large the image is on the screen, if it does not move there. This is kept during a stroke.
    ///
    /// # Arguments
    ///
    /// * `place` - Where the brush touches the surface first.
    pub(crate) fn size_on_screen(&self, place: &DabPlace) -> f32 {
        let scale = self.camera.map_or(1.0, |it| it.scale_at(place.center));
        (place.radius * scale).max(f32::MIN_POSITIVE)
    }

    /// Lays it below the brush.
    ///
    /// # Arguments
    ///
    /// * `side` - The side of the symmetry.
    /// * `place` - Where the user holds the brush.
    /// * `normal` - Where the surface looks on this side.
    /// * `trace` - What the stroke did before.
    pub(crate) fn laid(&self, side: Side, place: DabPlace, normal: Vec3, trace: Trace) -> Laid<'_> {
        let look = self.look.used();
        let normal = side.turn.transpose() * normal;
        let outside = match (look.laying, self.camera) {
            (Laying::Surface, _) => normal,
            (Laying::Screen, Some(camera)) => camera.way(Vec3::Z),
            _ if place.view != Vec3::ZERO => place.view,
            _ => normal,
        };
        let outside = outside.normalize_or(Vec3::Y);
        let followed = if look.follows { trace.way } else { Vec3::ZERO };
        let above = self.camera.map_or(top_for(outside), |it| it.way(Vec3::Y));
        let flat = |way: Vec3| way.reject_from_normalized(outside).try_normalize();
        let up = flat(followed).or_else(|| flat(above));
        let up = up.unwrap_or_else(|| outside.any_orthonormal_vector());
        let chance = |use_of_it| random(self.seed, trace.count, use_of_it);
        let turned = if look.is_random { chance(0) * TAU } else { 0.0 };
        let is_mirrored = self.camera.is_some_and(|it| it.is_mirrored());
        let hand = if is_mirrored { -1.0 } else { 1.0 };
        let turn = Quat::from_axis_angle(outside, hand * (look.angle.to_radians() + turned));
        let up = turn * up;
        Laid {
            texture: self,
            look,
            side,
            place,
            on_screen: trace.on_screen,
            right: up.cross(outside) * hand,
            up,
            outside,
            hand,
            offset: match look.laying {
                Laying::Random => Vec2::new(chance(1), chance(2)),
                _ => Vec2::ZERO,
            },
        }
    }
}

impl Laid<'_> {
    /// How strong the brush is at a place, and which way it moves the surface if the pattern says it.
    ///
    /// # Arguments
    ///
    /// * `position` - The place.
    /// * `normal` - Where the surface looks there.
    pub fn at(&self, position: Vec3, normal: Vec3) -> (f32, Option<Vec3>) {
        let color = self.color(position, normal);
        if !self.look.is_relief {
            return (color.dot(BRIGHTNESS).clamp(0.0, 1.0), None);
        }
        let way = color * 2.0 - 1.0;
        let way = self.right * way.x + self.up * way.y + self.outside * way.z;
        (1.0, Some(self.side.turn * way))
    }

    /// The color of the pattern at a place.
    ///
    /// # Arguments
    ///
    /// * `position` - The place.
    /// * `normal` - Where the surface looks there.
    fn color(&self, position: Vec3, normal: Vec3) -> Vec3 {
        let back = self.side.turn.transpose();
        let place = back * (position - self.side.shift);
        let size = self.look.size.max(Vec3::splat(f32::MIN_POSITIVE));
        if self.look.laying == Laying::Object {
            return self.around(place * self.texture.meters / size, back * normal);
        }
        let seen = self.seen(place) / size.xy();
        (self.texture.pattern)(seen * 0.5 + 0.5 + self.offset)
    }

    /// Where a place is in the image, to the right then to the top, in radiuses of the brush.
    ///
    /// # Arguments
    ///
    /// * `place` - The place, on the side of the user.
    fn seen(&self, place: Vec3) -> Vec2 {
        let camera = self.texture.camera;
        if let Some(camera) = camera.filter(|_| self.look.laying == Laying::Screen) {
            return self.turned_back(camera.on_screen(place)) / self.on_screen;
        }
        let beside = place - self.place.center;
        let seen = Vec2::new(beside.dot(self.right), beside.dot(self.up));
        seen / self.place.radius.max(f32::MIN_POSITIVE)
    }

    /// Where a place of the screen or of a side is in the image, that is turned there.
    ///
    /// # Arguments
    ///
    /// * `place` - The place.
    fn turned_back(&self, place: Vec2) -> Vec2 {
        Vec2::from_angle(-self.look.angle.to_radians()).rotate(place)
    }

    /// The color of a pattern that is laid on the six sides of the object, more of those that the surface looks to.
    ///
    /// # Arguments
    ///
    /// * `place` - The place, once the size counts.
    /// * `normal` - Where the surface looks there.
    fn around(&self, place: Vec3, normal: Vec3) -> Vec3 {
        let shares = normal * normal;
        let [x, y, z] = normal.to_array().map(f32::signum);
        let sides = [
            (shares.x, Vec2::new(-place.z * x, place.y)),
            (shares.y, Vec2::new(place.x, -place.z * y)),
            (shares.z, Vec2::new(place.x * z, place.y)),
        ];
        let colors = sides.into_iter().filter(|(share, _)| *share > 0.0);
        let colors = colors.map(|(share, place)| {
            let seen = Vec2::new(place.x * self.hand, place.y);
            (self.texture.pattern)(self.turned_back(seen)) * share
        });
        colors.sum::<Vec3>() / shares.element_sum().max(f32::MIN_POSITIVE)
    }
}

/// What is up for someone who looks at a surface: the top of the scene, or its back if they look at it from above or
/// from below.
///
/// # Arguments
///
/// * `outside` - Where they are from the surface, with a length of 1.
pub fn top_for(outside: Vec3) -> Vec3 {
    /// How close to the top counts as above.
    const ABOVE: f32 = 0.9;
    if outside.y.abs() > ABOVE {
        Vec3::NEG_Z
    } else {
        Vec3::Y
    }
}

/// A number from 0 to 1 that looks like it has nothing to do with the others, but is always the same.
///
/// # Arguments
///
/// * `seed` - The one of the stroke.
/// * `count` - Which time it is.
/// * `use_of_it` - What it is for.
fn random(seed: u32, count: u32, use_of_it: u32) -> f32 {
    let mut bits = count.wrapping_mul(3).wrapping_add(use_of_it);
    bits ^= seed.wrapping_mul(0x9e37_79b9);
    for factor in [0x7feb_352d, 0x846c_a68b] {
        bits = (bits ^ (bits >> 16)).wrapping_add(0x9e37_79b9);
        bits = bits.wrapping_mul(factor);
    }
    (bits >> 8) as f32 / (1 << 24) as f32
}
