use crate::image_field::{
    Edited, SIZES, image_button, image_line, image_settings, settings_summary,
};
use crate::mesh_parts::choose_part;
use crate::slots::{COLOR, EMISSION, OCCLUSION, RELIEF, ROUGHNESS_METALLIC};
use crate::surface::{Form, Side, emission_summary, transparency_summary};
use asset_editor_types::{AssetFiles, Listing, name_of};
use editor_api::egui::{Id, ScrollArea, Ui};
use editor_api::ui_kit::{
    Block, Button, ButtonKind, Entry, FileField, Icon, Property, caption, choice, empty_state,
    menu, tr,
};
use editor_api::{GameState, Panel, PanelContext};
use engine_api::{Assets, Batch};
use material_editor_types::{MaterialPart, MaterialSlot, assign, parts_of, parts_with, slots};
use material_types::{
    FileState, MaterialFiles, PutMaterial, is_editable, is_material_file, make_editable,
    new_material,
};
use scene_types::Material;
use std::sync::Arc;

/// Draws the line of a value.
type Line = fn(&mut Form, &mut Ui, Side);

/// The material of the selected object. It cannot be changed while the game runs, since it would
/// not be undone with the rest when the game stops.
pub struct MaterialPanel {
    /// Side of new images.
    size: u32,
}

impl Default for MaterialPanel {
    fn default() -> Self {
        Self { size: 1024 }
    }
}

impl Panel for MaterialPanel {
    fn title(&self) -> &str {
        "Material"
    }

    fn icon(&self) -> Icon {
        Icon::Material
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let object = ctx.selection.main();
        let parts = object.map(|object| (object, parts_of(ctx.world, object)));
        let Some((object, parts)) = parts.filter(|(_, parts)| !parts.is_empty()) else {
            let help = tr("Select an object that has a mesh to see its material.");
            return empty_state(ui, Icon::Material, tr("No material"), help);
        };
        ScrollArea::vertical().show(ui, |ui| {
            if ctx.game != GameState::Stopped {
                caption(ui, tr("Stop the game to change it."));
                ui.disable();
            }
            let chosen = choose_part(ui, ctx, object, &parts);
            self.part(ui, ctx, &parts[chosen]);
        });
    }
}

impl MaterialPanel {
    /// The fields of a material. Nothing shows until the file is read.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    /// * `ctx` - What the editor gives to the panel.
    /// * `part` - The part of the object that has the material.
    fn part(&mut self, ui: &mut Ui, ctx: &mut PanelContext, part: &MaterialPart) {
        let listing = listing(ui, ctx);
        choose_material(ui, ctx, part, listing.as_deref());
        let path = &part.material;
        if !is_editable(path) {
            return start_editing(ui, ctx, part);
        }
        let failure = ctx.world.resource::<MaterialFiles>();
        let failure = failure.and_then(|files| match files.state(path) {
            Some(FileState::Failed(error)) => Some(error.clone()),
            _ => None,
        });
        if let Some(error) = failure {
            return caption(ui, &error);
        }
        let material = ctx.world.resource::<Assets>();
        let material = material.and_then(|assets| assets.get::<Material>(path).cloned());
        let Some(material) = material else {
            return;
        };
        let edited = Edited {
            path,
            material: &material,
            size: self.size,
            listing: listing.as_deref(),
        };
        let mut form = Form::new(&material);
        let slots = slots(ctx.extensions);
        ui.add_space(6.0);
        Block::new(block("surface"), Icon::Material, tr("Surface")).show(ui, |ui| {
            surface_lines(ui, ctx, &mut form, &edited, &slots);
        });
        ui.add_space(6.0);
        let summary = emission_summary(&material);
        let emission = Block::new(block("emission"), Icon::Sun, tr("Emission"));
        emission.closed(&summary).show(ui, |ui| {
            let slot = slots.iter().find(|slot| slot.id == EMISSION);
            let mut side = |ui: &mut Ui| {
                if let Some(slot) = slot {
                    image_button(ui, ctx, &edited, slot, tr("Emission"));
                }
            };
            form.emission(ui, slot.is_some().then_some(&mut side));
        });
        ui.add_space(6.0);
        let summary = transparency_summary(&material);
        let transparency = Block::new(block("transparency"), Icon::Duplicate, tr("Transparency"));
        let transparency = transparency.closed(&summary);
        transparency.show(ui, |ui| form.transparency(ui));
        ui.add_space(6.0);
        let summary = settings_summary(ctx, &material, &slots);
        let images = Block::new(block("images"), Icon::Texture, tr("Settings of the images"));
        images.closed(&summary).show(ui, |ui| {
            self.choose_size(ui);
            image_settings(ui, ctx, &material, &slots);
        });
        if let Some((material, gesture)) = form.change() {
            let change = PutMaterial {
                path: path.clone(),
                material: Some(material),
            };
            match gesture {
                Some(gesture) => ctx.commands.drag(gesture, tr("Change a material"), change),
                None => ctx.commands.run(tr("Change a material"), change),
            }
        }
    }

    /// The field for the size of new images.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    fn choose_size(&mut self, ui: &mut Ui) {
        let names = SIZES.map(|size| size.to_string());
        let names = names.each_ref().map(String::as_str);
        let current = SIZES.iter().position(|size| *size == self.size);
        let label = tr("New images");
        let field = |ui: &mut Ui| choice(ui, label, current.map(|it| names[it]), &names);
        if let Some(chosen) = Property::new(label).show(ui, field).0 {
            self.size = SIZES[chosen];
        }
    }
}

/// Where it is remembered whether a block is open. The same for every object.
///
/// # Arguments
///
/// * `name` - The one of the block.
fn block(name: &str) -> Id {
    Id::unique(("material.block", name))
}

/// The values of the surface, each one with its image. The images that other plugins bring come
/// last.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `ctx` - What the editor gives to the panel.
/// * `form` - What the user changes.
/// * `edited` - The material.
/// * `slots` - The images that it can have.
fn surface_lines(
    ui: &mut Ui,
    ctx: &mut PanelContext,
    form: &mut Form,
    edited: &Edited,
    slots: &[MaterialSlot],
) {
    let lines: [(&str, &str, Line); 5] = [
        (COLOR, "Color", Form::color),
        (ROUGHNESS_METALLIC, "Roughness", Form::roughness),
        (ROUGHNESS_METALLIC, "Metallic", Form::metallic),
        (RELIEF, "Relief", Form::relief),
        (OCCLUSION, "Occlusion", Form::occlusion),
    ];
    for (id, label, line) in lines {
        let slot = slots.iter().find(|slot| slot.id == id);
        let needs_image = [RELIEF, OCCLUSION].contains(&id);
        let has_image = slot.is_some_and(|slot| slot.image_of(edited.material).is_some());
        if let Some(slot) = slot
            && needs_image
            && !has_image
        {
            image_line(ui, ctx, edited, slot);
            continue;
        }
        let mut side = |ui: &mut Ui| {
            if let Some(slot) = slot {
                image_button(ui, ctx, edited, slot, tr(label));
            }
        };
        if slot.is_some() || !needs_image {
            line(form, ui, slot.is_some().then_some(&mut side));
        }
    }
    let known = [COLOR, ROUGHNESS_METALLIC, RELIEF, OCCLUSION, EMISSION];
    for slot in slots.iter().filter(|slot| !known.contains(&slot.id)) {
        image_line(ui, ctx, edited, slot);
    }
}

/// The files of the project, once the disk is read.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `ctx` - What the editor gives to the panel.
fn listing(ui: &Ui, ctx: &mut PanelContext) -> Option<Arc<Listing>> {
    let folder = ctx.world.resource::<Assets>()?.folder.clone();
    let files = ctx.session.get_or_default::<AssetFiles>();
    files.update(&folder, ui.ctx())
}

/// Those of the project that are saved, and those that are not yet.
///
/// # Arguments
///
/// * `ctx` - What the editor gives to the panel.
/// * `listing` - The files of the project, once they are known.
fn known_materials(ctx: &PanelContext, listing: Option<&Listing>) -> Vec<String> {
    let files = ctx.world.resource::<MaterialFiles>();
    let new = files.iter().flat_map(|files| files.paths());
    let saved = listing.into_iter().flat_map(|listing| &listing.files);
    let all = new.chain(saved.map(String::as_str));
    let all = all.filter(|path| is_material_file(path)).map(str::to_owned);
    let mut all: Vec<_> = all.collect();
    all.sort();
    all.dedup();
    all
}

/// The field to give another material to a part.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `ctx` - What the editor gives to the panel.
/// * `part` - The part of the object that has the material.
/// * `listing` - The files of the project, once they are known.
fn choose_material(
    ui: &mut Ui,
    ctx: &mut PanelContext,
    part: &MaterialPart,
    listing: Option<&Listing>,
) {
    let current = &part.material;
    let label = tr("Material");
    let field = FileField {
        name: label,
        icon: Icon::Material,
        picture: None,
        path: Some(current),
        problem: None,
        is_target: false,
    };
    let response = Property::new(label).show(ui, |ui| field.show(ui)).0;
    let mut chosen = response.is_removed.then(String::new);
    let mut is_new = false;
    menu(&response.field, |ui| {
        let entry = Entry::new(tr("New material")).icon(Icon::Add);
        is_new = entry.show(ui).clicked();
        ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
            for path in known_materials(ctx, listing) {
                let entry = Entry::new(name_of(&path)).checked(path == *current);
                if entry.show(ui).on_hover_text(&path).clicked() {
                    chosen = Some(path);
                }
            }
        });
    });
    if is_new {
        create_material(ctx, part);
    }
    if let Some(material) = chosen {
        let change = Batch(assign(std::slice::from_ref(part), &material));
        ctx.commands.run(tr("Choose a material"), change);
    }
}

/// The button that gives a material to change, to an object without one or with one that comes
/// from a model.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `ctx` - What the editor gives to the panel.
/// * `part` - The part of the object that has the material.
fn start_editing(ui: &mut Ui, ctx: &mut PanelContext, part: &MaterialPart) {
    ui.add_space(6.0);
    if part.material.is_empty() {
        let button = Button::new(tr("New material")).icon(Icon::Add);
        if button.kind(ButtonKind::Main).wide().show(ui).clicked() {
            create_material(ctx, part);
        }
        return;
    }
    caption(
        ui,
        tr(
            "This material comes from a model. Change a copy of it, that the objects of the scene will use.",
        ),
    );
    ui.add_space(6.0);
    let button = Button::new(tr("Make it editable")).icon(Icon::Duplicate);
    if button.kind(ButtonKind::Main).wide().show(ui).clicked() {
        let Some(assets) = ctx.world.resource::<Assets>() else {
            return;
        };
        let users = parts_with(ctx.world, &part.material);
        let new = make_editable(&assets, &part.material, |path| assign(&users, path));
        ctx.commands
            .run(tr("Make a material editable"), new.changes);
    }
}

/// Gives a new material to a part.
///
/// # Arguments
///
/// * `ctx` - What the editor gives to the panel.
/// * `part` - The part of the object that has the material.
fn create_material(ctx: &mut PanelContext, part: &MaterialPart) {
    if let Some(assets) = ctx.world.resource::<Assets>() {
        let new = new_material(&assets, |path| assign(std::slice::from_ref(part), path));
        ctx.commands.run(tr("New material"), new.changes);
    }
}
