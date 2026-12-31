use crate::Cursor;
use edit_mesh_types::{Domain, EditMesh};
use engine_api::ecs::Entity;
use glam::{Affine3A, Mat3, Vec3};
use mesh_tools_types::Selection;
use scene_editor_types::{Axes, ToolContext, ToolSettings, parent_of};
use scene_types::GlobalTransform;

/// Where the selection of a mesh looks, in the mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Facing {
    normal: Vec3,
    /// The direction of the first selected edge. It has no length if there is none.
    edge: Vec3,
}

impl Facing {
    /// Where the selection of a mesh looks.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    pub fn of(mesh: &EditMesh) -> Self {
        let selection = Selection::of(mesh);
        let edge = selection.elements(Domain::Edge).next();
        let edge = edge.map(|edge| {
            let [start, end] = mesh.edges()[edge as usize].map(|end| mesh.position(end));
            end - start
        });
        Self {
            normal: selection.normal(mesh),
            edge: edge.unwrap_or(Vec3::ZERO),
        }
    }

    /// The axes with Y out of the selection and X along its edge, in the world.
    ///
    /// # Arguments
    ///
    /// * `place` - Where the object of the mesh is.
    pub fn axes(self, place: &Affine3A) -> Affine3A {
        let normal = Mat3::from(place.matrix3).inverse().transpose() * self.normal;
        let normal = normal.normalize_or(Vec3::Y);
        let edge = place.transform_vector3(self.edge);
        let ways = [edge, Vec3::X, Vec3::Z].into_iter();
        let mut ways = ways.map(|way| way.normalize_or_zero().reject_from_normalized(normal));
        let across = ways.find(|way| way.length() > 0.1);
        let across = across.unwrap_or(Vec3::X).normalize();
        Affine3A::from_mat3(Mat3::from_cols(across, normal, across.cross(normal)))
    }
}

/// What gives the [local axes](crate::HeldAxis::is_local) that the user chose to work along. They are those of the
/// object if they chose the ones of the world, for the keys to go from one to the other.
///
/// # Arguments
///
/// * `ctx` - Where the user works.
/// * `object` - The object that they change.
/// * `place` - Where it is.
/// * `facing` - Gives where the selection looks. `None` for the objects themselves.
pub fn chosen_axes(
    ctx: &mut ToolContext,
    object: Entity,
    place: &Affine3A,
    facing: Option<&dyn Fn() -> Facing>,
) -> Affine3A {
    match ctx.session.get_or_default::<ToolSettings>().axes {
        Axes::World | Axes::Local => *place,
        Axes::Normal => facing.map_or(*place, |facing| facing().axes(place)),
        Axes::View => {
            let (up, back) = (ctx.projection.up(), -ctx.projection.forward());
            Affine3A::from_mat3(Mat3::from_cols(up.cross(back), up, back))
        }
        Axes::Cursor => Affine3A::from_quat(ctx.session.get_or_default::<Cursor>().turn),
        Axes::Parent => {
            let parent = parent_of(ctx.world, object);
            let parent = parent.and_then(|it| Some(ctx.world.get::<GlobalTransform>(it)?.affine));
            parent.unwrap_or(Affine3A::IDENTITY)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Lesson;
    use glam::Quat;

    /// X stays along the surface even if the object is stretched, and Z closes the three axes.
    #[test]
    fn the_axes_of_a_face_go_out_of_it() {
        let lesson = Lesson {
            chosen: Lesson::TOP,
            ..Lesson::PLAIN
        };
        let turn = Quat::from_rotation_x(0.7);
        let size = Vec3::new(1.0, 3.0, 0.5);
        let place = Affine3A::from_scale_rotation_translation(size, turn, Vec3::ONE);
        let axes = Mat3::from(Facing::of(&lesson.cube()).axes(&place).matrix3);
        assert!(axes.y_axis.distance(turn * Vec3::Y) < 1e-5);
        assert!(axes.x_axis.dot(axes.y_axis).abs() < 1e-5);
        assert!((axes.determinant() - 1.0).abs() < 1e-5);
    }
}
