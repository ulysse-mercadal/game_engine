use glam::Vec3;

/// The angle between two directions of any length, in radians. 0 if one of them has no length.
///
/// # Arguments
///
/// * `one` - The first direction.
/// * `other` - The second one.
pub fn angle_between(one: Vec3, other: Vec3) -> f32 {
    let [one, other] = [one, other].map(|it| {
        let largest = it.abs().max_element();
        (it / largest).normalize_or_zero()
    });
    match one == Vec3::ZERO || other == Vec3::ZERO {
        true => 0.0,
        false => one.angle_between(other),
    }
}
