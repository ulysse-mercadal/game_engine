//! What the user paints on.

use crate::settings::PaintSettings;
use editor_api::ui_kit::tr;
use editor_api::{Selection, WorldView};
use engine_api::ecs::Entity;
use engine_api::{Assets, Batch, Extensions};
use material_editor_types::{MaterialSlot, SlotPart, add_image, slots};
use material_types::{is_editable, make_editable, new_material, users_of};
use scene_types::{Image, Material, MeshInstance};

/// The object that the user paints, and the slot of its material.
#[derive(Clone)]
pub struct Target {
    pub object: Entity,
    pub instance: MeshInstance,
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
    /// Or what the user should do.
    pub fn find(
        world: WorldView,
        selection: &Selection,
        settings: &PaintSettings,
        extensions: &Extensions,
    ) -> Result<Self, &'static str> {
        let object = selection.main();
        let instance = object.and_then(|it| Some((it, world.get::<MeshInstance>(it)?.clone())));
        let (object, instance) = instance.ok_or(tr("Select an object to paint."))?;
        let (slot, part) =
            chosen_slot(settings, extensions).ok_or(tr("There is nothing to paint."))?;
        let assets = world.resource::<Assets>();
        let assets = assets.ok_or(tr("There is nothing to paint."))?;
        let material = assets.get::<Material>(&instance.material).cloned();
        // A new image would replace the file of a material that cannot be read.
        let is_lost = material.is_none() && !instance.material.is_empty();
        let material = material.unwrap_or_default();
        let image = slot.image_of(&material);
        let image = image.filter(|_| is_editable(&instance.material));
        let image = match image {
            _ if is_lost => Err(Missing::Pixels),
            None => Err(Missing::Image),
            Some(name) if assets.get::<Image>(&name).is_none() => Err(Missing::Pixels),
            Some(name) => Ok(name),
        };
        Ok(Self {
            object,
            instance,
            material,
            slot,
            part,
            image,
        })
    }

    /// Gives the object an image to paint, in a material that can be changed.
    pub fn create_image(&self, world: WorldView, size: u32) -> Option<Batch> {
        let assets = world.resource::<Assets>()?;
        let name = &self.instance.material;
        if is_editable(name) {
            let image = add_image(&assets, name, &self.material, &self.slot, [size; 2])?;
            return Some(image.1);
        }
        let new = if name.is_empty() {
            new_material(&assets, self.object, &self.instance)
        } else {
            let objects = world.query::<(Entity, &MeshInstance)>();
            make_editable(&assets, &users_of(objects.iter(), name), name)
        };
        // A material of a model may already have the image, which is only copied then.
        if self.slot.image_of(&new.material).is_some() {
            return Some(new.changes);
        }
        let (_, image) = add_image(&assets, &new.path, &new.material, &self.slot, [size; 2])?;
        Some(Batch(vec![Box::new(new.changes), Box::new(image)]))
    }
}

/// The first one until the user chooses.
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
