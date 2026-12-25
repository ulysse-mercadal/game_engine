//! The images that a material uses.

use asset_editor_types::{Listing, name_of, picture};
use editor_api::egui::{Response, ScrollArea, Ui};
use editor_api::ui_kit::{Entry, FileField, Icon, Property, caption, choice, menu, tr, tr_with};
use editor_api::{DraggedFile, PanelContext};
use engine_api::{Assets, Batch, Command};
use material_editor_types::{MaterialSlot, add_image};
use material_types::{FileState, MaterialFiles, PutImage, PutMaterial, image_paths, is_image_file};
use scene_types::{Filter, Image, Material, Wrap};

/// Sides that a new image can have.
pub const SIZES: [u32; 5] = [256, 512, 1024, 2048, 4096];

/// What the user wants for the image of a slot.
enum Wish {
    /// `None` to remove it.
    Use(Option<String>),
    Create,
}

/// A material that can be changed.
pub struct Edited<'a> {
    pub path: &'a str,
    pub material: &'a Material,
    /// Side of new images.
    pub size: u32,
    pub listing: Option<&'a Listing>,
}

/// A field to choose the image, and how it covers the surface.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `ctx` - What the editor gives to the panel.
/// * `edited` - The material, and what uses it.
/// * `slot` - Which image of the material it is.
pub fn image_field(ui: &mut Ui, ctx: &mut PanelContext, edited: &Edited, slot: &MaterialSlot) {
    let current = slot.image_of(edited.material);
    let label = tr(slot.label);
    let shown = current.as_deref();
    let picture = shown.and_then(|path| picture(ctx, path));
    let problem = shown.and_then(|path| problem(ctx, path));
    let field = FileField {
        name: label,
        icon: Icon::Texture,
        picture,
        path: Some(shown.unwrap_or_default()),
        problem: problem.as_deref(),
        is_target: false,
    };
    let response = Property::new(label).show(ui, |ui| field.show(ui)).0;
    let mut wish = response.is_removed.then_some(Wish::Use(None));
    wish = wish.or(dropped(&response.field));
    menu(&response.field, |ui| {
        if let Some(chosen) = image_menu(ui, shown, edited) {
            wish = Some(chosen);
        }
    });
    if let Some(wish) = wish {
        fulfil(ctx, edited, slot, wish);
    }
    if let Some(path) = shown {
        coverage(ui, ctx, path);
    }
}

/// Why the image does not show.
///
/// # Arguments
///
/// * `ctx` - What the editor gives to the panel.
/// * `path` - The file, from the folder of the project.
fn problem(ctx: &PanelContext, path: &str) -> Option<String> {
    let files = ctx.world.resource::<MaterialFiles>()?;
    match files.state(path) {
        Some(FileState::Failed(_)) => Some(tr("The file cannot be read").to_owned()),
        _ => None,
    }
}

/// The image that the user just dropped on the field.
///
/// # Arguments
///
/// * `field` - The place of the field.
fn dropped(field: &Response) -> Option<Wish> {
    let file = field.dnd_release_payload::<DraggedFile>()?;
    is_image_file(&file.path).then(|| Wish::Use(Some(file.path.clone())))
}

/// The menu of the field. Returns what the user chose.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `current` - The image that is there.
/// * `edited` - The material, and what uses it.
fn image_menu(ui: &mut Ui, current: Option<&str>, edited: &Edited) -> Option<Wish> {
    let mut wish = None;
    let size = tr_with("New image, {size} pixels", &[("size", &edited.size)]);
    if Entry::new(&size).icon(Icon::Add).show(ui).clicked() {
        wish = Some(Wish::Create);
    }
    let files = edited
        .listing
        .into_iter()
        .flat_map(|listing| &listing.files);
    let mut files = files.filter(|path| is_image_file(path)).peekable();
    if files.peek().is_some() {
        Entry::separator(ui);
    }
    ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
        for path in files {
            let entry = Entry::new(name_of(path)).checked(current == Some(path));
            if entry.show(ui).on_hover_text(path).clicked() {
                wish = Some(Wish::Use(Some(path.clone())));
            }
        }
    });
    wish
}

/// Does what the user asked for.
///
/// # Arguments
///
/// * `ctx` - What the editor gives to the panel.
/// * `edited` - The material, and what uses it.
/// * `slot` - Which image of the material it is.
/// * `wish` - What the user asked for.
fn fulfil(ctx: &mut PanelContext, edited: &Edited, slot: &MaterialSlot, wish: Wish) {
    match wish {
        Wish::Create => {
            let Some(assets) = ctx.world.resource::<Assets>() else {
                return;
            };
            let new = add_image(
                &assets,
                edited.path,
                edited.material,
                slot,
                [edited.size; 2],
            );
            if let Some((_, change)) = new {
                ctx.commands.run(tr("New image"), change);
            }
        }
        Wish::Use(image) => {
            let mut material = edited.material.clone();
            *(slot.image)(&mut material.images) = image;
            let change = PutMaterial {
                path: edited.path.to_owned(),
                material: Some(material),
            };
            ctx.commands.run(tr("Image of a material"), change);
        }
    }
}

/// How the image goes on out of its borders, and between its pixels. Nothing is chosen if the axes
/// are not the same. The materials that use the image are put back too, because this is written in
/// their files.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `ctx` - What the editor gives to the panel.
/// * `path` - The file, from the folder of the project.
fn coverage(ui: &mut Ui, ctx: &mut PanelContext, path: &str) {
    let Some(assets) = ctx.world.resource::<Assets>() else {
        return;
    };
    let Some(image) = assets.get::<Image>(path) else {
        return;
    };
    let [width, height] = image.size();
    let size = tr_with(
        "{width} × {height} pixels",
        &[("width", &width), ("height", &height)],
    );
    let label = tr("Size");
    Property::new(label)
        .indent(12.0)
        .show(ui, |ui| caption(ui, &size));
    let mut new = None;
    let wraps = [Wrap::Repeat, Wrap::Mirror, Wrap::Clamp];
    let names = [tr("Repeated"), tr("Mirrored"), tr("Stretched")];
    let position = |wrap| wraps.iter().position(|it| *it == wrap);
    let is_same = image.wrap[0] == image.wrap[1];
    let current = position(image.wrap[0]).filter(|_| is_same);
    let label = tr("Borders");
    let field = |ui: &mut Ui| choice(ui, label, current.map(|it| names[it]), &names);
    let chosen = Property::new(label).indent(12.0).show(ui, field).0;
    if let Some(chosen) = chosen {
        new.get_or_insert_with(|| image.clone()).wrap = [wraps[chosen]; 2];
    }
    let filters = [Filter::Smooth, Filter::Pixelated];
    let names = [tr("Smoothed"), tr("Pixelated")];
    let current = filters.iter().position(|it| *it == image.filter);
    let label = tr("Pixels");
    let field = |ui: &mut Ui| choice(ui, label, current.map(|it| names[it]), &names);
    let chosen = Property::new(label).indent(12.0).show(ui, field).0;
    if let Some(chosen) = chosen {
        new.get_or_insert_with(|| image.clone()).filter = filters[chosen];
    }
    if let Some(image) = new {
        let mut changes: Vec<Box<dyn Command>> = vec![Box::new(PutImage {
            path: path.to_owned(),
            image: Some(image),
        })];
        changes.extend(materials_with(ctx, &assets, path));
        ctx.commands.run(tr("Image of a material"), Batch(changes));
    }
}

/// Puts back each material that uses an image, for it to be saved.
///
/// # Arguments
///
/// * `ctx` - What the editor gives to the panel.
/// * `assets` - The files of the project that are loaded.
/// * `image` - The file of the image.
fn materials_with(ctx: &PanelContext, assets: &Assets, image: &str) -> Vec<Box<dyn Command>> {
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
