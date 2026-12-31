use editor_api::egui::{Pos2, vec2};
use glam::{Mat3, Quat, Vec3};
use modeling_editor_types::Cursor;
use scene_editor_types::{Ray, ToolContext};

/// The plane that a shape is drawn on. Places on it are given along its own axes: X and Z are in the
/// plane, and Y goes out of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorkPlane {
    /// From the axes of the plane to those of the world.
    pub turn: Quat,
    /// How far it is from the origin of the world, along its Y.
    pub level: f32,
}

impl WorkPlane {
    /// The plane that goes through a point.
    ///
    /// # Arguments
    ///
    /// * `point` - The point.
    /// * `up` - The direction that goes out of the plane, of length 1.
    fn new(point: Vec3, up: Vec3) -> Self {
        let along = if up.x.abs() > 0.9 { Vec3::Z } else { Vec3::X };
        let right = along.reject_from_normalized(up).normalize();
        let axes = Mat3::from_cols(right, up, right.cross(up));
        Self {
            turn: Quat::from_mat3(&axes),
            level: point.dot(up),
        }
    }

    /// The plane to draw on from a place of the screen: the surface that is there, or else the
    /// horizontal plane of the cursor. If that one is seen from its side, the one that faces the user.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where the user works.
    /// * `pointer` - The place.
    pub fn under(ctx: &mut ToolContext, pointer: Pos2) -> Self {
        /// The sine of the smallest angle to draw on a plane.
        const FLATTEST: f32 = 0.05;
        if let Some((point, up)) = surface(ctx, pointer) {
            return Self::new(point, up);
        }
        let cursor = ctx.session.get_or_default::<Cursor>().place;
        let ray = ctx.projection.ray(pointer);
        let level = Self::new(cursor, Vec3::Y);
        let is_flat = ray.direction.normalize_or_zero().y.abs() < FLATTEST;
        if !is_flat && level.hit(&ray).is_some() {
            return level;
        }
        let view = ctx.projection.forward();
        let axes = [Vec3::X, Vec3::Y, Vec3::Z];
        let faces = |axis: &Vec3| axis.dot(view).abs();
        let axis = axes
            .into_iter()
            .max_by(|a, b| faces(a).total_cmp(&faces(b)));
        let axis = axis.unwrap_or(Vec3::Y);
        Self::new(cursor, -axis * axis.dot(view).signum())
    }

    /// Where a ray goes through the plane, along the axes of the plane. `None` if it does not.
    ///
    /// # Arguments
    ///
    /// * `ray` - The ray.
    pub fn hit(&self, ray: &Ray) -> Option<Vec3> {
        let to_plane = self.turn.inverse();
        let [origin, direction] = [ray.origin, ray.direction].map(|it| to_plane * it);
        let far = (self.level - origin.y) / direction.y;
        let point = origin + direction * far;
        let point = Vec3::new(point.x, self.level, point.z);
        (far > ray.start && point.is_finite()).then_some(point)
    }

    /// How far out of the plane a ray goes, where it is the closest to the line that leaves the plane
    /// at a point. `None` if the ray almost follows that line.
    ///
    /// # Arguments
    ///
    /// * `point` - The point, along the axes of the plane.
    /// * `ray` - The ray.
    pub fn height(&self, point: Vec3, ray: &Ray) -> Option<f32> {
        /// The square of the sine of the smallest angle.
        const NARROWEST: f32 = 0.01;
        let up = self.turn * Vec3::Y;
        let direction = ray.direction.normalize_or_zero();
        let from = ray.origin - self.turn * point;
        let across = direction.dot(up);
        let apart = 1.0 - across * across;
        (apart > NARROWEST).then(|| (from.dot(up) - from.dot(direction) * across) / apart)
    }
}

/// A point of the surface that is seen at a place of the screen, and the direction out of it.
///
/// The surface is also looked at around that place. The side that looks the most like the others is the
/// right one: another one can go over the border of a face.
///
/// # Arguments
///
/// * `ctx` - Where the user works.
/// * `pointer` - The place.
fn surface(ctx: &ToolContext, pointer: Pos2) -> Option<(Vec3, Vec3)> {
    const AROUND: f32 = 2.0;
    let center = (ctx.surface)(pointer)?;
    let around = [vec2(AROUND, 0.0), vec2(0.0, AROUND)];
    let around = [around[0], around[1], -around[0], -around[1]];
    let around = around.map(|by| (ctx.surface)(pointer + by).map(|point| point - center));
    let side = |index: usize| {
        let (one, next) = (around[index]?, around[(index + 1) % around.len()]?);
        one.cross(next).try_normalize()
    };
    let sides: Vec<_> = (0..around.len()).filter_map(side).collect();
    let likeness = |side: &Vec3| -> f32 { sides.iter().map(|other| other.dot(*side)).sum() };
    let up = sides
        .iter()
        .copied()
        .max_by(|a, b| likeness(a).total_cmp(&likeness(b)))?;
    let view = ctx.projection.ray(pointer).direction;
    Some((center, if up.dot(view) > 0.0 { -up } else { up }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ray from a point to another one.
    ///
    /// # Arguments
    ///
    /// * `from` - Where it starts.
    /// * `to` - A point that it goes through.
    fn ray(from: Vec3, to: Vec3) -> Ray {
        Ray {
            origin: from,
            direction: to - from,
            start: 0.0,
        }
    }

    #[test]
    fn a_ray_hits_a_plane_that_is_turned() {
        for up in [Vec3::Y, Vec3::NEG_X, Vec3::new(1.0, 2.0, 3.0).normalize()] {
            let origin = Vec3::new(0.5, 1.0, -2.0);
            let plane = WorkPlane::new(origin, up);
            assert!((plane.turn * Vec3::Y).distance(up) < 1e-5);
            let target = origin + plane.turn * Vec3::new(0.3, 0.0, 0.7);
            let eye = origin + up * 4.0 + Vec3::splat(0.5);
            let hit = plane.hit(&ray(eye, target)).unwrap();
            assert!((plane.turn * hit).distance(target) < 1e-4);
            assert_eq!(plane.hit(&ray(eye, eye + up)), None);
            let above = target + up * 1.5;
            let side = above + plane.turn * Vec3::X * 3.0;
            let height = plane.height(hit, &ray(side, above)).unwrap();
            assert!((height - 1.5).abs() < 1e-4);
            assert_eq!(plane.height(hit, &ray(target + up, target)), None);
        }
    }
}
