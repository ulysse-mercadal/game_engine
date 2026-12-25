use asset_editor_types::{AssetFiles, KindInfo, Listing, kinds, name_of, picture};
use editor_api::egui::{Response, RichText, ScrollArea, TextureId, Ui};
use editor_api::ui_kit::{Entry, FileField, Icon, Theme, menu, tr};
use editor_api::{ComponentLook, DraggedFile, FieldKind, FieldLook, PanelContext};
use engine_api::Assets;
use engine_api::ecs::Value;
use std::collections::HashMap;
use std::sync::Arc;

/// The files that fields can refer to.
#[derive(Default)]
pub struct FileChoices {
    kinds: Vec<KindInfo>,
    /// `None` until the disk is read.
    listing: Option<Arc<Listing>>,
    /// Of the files that the component has now.
    pictures: HashMap<String, TextureId>,
}

impl FileChoices {
    /// Reads what the fields for files need: the files of the project, their kinds, and the
    /// pictures of those that the value uses. Reads nothing for a component that has no
    /// such field.
    ///
    /// # Arguments
    ///
    /// * `ui` - Any part of the window.
    /// * `ctx` - What the panel can read and change.
    /// * `look` - How the component is shown.
    /// * `value` - The value of the component.
    pub fn read(
        ui: &Ui,
        ctx: &mut PanelContext,
        look: Option<&ComponentLook>,
        value: &Value,
    ) -> Self {
        let assets = ctx.world.resource::<Assets>();
        let folder = assets.map(|assets| assets.folder.clone());
        let uses_files = look.is_some_and(|look| look.fields.iter().any(is_file));
        let Some(folder) = folder.filter(|_| uses_files) else {
            return Self::default();
        };
        let files = ctx.session.get_or_default::<AssetFiles>();
        let listing = files.update(&folder, ui.ctx());
        let used = texts(value).filter(|path| listing.as_ref().is_some_and(|it| it.has_file(path)));
        let pictures = used.filter_map(|path| Some((path.to_owned(), picture(ctx, path)?)));
        Self {
            pictures: pictures.collect(),
            kinds: kinds(ctx.extensions, ctx.world),
            listing,
        }
    }
}

/// Every text inside a value.
///
/// # Arguments
///
/// * `value` - The value.
fn texts(value: &Value) -> Box<dyn Iterator<Item = &str> + '_> {
    match value {
        Value::String(text) => Box::new(std::iter::once(&**text)),
        Value::Array(items) => Box::new(items.iter().flat_map(texts)),
        Value::Object(fields) => Box::new(fields.values().flat_map(texts)),
        _ => Box::new(std::iter::empty()),
    }
}

/// Whether a field refers to a file, or has a part that does.
///
/// # Arguments
///
/// * `look` - How the field is shown.
fn is_file(look: &FieldLook) -> bool {
    matches!(look.kind, FieldKind::File(_)) || look.fields.iter().any(is_file)
}

/// Lets the user choose a file. Returns the new path, which is empty if they remove the
/// file.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `name` - The name of the field, for the user.
/// * `path` - The current file. `None` for several ones.
/// * `kind` - The kind of the files to choose from.
/// * `choices` - What there is to choose from.
pub fn file_field(
    ui: &mut Ui,
    name: &str,
    path: Option<&str>,
    kind: &str,
    choices: &FileChoices,
) -> Option<String> {
    let kind = choices.kinds.iter().find(|it| it.id == kind);
    let listing = choices.listing.as_deref();
    let is_missing = |path: &str| !path.is_empty() && listing.is_some_and(|it| !it.has_file(path));
    let field = FileField {
        name,
        icon: kind.map_or(Icon::File, |kind| kind.icon),
        picture: path.and_then(|path| choices.pictures.get(path).copied()),
        path,
        problem: path
            .is_some_and(is_missing)
            .then_some(tr("The file does not exist")),
        is_target: is_file_over(ui, name, kind),
    };
    let response = field.show(ui);
    remember_file_over(ui, name, &response.field);
    if response.is_removed {
        return Some(String::new());
    }
    let mut chosen = dropped(&response.field, kind);
    menu(&response.field, |ui| {
        chosen = file_menu(ui, path, kind, listing).or(chosen.take());
    });
    chosen.filter(|new| Some(new.as_str()) != path)
}

/// Whether the user drags a file of the right kind over a field. This is what the last
/// frame saw, because a field is drawn before it knows that something is over it.
///
/// # Arguments
///
/// * `ui` - Where the field is.
/// * `name` - The name of the field.
/// * `kind` - The kind of its files.
fn is_file_over(ui: &Ui, name: &str, kind: Option<&KindInfo>) -> bool {
    let id = ui.scope_id().with(("file over", name));
    let path = ui.data(|data| data.get_temp::<String>(id));
    path.is_some_and(|path| kind.is_some_and(|kind| kind.includes(&path)))
}

/// Keeps which file is over a field, for the next frame.
///
/// # Arguments
///
/// * `ui` - Where the field is.
/// * `name` - The name of the field.
/// * `field` - The field, once it is drawn.
fn remember_file_over(ui: &Ui, name: &str, field: &Response) {
    let id = ui.scope_id().with(("file over", name));
    match field.dnd_hover_payload::<DraggedFile>() {
        Some(file) => ui.data_mut(|data| _ = data.insert_temp(id, file.path.clone())),
        None => ui.data_mut(|data| data.remove::<String>(id)),
    }
}

/// The file that the user drops on a field. Those of another kind are refused.
///
/// # Arguments
///
/// * `field` - The field, once it is drawn.
/// * `kind` - The kind of its files.
fn dropped(field: &Response, kind: Option<&KindInfo>) -> Option<String> {
    let file = field.dnd_release_payload::<DraggedFile>()?;
    let is_accepted = kind.is_some_and(|kind| kind.includes(&file.path));
    is_accepted.then(|| file.path.clone())
}

/// A list of the files of a kind. Returns the one that the user clicks.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `current` - The current file, which has a mark.
/// * `kind` - The kind to list.
/// * `listing` - The files of the project.
fn file_menu(
    ui: &mut Ui,
    current: Option<&str>,
    kind: Option<&KindInfo>,
    listing: Option<&Listing>,
) -> Option<String> {
    let files = listing.into_iter().flat_map(|listing| &listing.files);
    let files = files.filter(|path| kind.is_some_and(|kind| kind.includes(path)));
    let files: Vec<_> = files.collect();
    if files.is_empty() {
        let text = RichText::new(tr("The project has no file of this type."));
        ui.label(text.color(Theme::of(ui).muted));
        return None;
    }
    let mut chosen = None;
    ScrollArea::vertical().max_height(340.0).show(ui, |ui| {
        for path in files {
            let entry = Entry::new(name_of(path)).checked(current == Some(path));
            if entry.show(ui).on_hover_text(path).clicked() {
                chosen = Some(path.clone());
            }
        }
    });
    chosen
}
