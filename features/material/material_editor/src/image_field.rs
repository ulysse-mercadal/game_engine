//! The images that a material uses.

use asset_editor_types::{Listing, name_of, picture};
use editor_api::egui::{Id, Response, ScrollArea, Ui};
use editor_api::ui_kit::{
    Entry, FileField, Icon, Property, SEPARATOR, beside, caption, choice, menu, placeholder,
    section, size, tr, tr_with,
};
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

/// A small field to choose an image, after the value that it goes with.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `ctx` - What the editor gives to the panel.
/// * `edited` - The material, and what uses it.
/// * `slot` - Which image of the material it is.
/// * `label` - The name of the value, in the language of the user.
pub fn image_button(
    ui: &mut Ui,
    ctx: &mut PanelContext,
    edited: &Edited,
    slot: &MaterialSlot,
    label: &str,
) {
    let current = slot.image_of(edited.material);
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
    let field = field.show_small(ui);
    let mut wish = dropped(&field);
    menu(&field, |ui| {
        if let Some(chosen) = image_menu(ui, shown, edited) {
            wish = Some(chosen);
        }
    });
    if let Some(wish) = wish {
        fulfil(ctx, edited, slot, wish);
    }
}

/// A line for an image that has no value beside it.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `ctx` - What the editor gives to the panel.
/// * `edited` - The material, and what uses it.
/// * `slot` - Which image of the material it is.
pub fn image_line(ui: &mut Ui, ctx: &mut PanelContext, edited: &Edited, slot: &MaterialSlot) {
    let label = tr(slot.label);
    let image = slot.image_of(edited.material);
    let text = image.as_deref().map_or(tr("No image"), name_of);
    Property::new(label).show(ui, |ui| {
        beside(
            ui,
            size::FIELD,
            |ui| placeholder(ui, text),
            |ui| image_button(ui, ctx, edited, slot, label),
        )
    });
}

/// The settings that are written with the images: how they go on out of their borders, and between
/// their pixels.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `ctx` - What the editor gives to the panel.
/// * `material` - The one that uses the images.
/// * `slots` - The images that a material can have.
pub fn image_settings(
    ui: &mut Ui,
    ctx: &mut PanelContext,
    material: &Material,
    slots: &[MaterialSlot],
) {
    for slot in slots {
        if let Some(path) = slot.image_of(material) {
            let id = Id::unique(("material.image", slot.id));
            section(ui, id, tr(slot.label), 0.0, |ui| coverage(ui, ctx, &path));
        }
    }
}

/// What the block of these settings says while it is closed.
///
/// # Arguments
///
/// * `ctx` - What the editor gives to the panel.
/// * `material` - The one that uses the images.
/// * `slots` - The images that a material can have.
pub fn settings_summary(ctx: &PanelContext, material: &Material, slots: &[MaterialSlot]) -> String {
    let Some(assets) = ctx.world.resource::<Assets>() else {
        return String::new();
    };
    let paths = slots.iter().filter_map(|slot| slot.image_of(material));
    let paths: Vec<_> = paths.collect();
    if paths.is_empty() {
        return tr("No image").to_owned();
    }
    let mut texts: Vec<_> = paths
        .iter()
        .filter_map(|path| assets.get::<Image>(path).map(coverage_text))
        .collect();
    texts.sort();
    texts.dedup();
    match &texts[..] {
        [] => tr("Not read").to_owned(),
        [text] => text.clone(),
        _ => tr("Several").to_owned(),
    }
}

/// How an image goes on out of its borders, and between its pixels.
///
/// # Arguments
///
/// * `image` - The image.
fn coverage_text(image: &Image) -> String {
    let [across, down] = image.wrap;
    let borders = match across == down {
        true => wrap_name(across),
        false => tr("Several"),
    };
    format!("{borders}{SEPARATOR}{}", filter_name(image.filter))
}

/// What the user reads for the borders of an image.
///
/// # Arguments
///
/// * `wrap` - What is out of the borders.
fn wrap_name(wrap: Wrap) -> &'static str {
    match wrap {
        Wrap::Repeat => tr("Repeated"),
        Wrap::Mirror => tr("Mirrored"),
        Wrap::Clamp => tr("Stretched"),
    }
}

/// What the user reads for the pixels of an image.
///
/// # Arguments
///
/// * `filter` - What is between the pixels.
fn filter_name(filter: Filter) -> &'static str {
    match filter {
        Filter::Smooth => tr("Smoothed"),
        Filter::Pixelated => tr("Pixelated"),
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
    if current.is_some() {
        let entry = Entry::new(tr("Take the image away")).icon(Icon::Delete);
        if entry.show(ui).clicked() {
            wish = Some(Wish::Use(None));
        }
    }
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
    let names = wraps.map(wrap_name);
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
    let names = filters.map(filter_name);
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
