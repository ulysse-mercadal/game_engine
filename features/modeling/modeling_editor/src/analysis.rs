//! What the user looks for in the mesh that they edit, such as faces that cross. It is found in the background,
//! again each time the mesh changes.

use crate::state::{Edited, Modeling};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh};
use editor_api::egui::{Id, Ui};
use editor_api::ui_kit::{Block, Entry, Icon, caption, tr, tr_with};
use editor_api::{
    Action, ActionContext, ActionError, ActionKind, ActionLook, ActionSettings, PanelContext,
    Prepared, WorldView,
};
use engine_api::ecs::{Component, ComponentDescriptor, Entity, Resource, Value};
use engine_api::{Extension, Extensions, SharedExtension, Task, Tasks};
use glam::{Affine3A, Mat3A};
use inspector_editor_types::{About, edit_value};
use modeling_editor_types::{CheckLook, CheckLooks, MODELING, MeshToChange};
use modeling_types::{Findings, MeshCheckKind, MeshChecks};
use scene_editor_types::{ToolContext, ViewBox, ViewDisplay};
use scene_types::GlobalTransform;
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;

const LABEL: &str = "Flaw to show";

/// What the user looks for. It is in the session.
#[derive(Resource, Default)]
#[resource(id = "modeling_editor.analysis")]
pub struct Analysis {
    /// The check that they see. `None` for none.
    shown: Option<String>,
    /// The settings that they changed, by check.
    settings: HashMap<String, Value>,
    running: Option<(Search, Task<Found>)>,
    done: Option<(Search, Found)>,
}

type Found = Result<Arc<Findings>, String>;

/// A check, and where it looks.
#[derive(Clone)]
struct Search {
    object: Entity,
    kind: String,
    settings: Value,
    mesh: Arc<EditMesh>,
    /// How the object turns and stretches the mesh.
    turn: Mat3A,
}

impl PartialEq for Search {
    /// Whether both find the same. What is selected in the mesh does not matter.
    fn eq(&self, other: &Self) -> bool {
        self.is_like(other)
            && self.turn == other.turn
            && self.settings == other.settings
            && (Arc::ptr_eq(&self.mesh, &other.mesh) || self.mesh.looks_like(&other.mesh))
    }
}

impl Search {
    /// Whether another search is the same check in the same object, perhaps before a change.
    ///
    /// # Arguments
    ///
    /// * `other` - The other search.
    fn is_like(&self, other: &Self) -> bool {
        self.object == other.object && self.kind == other.kind
    }

    /// Starts to look, in the background.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene, which has the checks.
    /// * `tasks` - Where to look.
    fn start(&self, world: WorldView, tasks: &Tasks) -> Option<Task<Found>> {
        let check = find_check(world, &self.kind)?;
        let search = self.clone();
        Some(tasks.start(move || search.find(&check)))
    }

    /// Looks for it.
    ///
    /// # Arguments
    ///
    /// * `check` - The check.
    ///
    /// # Errors
    ///
    /// Fails if its settings are wrong, or if its plugin is gone.
    fn find(&self, check: &SharedExtension<dyn MeshCheckKind>) -> Found {
        let mesh = self.mesh.placed(Affine3A {
            matrix3: self.turn,
            ..Affine3A::IDENTITY
        });
        let found = check.call(|check| check.find(&self.settings, &mesh));
        let found = found.ok_or_else(missing)?;
        found
            .map(Arc::new)
            .map_err(|error| tr(&error.to_string()).to_owned())
    }
}

impl Analysis {
    /// What was found, to draw it. It can be from just before the mesh changed.
    pub fn findings(&self) -> Option<Arc<Findings>> {
        self.done.as_ref()?.1.as_ref().ok().cloned()
    }

    /// The settings of a check, with those that the user did not change.
    ///
    /// # Arguments
    ///
    /// * `descriptor` - What the check has for settings.
    fn settings(&self, descriptor: &ComponentDescriptor) -> Value {
        let usual = (descriptor.default_value)().unwrap_or_default();
        self.settings.get(descriptor.id).cloned().unwrap_or(usual)
    }

    /// What to look for now. `None` if the user looks for nothing.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene, which has the checks.
    /// * `edited` - The mesh that they edit.
    fn wanted(&self, world: WorldView, edited: &Edited) -> Option<Search> {
        let descriptor = descriptor(world, self.shown.as_ref()?)?;
        Some(Search {
            settings: self.settings(&descriptor),
            object: edited.object,
            kind: descriptor.id.to_owned(),
            mesh: edited.mesh.clone(),
            turn: edited.place.matrix3,
        })
    }

    /// Takes what was found, and looks again if something changed since then.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `wanted` - What to look for now.
    fn update(&mut self, world: WorldView, wanted: Search) {
        self.running
            .take_if(|(running, _)| !running.is_like(&wanted));
        self.done.take_if(|(done, _)| !done.is_like(&wanted));
        if let Some((search, task)) = self.running.take() {
            match task.take() {
                Some(found) => self.done = Some((search, found.unwrap_or_else(Err))),
                None => self.running = Some((search, task)),
            }
        }
        if let Some((done, _)) = self.done.as_mut().filter(|(done, _)| *done == wanted) {
            *done = wanted;
            return;
        }
        if self.running.is_some() {
            return;
        }
        let tasks = world.resource::<Tasks>();
        let task = tasks.and_then(|tasks| wanted.start(world, &tasks));
        self.running = task.map(|task| (wanted, task));
    }
}

/// Looks for what the user wants in the mesh that they edit.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - Where the user works.
/// * `edited` - The mesh that they edit. `None` if they change objects.
pub fn follow(ui: &Ui, ctx: &mut ToolContext, edited: Option<&Edited>) {
    let analysis = ctx.session.get_or_default::<Analysis>();
    let wanted = edited.and_then(|edited| analysis.wanted(ctx.world, edited));
    match wanted {
        Some(wanted) => analysis.update(ctx.world, wanted),
        None => (analysis.running, analysis.done) = (None, None),
    }
    if analysis.running.is_some() {
        ui.request_repaint();
    }
}

/// A check, to use it now or in the background. `None` if its plugin is gone.
///
/// # Arguments
///
/// * `world` - The scene, which has the checks.
/// * `id` - The id of its settings.
fn find_check(world: WorldView, id: &str) -> Option<SharedExtension<dyn MeshCheckKind>> {
    let extensions = world.resource::<Extensions>()?;
    let is_one = |kind: &Extension<dyn MeshCheckKind>| {
        kind.call(|kind| kind.descriptor().id == id) == Some(true)
    };
    let found = extensions.get::<MeshChecks>().find(is_one)?;
    Some(found.share())
}

/// What a check has for settings. `None` if its plugin is gone.
///
/// # Arguments
///
/// * `world` - The scene, which has the checks.
/// * `id` - The id of its settings.
fn descriptor(world: WorldView, id: &str) -> Option<ComponentDescriptor> {
    find_check(world, id)?.call(|kind| kind.descriptor())
}

fn missing() -> String {
    tr("The check is not there anymore").to_owned()
}

/// The checks that are there, in the order of the list.
///
/// # Arguments
///
/// * `world` - The scene, which has the checks.
/// * `extensions` - What the plugins bring to the editor.
fn looks(world: WorldView, extensions: &Extensions) -> Vec<CheckLook> {
    let looks = extensions.get::<CheckLooks>();
    let looks = looks.filter_map(|look| look.call(CheckLook::clone));
    let mut looks: Vec<_> = looks
        .filter(|look| descriptor(world, look.id()).is_some())
        .collect();
    looks.sort_by_key(|look| look.order);
    looks
}

/// The checks, for an action that has one of them.
///
/// # Arguments
///
/// * `ctx` - Where they are.
fn kinds(ctx: &ActionContext) -> Vec<ActionKind> {
    let looks = looks(ctx.world, ctx.extensions).into_iter();
    let kinds = looks.filter_map(|look| {
        Some(ActionKind {
            label: look.label,
            settings: descriptor(ctx.world, look.id())?,
            look: Some(look.settings),
        })
    });
    kinds.collect()
}

/// All the settings of a check.
///
/// # Arguments
///
/// * `ctx` - Where the checks are.
/// * `kind` - The check.
/// * `usual` - Gives the settings that are not given.
/// * `given` - The others.
///
/// # Errors
///
/// Fails if there is no such check.
fn all_settings(
    ctx: &ActionContext,
    kind: &str,
    usual: impl FnOnce(&ComponentDescriptor) -> Value,
    given: &Value,
) -> Result<Value, ActionError> {
    let descriptor = descriptor(ctx.world, kind).ok_or_else(|| ActionError::new(missing()))?;
    let mut settings = usual(&descriptor);
    for (name, value) in given.as_object().into_iter().flatten() {
        settings[name] = value.clone();
    }
    Ok(settings)
}

/// Shows in color what is wrong in the mesh that is edited in the modeling workspace, or something else that
/// each vertex has. It is only a way to look: the mesh does not change, and this is not undone. `mesh.check`
/// gives the numbers of the elements instead.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "modeling.show_check")]
pub struct ShowCheck {
    /// What to look for, such as `check.crossings`, or nothing to stop.
    pub kind: Option<String>,
    /// Its settings. The others stay as they are.
    pub settings: ActionSettings,
}

impl Action for ShowCheck {
    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let Some(kind) = self.kind else {
            ctx.session.get_or_default::<Analysis>().shown = None;
            return Ok(());
        };
        let mut analysis = ctx.session.remove::<Analysis>().unwrap_or_default();
        let usual = |descriptor: &ComponentDescriptor| analysis.settings(descriptor);
        let settings = all_settings(ctx, &kind, usual, &self.settings.0);
        let settings = settings.map(|settings| {
            analysis.settings.insert(kind.clone(), settings);
            analysis.shown = Some(kind);
        });
        ctx.session.insert(analysis);
        settings
    }

    fn kinds(ctx: &ActionContext) -> Vec<ActionKind> {
        kinds(ctx)
    }
}

/// Looks for something wrong in a mesh, such as faces that cross. The answer has the kind of the elements, the
/// numbers of those where it is, how bad it is for each one, from 0 to 1, and the version of the mesh, as
/// `mesh.read` gives it. Nothing changes.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "mesh.check")]
pub struct CheckMesh {
    /// What has the mesh, or the last selected object. It needs a mesh that can be edited.
    pub object: Option<Entity>,
    /// What to look for, such as `check.crossings`.
    pub kind: String,
    /// Its settings.
    pub settings: ActionSettings,
}

/// What [`CheckMesh`] found in the background, until it runs.
#[derive(Resource)]
#[resource(id = "modeling_editor.ready_check")]
struct ReadyCheck(Search, Found);

impl CheckMesh {
    /// What to look for, and where.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What runs the action.
    ///
    /// # Errors
    ///
    /// Fails if there is no such check or no mesh.
    fn search(&self, ctx: &ActionContext) -> Result<Search, ActionError> {
        let usual = |descriptor: &ComponentDescriptor| {
            let usual = (descriptor.default_value)();
            usual.unwrap_or_default()
        };
        let settings = all_settings(ctx, &self.kind, usual, &self.settings.0)?;
        let target = MeshToChange::read(ctx, self.object)?;
        let place = ctx.world.get::<GlobalTransform>(target.object);
        Ok(Search {
            object: target.object,
            kind: self.kind.clone(),
            settings,
            mesh: target.mesh,
            turn: place.map_or(Mat3A::IDENTITY, |place| place.affine.matrix3),
        })
    }
}

impl Action for CheckMesh {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        MeshToChange::read(ctx, self.object).map(drop)
    }

    fn prepare(&self, ctx: &ActionContext) -> Option<Task<Prepared>> {
        let search = self.search(ctx).ok()?;
        let ready = ctx.session.get::<ReadyCheck>();
        if ready.is_some_and(|ready| ready.0 == search) {
            return None;
        }
        let check = find_check(ctx.world, &self.kind)?;
        Some(ctx.tasks.start(move || -> Prepared {
            let found = search.find(&check);
            Box::new(move |session| session.insert(ReadyCheck(search, found)))
        }))
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let search = self.search(ctx)?;
        let ready = ctx.session.remove::<ReadyCheck>();
        let found = match ready.filter(|ready| ready.0 == search) {
            Some(ready) => ready.1,
            None => {
                let check = find_check(ctx.world, &self.kind).ok_or_else(missing);
                check.and_then(|check| search.find(&check))
            }
        };
        let findings = found.map_err(ActionError::new)?;
        let version = MeshToChange::read(ctx, self.object)?.version();
        ctx.answer = answer(&findings, version);
        Ok(())
    }

    fn kinds(ctx: &ActionContext) -> Vec<ActionKind> {
        kinds(ctx)
    }
}

/// What was found, for whoever asked. Only the first ones, from the worst, if there are many.
///
/// # Arguments
///
/// * `findings` - What was found.
/// * `version` - The version of the mesh, which the numbers of the elements are from.
fn answer(findings: &Findings, version: String) -> Value {
    const MOST: usize = 500;
    let value = |element: &u32| findings.values[*element as usize];
    let mut found: Vec<_> = findings.found().collect();
    let count = found.len();
    found.sort_by(|one, other| value(other).total_cmp(&value(one)));
    found.truncate(MOST);
    let values: Vec<_> = found.iter().map(value).collect();
    let elements = match findings.domain {
        Domain::Vertex => "vertices",
        Domain::Edge => "edges",
        Domain::Face | Domain::Corner => "faces",
    };
    json!({
        "elements": elements, "count": count, "found": found, "values": values, "version": version,
    })
}

/// How to show the action that looks for something in the view.
pub fn show_action() -> ActionLook<ShowCheck> {
    ActionLook::new("Analyze in the view")
}

/// How to show the action that tells what is wrong.
pub fn check_action() -> ActionLook<CheckMesh> {
    ActionLook::new("Check the mesh")
}

/// The check that the user sees, with how to show it. `None` for none.
///
/// # Arguments
///
/// * `ctx` - Where the checks are.
fn shown(ctx: &PanelContext) -> Option<CheckLook> {
    let shown = ctx.session.get::<Analysis>()?.shown.as_deref()?;
    let looks = looks(ctx.world, ctx.extensions);
    looks.into_iter().find(|look| look.id() == shown)
}

/// The list of what to look for, in the list of what is drawn over the scene.
pub struct AnalysisEntry;

impl ViewDisplay for AnalysisEntry {
    fn order(&self) -> i32 {
        20
    }

    fn workspace(&self) -> Option<&str> {
        Some(MODELING)
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut PanelContext) {
        let shown = shown(ctx);
        let value = tr(shown.as_ref().map_or("None", |look| look.label));
        let shown = shown.as_ref().map(CheckLook::id);
        Entry::new(tr(LABEL)).value(value).show_menu(ui, |ui| {
            if Entry::new(tr("None"))
                .checked(shown.is_none())
                .show(ui)
                .clicked()
            {
                show(ctx, None, ActionSettings::default());
            }
            for look in looks(ctx.world, ctx.extensions) {
                let entry = Entry::new(tr(look.label)).checked(shown == Some(look.id()));
                if entry.show(ui).clicked() {
                    show(ctx, Some(look.id()), ActionSettings::default());
                }
            }
        });
    }
}

/// Changes what the user sees.
///
/// # Arguments
///
/// * `ctx` - What makes the change.
/// * `kind` - The check. `None` for none.
/// * `settings` - Its new settings.
fn show(ctx: &mut PanelContext, kind: Option<&str>, settings: ActionSettings) {
    ctx.commands.act(&ShowCheck {
        kind: kind.map(str::to_owned),
        settings,
    });
}

/// The box over the view with the settings of the check, and what it found.
pub struct AnalysisBox;

impl ViewBox for AnalysisBox {
    fn workspace(&self) -> Option<&str> {
        Some(MODELING)
    }

    fn is_shown(&self, ctx: &PanelContext) -> bool {
        let state = ctx.session.get::<Modeling>();
        let edited = state.and_then(|state| state.edited(ctx.world, ctx.selection.main()));
        edited.is_some() && shown(ctx).is_some()
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut PanelContext) {
        let Some(look) = shown(ctx) else {
            return;
        };
        let block = Block::new(Id::unique("analysis"), Icon::Warning, tr(look.label));
        block.show(ui, |ui| {
            caption(ui, tr(look.help));
            settings(ui, ctx, &look);
            caption(ui, &summary(ctx.session.get_or_default::<Analysis>()));
        });
    }
}

/// The settings of a check.
///
/// # Arguments
///
/// * `ui` - The box.
/// * `ctx` - What the box can read and change.
/// * `look` - The check.
fn settings(ui: &mut Ui, ctx: &mut PanelContext, look: &CheckLook) {
    let Some(descriptor) = descriptor(ctx.world, look.id()) else {
        return;
    };
    let analysis = ctx.session.get_or_default::<Analysis>();
    let mut settings = analysis.settings(&descriptor);
    let about = About {
        component: &descriptor,
        look: Some(&look.settings),
    };
    if edit_value(ui, ctx, &mut settings, about).is_some() {
        show(ctx, Some(look.id()), ActionSettings(settings));
    }
}

/// What was found, for the user.
///
/// # Arguments
///
/// * `analysis` - What they look for.
fn summary(analysis: &Analysis) -> String {
    if analysis.running.is_some() {
        return tr("Looking at the mesh").to_owned();
    }
    let findings = match &analysis.done {
        Some((_, Ok(findings))) => findings,
        Some((_, Err(error))) => return error.clone(),
        None => return tr("Edit a mesh to see it.").to_owned(),
    };
    let count = findings.found().count();
    let found = match findings.domain {
        Domain::Vertex => "Vertices: {count}",
        Domain::Edge => "Edges: {count}",
        Domain::Face | Domain::Corner => "Faces: {count}",
    };
    match count {
        0 => tr("Nothing was found.").to_owned(),
        _ => tr_with(found, &[("count", &count)]),
    }
}
