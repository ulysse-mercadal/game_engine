use crate::image_field::{Edited, SIZES, image_field};
use crate::surface::surface_fields;
use asset_editor_types::{AssetFiles, Listing, name_of};
use editor_api::egui::{ScrollArea, Ui};
use editor_api::ui_kit::{
    Button, ButtonKind, Entry, FileField, Icon, Property, caption, choice, empty_state, menu,
    section, tr,
};
use editor_api::{GameState, Panel, PanelContext};
use engine_api::ecs::Entity;
use engine_api::{Assets, SetComponent};
use material_editor_types::slots;
use material_types::{
    FileState, MaterialFiles, PutMaterial, is_editable, is_material_file, make_editable,
    new_material, users_of,
};
use scene_types::{Material, MeshInstance};
use std::sync::Arc;

/// The material of the selected object.
pub struct MaterialPanel {
    /// Side of new images.
    size: u32,
}

impl Default for MaterialPanel {
    fn default() -> Self {
        Self { size: 1024 }
    }
}

/// The object whose material is shown.
struct Object {
    entity: Entity,
    instance: MeshInstance,
}

impl Panel for MaterialPanel {
    fn title(&self) -> &str {
        "Material"
    }

    fn icon(&self) -> Icon {
        Icon::Material
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let selected = ctx.selection.main().and_then(|entity| {
            let instance = ctx.world.get::<MeshInstance>(entity)?.clone();
            Some(Object { entity, instance })
        });
        let Some(object) = selected else {
            let help = tr("Select an object that has a mesh to see its material.");
            return empty_state(ui, Icon::Material, tr("No material"), help);
        };
        ScrollArea::vertical().show(ui, |ui| {
            // It would not be undone with the rest when the game stops.
            if ctx.game != GameState::Stopped {
                caption(ui, tr("Stop the game to change it."));
                ui.disable();
            }
            self.object(ui, ctx, &object);
        });
    }
}

impl MaterialPanel {
    fn object(&mut self, ui: &mut Ui, ctx: &mut PanelContext, object: &Object) {
        let listing = listing(ui, ctx);
        choose_material(ui, ctx, object, listing.as_deref());
        let path = &object.instance.material;
        if !is_editable(path) {
            return start_editing(ui, ctx, object);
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
        // Until the file is read.
        let Some(material) = material else {
            return;
        };
        let id = ui.scope_id();
        section(ui, id.with("surface"), tr("Surface"), 0.0, |ui| {
            if let Some((material, gesture)) = surface_fields(ui, &material) {
                let change = PutMaterial {
                    path: path.clone(),
                    material: Some(material),
                };
                match gesture {
                    Some(gesture) => ctx.commands.drag(gesture, tr("Change a material"), change),
                    None => ctx.commands.run(tr("Change a material"), change),
                }
            }
        });
        section(ui, id.with("images"), tr("Images"), 0.0, |ui| {
            self.choose_size(ui);
            let edited = Edited {
                path,
                material: &material,
                size: self.size,
                listing: listing.as_deref(),
            };
            for slot in slots(ctx.extensions) {
                image_field(ui, ctx, &edited, &slot);
            }
        });
    }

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

/// The files of the project, once the disk is read.
fn listing(ui: &Ui, ctx: &mut PanelContext) -> Option<Arc<Listing>> {
    let folder = ctx.world.resource::<Assets>()?.folder.clone();
    let files = ctx.session.get_or_default::<AssetFiles>();
    files.update(&folder, ui.ctx())
}

/// Those of the project that are saved, and those that are not yet.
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

fn choose_material(
    ui: &mut Ui,
    ctx: &mut PanelContext,
    object: &Object,
    listing: Option<&Listing>,
) {
    let current = &object.instance.material;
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
        create_material(ctx, object);
    }
    if let Some(material) = chosen {
        let instance = MeshInstance {
            material,
            ..object.instance.clone()
        };
        let change = SetComponent::new(object.entity, &instance);
        ctx.commands.run(tr("Choose a material"), change);
    }
}

/// For an object without a material, or with one that comes from a model.
fn start_editing(ui: &mut Ui, ctx: &mut PanelContext, object: &Object) {
    ui.add_space(6.0);
    if object.instance.material.is_empty() {
        let button = Button::new(tr("New material")).icon(Icon::Add);
        if button.kind(ButtonKind::Main).wide().show(ui).clicked() {
            create_material(ctx, object);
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
        let material = &object.instance.material;
        let objects = ctx.world.query::<(Entity, &MeshInstance)>();
        let users = users_of(objects.iter(), material);
        let new = make_editable(&assets, &users, material);
        ctx.commands
            .run(tr("Make a material editable"), new.changes);
    }
}

fn create_material(ctx: &mut PanelContext, object: &Object) {
    if let Some(assets) = ctx.world.resource::<Assets>() {
        let new = new_material(&assets, object.entity, &object.instance);
        ctx.commands.run(tr("New material"), new.changes);
    }
}
