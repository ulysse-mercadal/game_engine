use edit_mesh_types::{EditMesh, EditableMesh, StoredMesh};
use editor_api::WorldView;
use editor_api::ui_kit::tr;
use engine_api::Assets;
use engine_api::ecs::Entity;
use glam::{Affine3A, Vec3};
use mesh_tools_types::Ray;
use scene_types::{DrawnMeshes, GlobalTransform, MeshInstance};
use sculpt_types::{DabPlace, SculptSymmetry};
use std::sync::Arc;

/// The mesh that the user sculpts.
pub struct Target {
    pub object: Entity,
    /// The one of the mesh.
    pub path: String,
    pub mesh: Arc<EditMesh>,
    pub space: Space,
}

/// Where an object is in the world, for what the user does there to be done in the space of its mesh.
#[derive(Clone, Copy, Debug)]
pub struct Space {
    pub to_world: Affine3A,
    pub to_mesh: Affine3A,
    /// The length in the world of a length of 1 in the mesh. The mean of its axes, if they are not the same.
    scale: f32,
}

/// Why nothing can be sculpted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Missing {
    /// Nothing that is selected has a mesh.
    Object,
    /// The mesh of this object comes from a file, which the user cannot change.
    Editable(Entity),
    /// The mesh is not read yet.
    Mesh,
    /// The object has a side without a length.
    Flat,
}

impl Missing {
    /// What the user can do about it.
    pub fn help(self) -> &'static str {
        match self {
            Self::Object => tr("Select an object that has a mesh"),
            Self::Editable(_) => tr("This mesh comes from a file. Make it editable to sculpt it."),
            Self::Mesh => tr("The mesh is not read yet."),
            Self::Flat => tr("The object is flat. Give a size to all its sides."),
        }
    }
}

impl Target {
    /// What the user sculpts: the last object that they selected.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `selected` - The object.
    ///
    /// # Errors
    ///
    /// If nothing can be sculpted.
    pub fn find(world: WorldView, selected: Option<Entity>) -> Result<Self, Missing> {
        let object = selected.ok_or(Missing::Object)?;
        let Some(mesh) = world.get::<EditableMesh>(object) else {
            let is_drawn = world.get::<MeshInstance>(object).is_some()
                || world.get::<DrawnMeshes>(object).is_some();
            return Err(match is_drawn {
                true => Missing::Editable(object),
                false => Missing::Object,
            });
        };
        let path = mesh.path.clone();
        let assets = world.resource::<Assets>().ok_or(Missing::Mesh)?;
        let mesh = assets.get::<StoredMesh>(&path).ok_or(Missing::Mesh)?;
        let mesh = mesh.0.clone();
        let place = world.get::<GlobalTransform>(object);
        let place = place.map_or(Affine3A::IDENTITY, |place| place.affine);
        Ok(Self {
            object,
            path,
            mesh,
            space: Space::new(place).ok_or(Missing::Flat)?,
        })
    }
}

impl Space {
    /// The space of an object. `None` if it is flat.
    ///
    /// # Arguments
    ///
    /// * `to_world` - Where it is.
    fn new(to_world: Affine3A) -> Option<Self> {
        let volume = to_world.matrix3.determinant().abs();
        let to_mesh = to_world.inverse();
        (volume > 0.0 && to_mesh.is_finite()).then(|| Self {
            to_world,
            to_mesh,
            scale: volume.cbrt(),
        })
    }

    /// The same ray in the mesh. Distances along it stay the same.
    ///
    /// # Arguments
    ///
    /// * `origin` - Where it starts, in the world.
    /// * `direction` - Where it goes.
    pub fn ray(&self, origin: Vec3, direction: Vec3) -> Ray {
        Ray {
            origin: self.to_mesh.transform_point3(origin),
            direction: self.to_mesh.transform_vector3(direction),
        }
    }

    /// Where a surface of the mesh looks, with a length of 1.
    ///
    /// # Arguments
    ///
    /// * `normal` - Where it looks in the world.
    pub fn normal(&self, normal: Vec3) -> Vec3 {
        (self.to_world.matrix3.transpose() * normal).normalize_or_zero()
    }

    /// The same length in the mesh.
    ///
    /// # Arguments
    ///
    /// * `length` - In the world.
    pub fn length(&self, length: f32) -> f32 {
        length / self.scale
    }

    /// The same symmetry in the mesh. An object can be larger along an axis than along another one.
    ///
    /// # Arguments
    ///
    /// * `symmetry` - The one that the user chose, in meters.
    pub fn symmetry(&self, symmetry: SculptSymmetry) -> SculptSymmetry {
        SculptSymmetry {
            distance: symmetry.distance / self.meters(),
            ..symmetry
        }
    }

    /// How many meters a length of 1 along each axis of the mesh is.
    pub fn meters(&self) -> Vec3 {
        let axes = Vec3::AXES.map(|axis| self.to_world.transform_vector3(axis).length());
        Vec3::from(axes)
    }

    /// The same place of a brush in the mesh.
    ///
    /// # Arguments
    ///
    /// * `place` - Where it is in the world.
    pub fn dab(&self, place: DabPlace) -> DabPlace {
        let turned = |direction| self.to_mesh.transform_vector3(direction);
        DabPlace {
            center: self.to_mesh.transform_point3(place.center),
            radius: self.length(place.radius),
            motion: turned(place.motion),
            drag: turned(place.drag),
            turn: place.turn * self.to_mesh.matrix3.determinant().signum(),
            view: turned(place.view).normalize_or_zero(),
            pressure: place.pressure,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_repeated_is_as_far_along_each_axis_of_a_stretched_object() {
        let sizes = Vec3::new(2.0, 1.0, 0.5);
        let space = Space::new(Affine3A::from_scale(sizes)).unwrap();
        let chosen = SculptSymmetry {
            distance: Vec3::new(1.0, 2.0, 3.0),
            ..SculptSymmetry::NONE
        };
        assert_eq!(space.symmetry(chosen).distance * sizes, chosen.distance);
    }
}
