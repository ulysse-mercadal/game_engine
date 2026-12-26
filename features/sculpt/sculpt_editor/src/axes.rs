use crate::target::Space;
use crate::texture::View;
use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use editor_api::egui::Ui;
use editor_api::ui_kit::{Property, segments, tr};
use gizmo_editor_types::turn_of;
use glam::Mat3;

/// Whose axes to use.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum AxesOf {
    #[default]
    Object,
    World,
    /// X to the right of the screen, Y up, and Z toward the user.
    View,
}

impl AxesOf {
    /// The axes in the world, of length 1.
    ///
    /// # Arguments
    ///
    /// * `space` - Where the object is.
    /// * `view` - How the user sees the world.
    pub fn in_world(self, space: &Space, view: &View) -> Mat3 {
        match self {
            Self::Object => Mat3::from_quat(turn_of(&space.to_world)),
            Self::World => Mat3::IDENTITY,
            Self::View => view.axes(),
        }
    }

    /// What goes from the mesh to these axes. Those of the object are those of its mesh, even if it is stretched.
    ///
    /// # Arguments
    ///
    /// * `space` - Where the object is.
    /// * `view` - How the user sees the world.
    pub fn of_mesh(self, space: &Space, view: &View) -> Mat3 {
        match self {
            Self::Object => Mat3::IDENTITY,
            Self::World => space.to_world.matrix3.into(),
            Self::View => view.camera(space).to_eye.matrix3.into(),
        }
    }

    /// Lets the user choose.
    ///
    /// # Arguments
    ///
    /// * `ui` - What draws it.
    pub fn field(&mut self, ui: &mut Ui) {
        let label = tr("Axes of");
        let ways = [Self::Object, Self::World, Self::View];
        let current = ways.iter().position(|it| it == self).unwrap_or(0);
        let names = [tr("The object"), tr("The world"), tr("The view")];
        let field = |ui: &mut Ui| segments(ui, label, current, &names);
        if let Some(chosen) = Property::new(label).show(ui, field).0 {
            *self = ways[chosen];
        }
    }
}
