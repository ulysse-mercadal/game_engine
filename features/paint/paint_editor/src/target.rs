//! What the user paints on.

use crate::settings::PaintSettings;
use editor_api::ui_kit::tr;
use editor_api::{Selection, WorldView};
use engine_api::ecs::Entity;
use engine_api::{Assets, Batch, Extensions, ResourceMap};
use material_editor_types::{
    ChosenPart, MaterialPart, MaterialSlot, SlotPart, add_image, assign, drawn, parts_of,
    parts_with, slots,
};
use material_types::{is_editable, make_editable, new_material};
use scene_types::{Image, Material, MeshInstance};

/// The object that the user paints, and the slot of its material.
#[derive(Clone)]
pub struct Target {
    pub object: Entity,
    /// What has the material that is painted.
    pub user: MaterialPart,
    /// The meshes that show it, by name.
    pub meshes: Vec<String>,
    /// The other meshes of the object.
    pub others: Vec<String>,
    pub material: Material,
    pub slot: MaterialSlot,
    pub part: SlotPart,
    /// Name of the image that is painted, or why there is none.
    pub image: Result<String, Missing>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Missing {
    /// The user can create one.
    Image,
    /// It is being read, or could not be.
    Pixels,
}

impl Target {
    /// What the user paints. A material that cannot be read gets no new image, which would replace
    /// its file.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `selection` - What the user selected.
    /// * `session` - What the panels keep while the editor runs.
    /// * `settings` - What the user chose to paint with.
    /// * `extensions` - What the plugins bring to the editor.
    ///
    /// # Errors
    ///
    /// Says what the user should do for something to be painted.
    pub fn find(
        world: WorldView,
        selection: &Selection,
        session: &ResourceMap,
        settings: &PaintSettings,
        extensions: &Extensions,
    ) -> Result<Self, &'static str> {
        let object = selection.main();
        let object = object.ok_or(tr("Select an object to paint."))?;
        Self::of(world, object, session, settings, extensions)
    }

    /// What there is to paint on an object.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `object` - What to paint.
    /// * `session` - What the panels keep while the editor runs.
    /// * `settings` - What the user chose to paint with.
    /// * `extensions` - What the plugins bring to the editor.
    ///
    /// # Errors
    ///
    /// Says what the user should do for something to be painted.
    pub fn of(
        world: WorldView,
        object: Entity,
        session: &ResourceMap,
        settings: &PaintSettings,
        extensions: &Extensions,
    ) -> Result<Self, &'static str> {
        let hint = tr("Select an object to paint.");
        let mut parts = parts_of(world, object);
        let chosen = session.get::<ChosenPart>();
        let chosen = chosen.map_or(0, |chosen| chosen.of(object, parts.len()));
        let user = parts.drain(..).nth(chosen).ok_or(hint)?;
        let drawn = drawn(world, object).into_iter();
        let (meshes, others): (Vec<_>, Vec<_>) =
            drawn.partition(|mesh| mesh.material == user.material);
        let names = |meshes: Vec<MeshInstance>| meshes.into_iter().map(|it| it.mesh).collect();
        let (slot, part) =
            chosen_slot(settings, extensions).ok_or(tr("There is nothing to paint."))?;
        let assets = world.resource::<Assets>();
        let assets = assets.ok_or(tr("There is nothing to paint."))?;
        let material = assets.get::<Material>(&user.material).cloned();
        let is_lost = material.is_none() && !user.material.is_empty();
        let material = material.unwrap_or_default();
        let image = slot.image_of(&material);
        let image = image.filter(|_| is_editable(&user.material));
        let image = match image {
            _ if is_lost => Err(Missing::Pixels),
            None => Err(Missing::Image),
            Some(name) if assets.get::<Image>(&name).is_none() => Err(Missing::Pixels),
            Some(name) => Ok(name),
        };
        Ok(Self {
            object,
            user,
            meshes: names(meshes),
            others: names(others),
            material,
            slot,
            part,
            image,
        })
    }

    /// Gives the object an image to paint, in a material that can be changed. A material of a model
    /// may already have the image, which is only copied then. Also returns the name of the image.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `size` - The side of the image, in pixels.
    pub fn create_image(&self, world: WorldView, size: u32) -> Option<(String, Batch)> {
        let assets = world.resource::<Assets>()?;
        let name = &self.user.material;
        if is_editable(name) {
            return add_image(&assets, name, &self.material, &self.slot, [size; 2]);
        }
        let new = if name.is_empty() {
            new_material(&assets, |path| {
                assign(std::slice::from_ref(&self.user), path)
            })
        } else {
            make_editable(&assets, name, |path| assign(&parts_with(world, name), path))
        };
        if let Some(name) = self.slot.image_of(&new.material) {
            return Some((name, new.changes));
        }
        let (name, image) = add_image(&assets, &new.path, &new.material, &self.slot, [size; 2])?;
        let changes = Batch(vec![Box::new(new.changes), Box::new(image)]);
        Some((name, changes))
    }
}

/// The first one until the user chooses.
///
/// # Arguments
///
/// * `settings` - What the user chose to paint with.
/// * `extensions` - What the plugins bring to the editor.
fn chosen_slot(
    settings: &PaintSettings,
    extensions: &Extensions,
) -> Option<(MaterialSlot, SlotPart)> {
    let all = slots(extensions);
    let chosen = all.iter().find(|slot| slot.id == settings.slot);
    let slot = *chosen.or(all.first())?;
    let part = slot.parts.get(settings.part).or(slot.parts.first())?;
    Some((slot, *part))
}
