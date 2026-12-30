use crate::targets::with_mesh;
use crate::{line, provide};
use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use edit_mesh_types::{Domain, EditMesh, EditableMesh};
use editor_api::ui_kit::tr;
use editor_api::{Action, ActionContext, ActionError, ActionLook, EditorRegistrar};
use engine_api::ecs::{Component, Entity, World};
use engine_api::{CommandError, SetComponent};
use glam::{Affine3A, DVec3, Vec3};
use modeling_editor_types::{
    Cursor, InSteps, ModifierBinding, OperationMenu, RightClick, Steps, menus,
};
use scene_types::Transform;
use std::collections::HashSet;

const MENU: OperationMenu = OperationMenu::new("object_tools.origin", "Set the origin", 11)
    .inside(&menus::OBJECT)
    .at_right_click(RightClick::new(30));

/// Adds the tool.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    registrar.action(ActionLook::<SetOrigin>::new("Set the origin"));
    let lines = [
        ("Mesh to the origin", OriginTo::MeshToOrigin),
        ("Origin to the middle", OriginTo::Middle),
        ("Origin to the center of mass", OriginTo::Mass),
        ("Origin to the cursor", OriginTo::Cursor),
    ];
    let lines = lines.map(|(label, to)| {
        let action = SetOrigin {
            to,
            ..SetOrigin::default()
        };
        line(label, &MENU, action)
    });
    provide(registrar, lines);
}

/// Where the origin of an object goes in its mesh.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum OriginTo {
    /// In the middle of the vertices.
    #[default]
    Middle,
    /// Where the shape would stay level on a point, if it was full. If it is open, only its surface
    /// has a weight.
    Mass,
    /// On the 3D cursor, that `modeling.place_cursor` moves.
    Cursor,
    /// It stays where it is, and the mesh moves to have its middle there.
    MeshToOrigin,
}

/// Changes the point that objects turn and grow around. Their mesh and what is below them stay where
/// they are in the world.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "mesh.set_origin")]
pub struct SetOrigin {
    /// Those to change, or the selected ones if there is none.
    pub objects: Vec<Entity>,
    /// Where the origin goes.
    pub to: OriginTo,
}

impl Action for SetOrigin {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        ctx.check_stopped()?;
        with_mesh(ctx, &self.objects).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        let objects = ctx.objects(&self.objects)?;
        let cursor = ctx.session.get_or_default::<Cursor>().0;
        let (changed, to) = (with_mesh(ctx, &self.objects)?, self.to);
        let bindings = ModifierBinding::all(ctx.extensions);
        let change = move |steps: &mut Steps| {
            let mut done = HashSet::new();
            for object in changed {
                let path = steps.mesh(object)?.path;
                if done.insert(path) {
                    let origin = Origin { to, cursor };
                    origin.set(steps, object, &bindings)?;
                }
            }
            Ok(())
        };
        let change = InSteps { objects, change };
        ctx.commands.run(tr("Set the origin"), change);
        Ok(())
    }
}

/// Where the origin of an object goes.
struct Origin {
    to: OriginTo,
    /// Where the cursor is in the world.
    cursor: Vec3,
}

impl Origin {
    /// Changes the origin of an object, and of the others that have the same mesh.
    ///
    /// # Arguments
    ///
    /// * `steps` - What makes the changes.
    /// * `object` - The object.
    /// * `bindings` - How modifiers remember other objects.
    fn set(
        &self,
        steps: &mut Steps,
        object: Entity,
        bindings: &[ModifierBinding],
    ) -> Result<(), CommandError> {
        let stored = steps.mesh(object)?;
        let origin = match self.to {
            OriginTo::Middle | OriginTo::MeshToOrigin => middle(&stored.mesh),
            OriginTo::Mass => center_of_mass(&stored.mesh),
            OriginTo::Cursor => steps.place(object).inverse().transform_point3(self.cursor),
        };
        if !origin.is_finite() {
            return Err(CommandError::new("the object is flat"));
        }
        let mut mesh = stored.mesh.as_ref().clone();
        let places = mesh.positions_mut().iter_mut();
        places.for_each(|place| *place -= origin);
        steps.replace(&stored.path, mesh)?;
        if self.to == OriginTo::MeshToOrigin {
            return Ok(());
        }
        for user in users(steps.world, &stored.path) {
            steps.move_bound(user, Affine3A::from_translation(-origin), bindings)?;
            shift(steps, user, |place| place.rotation * (place.scale * origin))?;
            for child in steps.children(user) {
                shift(steps, child, |_| -origin)?;
            }
        }
        Ok(())
    }
}

/// Moves an object from its parent. It keeps its rotation and its scale.
///
/// # Arguments
///
/// * `steps` - What makes the changes.
/// * `object` - The object. Nothing happens if it has no place.
/// * `by` - How far it goes, from its place.
fn shift(
    steps: &mut Steps,
    object: Entity,
    by: impl FnOnce(&Transform) -> Vec3,
) -> Result<(), CommandError> {
    let place = steps.world.get::<Transform>(object).map(|place| *place);
    let Some(mut place) = place else {
        return Ok(());
    };
    place.translation += by(&place);
    steps.run(SetComponent::new(object, &place)).map(drop)
}

/// The objects that have a mesh.
///
/// # Arguments
///
/// * `world` - Where they are.
/// * `path` - The one of the mesh.
fn users(world: &World, path: &str) -> Vec<Entity> {
    let objects = world.query::<(Entity, &EditableMesh)>();
    let users = objects.iter().filter(|(_, mesh)| mesh.path == path);
    users.map(|(user, _)| user).collect()
}

/// The middle of the vertices of a mesh.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn middle(mesh: &EditMesh) -> Vec3 {
    let places = mesh.positions().iter().map(|place| place.as_dvec3());
    (places.sum::<DVec3>() / mesh.positions().len().max(1) as f64).as_vec3()
}

/// Where a shape would stay level on a point. A closed one is full, only the surface of an open one
/// has a weight, and only the vertices of one without faces.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn center_of_mass(mesh: &EditMesh) -> Vec3 {
    let from = middle(mesh);
    let is_closed = is_closed(mesh);
    let (mut sum, mut weight) = (DVec3::ZERO, 0.0);
    for face in 0..mesh.count(Domain::Face) as u32 {
        let corners: Vec<_> = mesh.face(face).vertices().collect();
        for triangle in mesh.face_triangles(face) {
            let corners = triangle.map(|corner| mesh.position(corners[corner]) - from);
            let [a, b, c] = corners.map(|corner| corner.as_dvec3());
            let (middle, part) = match is_closed {
                true => ((a + b + c) / 4.0, a.dot(b.cross(c))),
                false => ((a + b + c) / 3.0, (b - a).cross(c - a).length()),
            };
            sum += middle * part;
            weight += part;
        }
    }
    let center = from + (sum / weight).as_vec3();
    if center.is_finite() { center } else { from }
}

/// Whether each edge of a mesh is between two faces.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn is_closed(mesh: &EditMesh) -> bool {
    let mut faces = vec![0; mesh.count(Domain::Edge)];
    for face in mesh.faces() {
        face.edges().for_each(|edge| faces[edge as usize] += 1);
    }
    faces.iter().all(|count| *count == 2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mesh_testing::{cube, grid};

    #[test]
    fn a_shape_is_level_on_its_center_of_mass() {
        let far = Affine3A::from_translation(Vec3::X * 6.0);
        let large = Affine3A::from_scale_rotation_translation(
            Vec3::splat(2.0),
            glam::Quat::IDENTITY,
            Vec3::ZERO,
        );
        let two = EditMesh::default().joined(&cube(), large);
        let two = two.joined(&cube(), far);
        assert!((middle(&two).x - 3.0).abs() < 1e-5);
        assert!((center_of_mass(&two).x - 6.0 / 9.0).abs() < 1e-5);
        assert!(center_of_mass(&grid(2)).distance(middle(&grid(2))) < 1e-5);
        let mut hill = grid(20);
        let heights = hill.positions_mut().iter_mut().enumerate();
        heights.for_each(|(index, place)| place.y = (index * 577 % 101) as f32 / 101.0);
        assert!(center_of_mass(&hill).distance(middle(&hill)) < 1.0);
        assert_eq!(center_of_mass(&EditMesh::default()), Vec3::ZERO);
    }
}
