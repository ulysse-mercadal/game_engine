//! What the user and AIs can do to materials.

use crate::mesh_parts::{add, give, remove};
use bevy_reflect::Reflect;
use edit_mesh_types::{EditMesh, ReplaceMesh};
use editor_api::ui_kit::{tr, tr_with};
use editor_api::{Action, ActionContext, ActionError, ActionLook, EditorRegistrar, FieldLook};
use engine_api::ecs::{Component, Entity};
use engine_api::{Assets, Batch, Command};
use glam::Vec3;
use material_editor_types::{
    ChosenPart, MaterialPart, MaterialSlot, add_image, assign, parts_of, parts_with, slots,
};
use material_types::{
    MaterialFiles, NewMaterial, PutImage, PutMaterial, image_paths, is_editable, is_image_file,
    make_editable, new_material,
};
use scene_types::{Filter, Image, Material, Transparency, Wrap};
use std::path::Path;
use std::sync::Arc;

/// Below this opacity there is a hole, until the user chooses.
pub const CUTOFF: f32 = 0.5;

/// Adds all of them.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    let level = |name, label| FieldLook::new(name, label).limits(0.0, 1.0);
    let change = ActionLook::<ChangeMaterial>::new("Change a material")
        .field(level("roughness", "Roughness"))
        .field(level("metallic", "Metallic"))
        .field(level("opacity", "Opacity"))
        .field(level("cutoff", "Threshold"))
        .field(level("occlusion", "Occlusion"))
        .field(FieldLook::new("relief", "Relief").limits(0.0, 10.0));
    registrar.action(change);
    registrar.action(ActionLook::<ChooseMaterial>::new("Choose a material"));
    registrar.action(ActionLook::<CreateMaterial>::new("New material"));
    registrar.action(ActionLook::<CopyMaterial>::new("Make a material editable"));
    registrar.action(ActionLook::<ChooseImage>::new("Image of a material"));
    let size = FieldLook::new("size", "Size").limits(1.0, 8192.0);
    registrar.action(ActionLook::<CreateImage>::new("New image").field(size));
    registrar.action(ActionLook::<ChangeImage>::new("Settings of the images"));
    registrar.action(ActionLook::<AddPart>::new("Add a material to the mesh"));
    registrar.action(ActionLook::<RemovePart>::new(
        "Take a material away from the mesh",
    ));
    registrar.action(ActionLook::<GivePart>::new("Give a material to faces"));
}

/// Changes how a surface looks: its color, how rough it is, whether it is a metal, its glow, its
/// transparency. Every object with this material changes. What is not given stays as it is.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "material.change")]
pub struct ChangeMaterial {
    /// The path of its file, from the folder of the assets, or the one of the selected object. It
    /// cannot be a material inside a model: use `material.make_editable` first.
    pub material: Option<String>,
    /// Red, green and blue from 0 to 1, linear.
    pub color: Option<Vec3>,
    /// 0 is a perfect mirror, 1 is chalk.
    pub roughness: Option<f32>,
    /// 0 for most things, 1 for metals.
    pub metallic: Option<f32>,
    /// Light that the surface gives: a linear color multiplied by its strength.
    pub emission: Option<Vec3>,
    /// What it does with the opacity.
    pub transparency: Option<Blending>,
    /// 0 cannot be seen. It does nothing without a transparency.
    pub opacity: Option<f32>,
    /// Below this opacity there is a hole, for a surface with holes.
    pub cutoff: Option<f32>,
    /// How much its image of relief counts.
    pub relief: Option<f32>,
    /// How much its image of occlusion counts.
    pub occlusion: Option<f32>,
    /// Whether the back of its triangles is drawn too.
    pub double_sided: Option<bool>,
}

/// What a surface does with its opacity.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Blending {
    /// It hides everything behind.
    #[default]
    Opaque,
    /// Nothing is drawn where the opacity is low.
    Holes,
    /// What is behind shows through.
    Blended,
}

impl ChangeMaterial {
    /// Gives a material the values that are not as before. The others may be out of the limits, when
    /// the material comes from a model.
    ///
    /// # Arguments
    ///
    /// * `path` - The file of the material.
    /// * `old` - The material as it is.
    /// * `new` - The material as the user wants it.
    pub fn between(path: &str, old: &Material, new: &Material) -> Self {
        let blending = |material: &Material| match material.transparency {
            Transparency::None => (Blending::Opaque, None),
            Transparency::Holes(cutoff) => (Blending::Holes, Some(cutoff)),
            Transparency::Blended => (Blending::Blended, None),
        };
        let ((was, old_cutoff), (is, cutoff)) = (blending(old), blending(new));
        Self {
            material: Some(path.to_owned()),
            color: different(old.color, new.color),
            roughness: different(old.roughness, new.roughness),
            metallic: different(old.metallic, new.metallic),
            emission: different(old.emission, new.emission),
            transparency: different(was, is),
            opacity: different(old.opacity, new.opacity),
            cutoff: different(old_cutoff, cutoff).flatten(),
            relief: different(old.relief, new.relief),
            occlusion: different(old.occlusion, new.occlusion),
            double_sided: different(old.double_sided, new.double_sided),
        }
    }

    /// The material with the values that are given.
    ///
    /// # Arguments
    ///
    /// * `old` - The material as it is.
    fn applied_to(&self, old: &Material) -> Material {
        let current = match old.transparency {
            Transparency::None => Blending::Opaque,
            Transparency::Holes(_) => Blending::Holes,
            Transparency::Blended => Blending::Blended,
        };
        let cutoff = match old.transparency {
            Transparency::Holes(cutoff) => cutoff,
            Transparency::None | Transparency::Blended => CUTOFF,
        };
        Material {
            color: self.color.unwrap_or(old.color),
            roughness: self.roughness.unwrap_or(old.roughness),
            metallic: self.metallic.unwrap_or(old.metallic),
            emission: self.emission.unwrap_or(old.emission),
            opacity: self.opacity.unwrap_or(old.opacity),
            relief: self.relief.unwrap_or(old.relief),
            occlusion: self.occlusion.unwrap_or(old.occlusion),
            transparency: match self.transparency.unwrap_or(current) {
                Blending::Opaque => Transparency::None,
                Blending::Holes => Transparency::Holes(self.cutoff.unwrap_or(cutoff)),
                Blending::Blended => Transparency::Blended,
            },
            double_sided: self.double_sided.unwrap_or(old.double_sided),
            images: old.images.clone(),
        }
    }
}

/// The new value, if it is not the old one.
///
/// # Arguments
///
/// * `old` - The old value.
/// * `new` - The new one.
fn different<T: PartialEq>(old: T, new: T) -> Option<T> {
    (old != new).then_some(new)
}

impl Action for ChangeMaterial {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        editable(ctx, self.material.as_deref()).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let (path, material) = editable(ctx, self.material.as_deref())?;
        let material = Some(self.applied_to(&material));
        ctx.commands
            .run(tr("Change a material"), PutMaterial { path, material });
        Ok(())
    }
}

/// Gives a material to an object that has a mesh.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "material.choose")]
pub struct ChooseMaterial {
    /// The one to change, or the last selected one.
    pub object: Option<Entity>,
    /// Which of the materials of its mesh to replace, from 0, or the one that the user works on.
    pub part: Option<usize>,
    /// The path of the material from the folder of the assets, or nothing to take it away.
    pub material: String,
}

impl Action for ChooseMaterial {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        part_of(ctx, self.object, self.part).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let part = part_of(ctx, self.object, self.part)?;
        let changes = assign(&[part], &self.material);
        ctx.commands.run(tr("Choose a material"), Batch(changes));
        Ok(())
    }
}

/// Gives a new material to an object that has a mesh. The answer is its path.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "material.create")]
pub struct CreateMaterial {
    /// The one that gets it, or the last selected one.
    pub object: Option<Entity>,
    /// Which of the materials of its mesh to replace, from 0, or the one that the user works on.
    pub part: Option<usize>,
}

impl Action for CreateMaterial {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        part_of(ctx, self.object, self.part).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let part = part_of(ctx, self.object, self.part)?;
        let new = new_material(&*assets(ctx)?, |path| assign(&[part], path));
        create(ctx, "New material", new);
        Ok(())
    }
}

/// Copies a material that comes from a model into a file of the project, for it to be changed. The
/// objects that had it get the copy. The answer is its path.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "material.make_editable")]
pub struct CopyMaterial {
    /// What has the material, or the last selected object.
    pub object: Option<Entity>,
    /// Which of the materials of its mesh to copy, from 0, or the one that the user works on.
    pub part: Option<usize>,
}

impl Action for CopyMaterial {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        let part = part_of(ctx, self.object, self.part)?;
        match part.material.is_empty() || is_editable(&part.material) {
            true => Err(ActionError::new(tr("This material can be changed already"))),
            false => read_material(ctx, &part.material).map(drop),
        }
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let material = part_of(ctx, self.object, self.part)?.material;
        let users = parts_with(ctx.world, &material);
        let new = make_editable(&*assets(ctx)?, &material, |path| assign(&users, path));
        create(ctx, "Make a material editable", new);
        Ok(())
    }
}

/// Chooses an image that varies a material over its surface, or takes it away.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "material.set_image")]
pub struct ChooseImage {
    /// The path of the material, or the one of the selected object.
    pub material: Option<String>,
    /// What the image varies, such as `material.color` or `material.normal`.
    pub slot: String,
    /// The path of the image from the folder of the assets, or none to take it away.
    pub image: Option<String>,
}

impl Action for ChooseImage {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        slot_of(ctx, &self.slot)?;
        self.image.as_deref().map_or(Ok(()), check_image)?;
        editable(ctx, self.material.as_deref()).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let slot = slot_of(ctx, &self.slot)?;
        let (path, mut material) = editable(ctx, self.material.as_deref())?;
        *(slot.image)(&mut material.images) = self.image;
        let material = Some(material);
        ctx.commands
            .run(tr("Image of a material"), PutMaterial { path, material });
        Ok(())
    }
}

/// Gives a material a new image to paint on. It looks the same until then. The answer is the path
/// of the image.
#[derive(Component, Reflect, Clone, Debug)]
#[component(id = "material.create_image")]
pub struct CreateImage {
    /// The path of the material, or the one of the selected object.
    pub material: Option<String>,
    /// What the image varies, such as `material.color` or `material.normal`.
    pub slot: String,
    /// The number of pixels of its side.
    pub size: u32,
}

impl Default for CreateImage {
    fn default() -> Self {
        Self {
            material: None,
            slot: String::new(),
            size: 1024,
        }
    }
}

impl Action for CreateImage {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        slot_of(ctx, &self.slot)?;
        editable(ctx, self.material.as_deref()).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let slot = slot_of(ctx, &self.slot)?;
        let (path, material) = editable(ctx, self.material.as_deref())?;
        let new = add_image(&*assets(ctx)?, &path, &material, &slot, [self.size; 2]);
        let too_large = || ActionError::new(tr("An image cannot have this size"));
        let (image, change) = new.ok_or_else(too_large)?;
        ctx.answer = image.into();
        ctx.commands.run(tr("New image"), change);
        Ok(())
    }
}

/// Changes how an image goes on out of its borders, and between its pixels.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "material.change_image")]
pub struct ChangeImage {
    /// The path of the image, from the folder of the assets.
    pub image: String,
    /// What is out of its borders. It stays as it is without a value.
    pub borders: Option<Borders>,
    /// Whether its pixels are smooth when they are larger than those of the screen.
    pub is_smooth: Option<bool>,
}

/// What is out of the borders of an image.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Borders {
    /// The same image again.
    #[default]
    Repeated,
    /// The same image, turned over each time.
    Mirrored,
    /// The last pixels go on.
    Stretched,
}

impl Action for ChangeImage {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        check_image(&self.image)?;
        ctx.check_stopped()
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let assets = assets(ctx)?;
        let image = assets.get::<Image>(&self.image).cloned();
        let mut image = image.ok_or_else(|| ActionError::new(tr("The image is not read")))?;
        if let Some(borders) = self.borders {
            let wrap = match borders {
                Borders::Repeated => Wrap::Repeat,
                Borders::Mirrored => Wrap::Mirror,
                Borders::Stretched => Wrap::Clamp,
            };
            image.wrap = [wrap; 2];
        }
        if let Some(is_smooth) = self.is_smooth {
            image.filter = match is_smooth {
                true => Filter::Smooth,
                false => Filter::Pixelated,
            };
        }
        let mut changes = materials_with(ctx, &assets, &self.image);
        let image = PutImage {
            path: self.image,
            image: Some(image),
        };
        changes.insert(0, Box::new(image));
        ctx.commands.run(tr("Image of a material"), Batch(changes));
        Ok(())
    }
}

/// Adds a place for one more material to a mesh that can be edited. Its faces get it with
/// `material.give`.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "material.add_part")]
pub struct AddPart {
    /// What has the mesh, or the last selected object.
    pub object: Option<Entity>,
}

impl Action for AddPart {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        mesh_of(ctx, self.object, None).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let (path, mesh, _) = mesh_of(ctx, self.object, None)?;
        let new = add(&mesh);
        let last = new.materials().len() - 1;
        let object = ctx.object(self.object)?;
        ctx.session
            .get_or_default::<ChosenPart>()
            .choose(object, last);
        ctx.answer = last.into();
        let label = tr("Add a material to the mesh");
        ctx.commands.run(label, ReplaceMesh::new(&path, new));
        Ok(())
    }
}

/// Takes one of the materials of a mesh away. Its faces get the one before.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "material.remove_part")]
pub struct RemovePart {
    /// What has the mesh, or the last selected object.
    pub object: Option<Entity>,
    /// Which material, from 0, or the one that the user works on.
    pub part: Option<usize>,
}

impl Action for RemovePart {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        let (_, mesh, _) = mesh_of(ctx, self.object, self.part)?;
        match mesh.materials().len() {
            0 | 1 => Err(ActionError::new(tr("A mesh keeps at least one material"))),
            _ => Ok(()),
        }
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let (path, mesh, index) = mesh_of(ctx, self.object, self.part)?;
        let object = ctx.object(self.object)?;
        let chosen = ctx.session.get_or_default::<ChosenPart>();
        chosen.choose(object, index.saturating_sub(1));
        let label = tr("Take a material away from the mesh");
        ctx.commands
            .run(label, ReplaceMesh::new(&path, remove(&mesh, index)));
        Ok(())
    }
}

/// Gives one of the materials of a mesh to its selected faces.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "material.give")]
pub struct GivePart {
    /// What has the mesh, or the last selected object.
    pub object: Option<Entity>,
    /// Which material, from 0, or the one that the user works on.
    pub part: Option<usize>,
}

impl Action for GivePart {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        mesh_of(ctx, self.object, self.part).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let (path, mesh, index) = mesh_of(ctx, self.object, self.part)?;
        let new = give(&mesh, index);
        let new = new.ok_or_else(|| ActionError::new(tr("Select faces without this material")))?;
        let label = tr("Give a material to faces");
        ctx.commands.run(label, ReplaceMesh::new(&path, new));
        Ok(())
    }
}

/// The files of the project that are loaded.
///
/// # Arguments
///
/// * `ctx` - What runs the action.
fn assets<'a>(
    ctx: &ActionContext<'a>,
) -> Result<impl std::ops::Deref<Target = Assets> + use<'a>, ActionError> {
    let assets = ctx.world.resource::<Assets>();
    assets.ok_or_else(|| ActionError::new(tr("There is no project")))
}

/// The part of an object to work on.
///
/// # Arguments
///
/// * `ctx` - What runs the action.
/// * `object` - The one of the settings.
/// * `part` - The one of the settings.
fn part_of(
    ctx: &ActionContext,
    object: Option<Entity>,
    part: Option<usize>,
) -> Result<MaterialPart, ActionError> {
    ctx.check_stopped()?;
    let object = ctx.object(object)?;
    let mut parts = parts_of(ctx.world, object);
    if parts.is_empty() {
        return Err(ActionError::new(tr("Select an object that has a mesh")));
    }
    let chosen = ctx.session.get::<ChosenPart>();
    let chosen = chosen.map_or(0, |chosen| chosen.of(object, parts.len()));
    let part = part.unwrap_or(chosen);
    match part < parts.len() {
        true => Ok(parts.swap_remove(part)),
        false => Err(ActionError::new(tr("The mesh has fewer materials"))),
    }
}

/// The mesh of an object with its file, and which of its materials to work on.
///
/// # Arguments
///
/// * `ctx` - What runs the action.
/// * `object` - The one of the settings.
/// * `part` - The one of the settings.
fn mesh_of(
    ctx: &ActionContext,
    object: Option<Entity>,
    part: Option<usize>,
) -> Result<(String, Arc<EditMesh>, usize), ActionError> {
    let part = part_of(ctx, object, part)?;
    let mesh = part.mesh();
    let mesh = mesh.map(|(path, mesh, index)| (path.to_owned(), mesh.clone(), index));
    mesh.ok_or_else(|| ActionError::new(tr("This mesh comes from a file and cannot be edited")))
}

/// A material that can be changed, with its file.
///
/// # Arguments
///
/// * `ctx` - What runs the action.
/// * `given` - The path of the settings.
fn editable(ctx: &ActionContext, given: Option<&str>) -> Result<(String, Material), ActionError> {
    ctx.check_stopped()?;
    let path = match given {
        Some(path) => path.to_owned(),
        None => part_of(ctx, None, None)?.material,
    };
    if !is_editable(&path) {
        let text = tr("This material comes from a model. Make it editable first.");
        return Err(ActionError::new(text));
    }
    let material = read_material(ctx, &path)?;
    Ok((path, material))
}

/// A material that is loaded.
///
/// # Arguments
///
/// * `ctx` - What runs the action.
/// * `path` - The name of the material.
fn read_material(ctx: &ActionContext, path: &str) -> Result<Material, ActionError> {
    let material = assets(ctx)?.get::<Material>(path).cloned();
    material.ok_or_else(|| {
        let text = tr_with("The material {path} is not read", &[("path", &path)]);
        ActionError::new(text)
    })
}

/// Refuses an image that is not a file of the project, such as one inside a model: it would be written
/// next to the model.
///
/// # Arguments
///
/// * `path` - The one of the settings.
fn check_image(path: &str) -> Result<(), ActionError> {
    let is_plain = |part| matches!(part, std::path::Component::Normal(_));
    match is_image_file(path) && Path::new(path).components().all(is_plain) {
        true => Ok(()),
        false => {
            let text = tr_with("{path} is not an image of the project", &[("path", &path)]);
            Err(ActionError::new(text))
        }
    }
}

/// Finds which image of a material it is.
///
/// # Arguments
///
/// * `ctx` - What runs the action.
/// * `id` - The one of the settings.
fn slot_of(ctx: &ActionContext, id: &str) -> Result<MaterialSlot, ActionError> {
    let slots = slots(ctx.extensions);
    let found = slots.iter().find(|slot| slot.id == id).copied();
    found.ok_or_else(|| {
        let known: Vec<_> = slots.iter().map(|slot| slot.id).collect();
        let known = known.join(", ");
        let text = tr_with(
            "`{slot}` is not an image of materials. Choices: {known}",
            &[("slot", &id), ("known", &known)],
        );
        ActionError::new(text)
    })
}

/// Adds a material to the project, and answers with its path.
///
/// # Arguments
///
/// * `ctx` - What runs the action.
/// * `label` - What the user reads.
/// * `new` - The material.
fn create(ctx: &mut ActionContext, label: &'static str, new: NewMaterial) {
    ctx.answer = new.path.into();
    ctx.commands.run(tr(label), new.changes);
}

/// Puts back each material that uses an image, for it to be saved.
///
/// # Arguments
///
/// * `ctx` - What runs the action.
/// * `assets` - The files of the project that are loaded.
/// * `image` - The file of the image.
fn materials_with(ctx: &ActionContext, assets: &Assets, image: &str) -> Vec<Box<dyn Command>> {
    let Some(files) = ctx.world.resource::<MaterialFiles>() else {
        return Vec::new();
    };
    let materials = files.paths().filter_map(|path| {
        let material = assets.get::<Material>(path)?;
        image_paths(&material.images).contains(&image).then(|| {
            let change = PutMaterial {
                path: path.to_owned(),
                material: Some(material.clone()),
            };
            Box::new(change) as Box<dyn Command>
        })
    });
    materials.collect()
}
