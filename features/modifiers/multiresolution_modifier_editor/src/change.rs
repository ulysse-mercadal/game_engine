use crate::levelled::{Chosen, Levelled, level_count};
use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use edit_mesh_types::EditMesh;
use editor_api::ui_kit::tr;
use editor_api::{Action, ActionContext, ActionError, Prepared};
use engine_api::Task;
use engine_api::ecs::{Component, Entity, Resource};
use mesh_levels_types::{Levels, rebuilt, with_level_count};
use std::sync::Arc;

/// What happens to the levels of a mesh.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum LevelChange {
    /// Cuts the faces of the last level in four and rounds them.
    #[default]
    Subdivide,
    /// The same without changing the shape.
    SubdivideFlat,
    /// Forgets the levels above the one that is sculpted.
    DeleteHigher,
    /// Makes the faces of the mesh larger, with one more level for what they were. They must come from larger ones that were
    /// cut in four.
    Unsubdivide,
    /// The same as many times as it can be done.
    Rebuild,
    /// Moves the vertices of the mesh where the last level puts them.
    ApplyBase,
}

/// Adds levels of details to the mesh of an object, or changes the ones that it has. The object gets a modifier
/// `modifier.multiresolution` if it has none, and a mesh of its own if others use it.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "mesh.change_levels")]
pub struct ChangeLevels {
    /// What has the mesh, or the last selected object.
    pub object: Option<Entity>,
    /// What to do.
    pub change: LevelChange,
}

/// What [`ChangeLevels`] computed in the background, until it runs.
#[derive(Resource)]
#[resource(id = "multiresolution_modifier_editor.ready")]
struct Ready {
    change: LevelChange,
    before: Arc<EditMesh>,
    /// The level that was sculpted.
    sculpted: u32,
    after: Result<EditMesh, &'static str>,
}

impl LevelChange {
    /// What the user reads for it, in English.
    pub fn label(self) -> &'static str {
        match self {
            Self::Subdivide => "Subdivide",
            Self::SubdivideFlat => "Subdivide without rounding",
            Self::DeleteHigher => "Delete the higher levels",
            Self::Unsubdivide => "Un-subdivide",
            Self::Rebuild => "Rebuild the levels",
            Self::ApplyBase => "Apply to the base",
        }
    }

    /// Whether it does something to an object, as far as that is known without trying.
    ///
    /// # Arguments
    ///
    /// * `levels` - The levels of the object.
    pub fn is_possible(self, levels: &Levelled) -> bool {
        match self {
            Self::Subdivide | Self::SubdivideFlat => levels.can_have(levels.count() + 1),
            Self::DeleteHigher => self.start(levels).sculpted < levels.count(),
            Self::Unsubdivide | Self::Rebuild => true,
            Self::ApplyBase => levels.count() > 0,
        }
    }

    /// The levels that the user chose before the change. What only deletes or moves details keeps those of a
    /// modifier that is off, since the user still reads them there.
    ///
    /// # Arguments
    ///
    /// * `levels` - The levels of the object.
    fn start(self, levels: &Levelled) -> Chosen {
        match self {
            Self::DeleteHigher | Self::ApplyBase => levels.stored,
            _ => levels.chosen,
        }
    }

    /// The new mesh.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `sculpted` - The level that the user sculpts.
    ///
    /// # Errors
    ///
    /// Fails if it cannot be done, with the reason, to translate.
    fn changed(self, mesh: &EditMesh, sculpted: u32) -> Result<EditMesh, &'static str> {
        let count = level_count(mesh);
        match self {
            Self::Subdivide => Ok(with_level_count(mesh, count + 1)),
            Self::SubdivideFlat => Ok(Levels::new(mesh, count + 1).deeper(mesh, true)),
            Self::DeleteHigher => Ok(with_level_count(mesh, sculpted)),
            Self::Unsubdivide => larger(mesh).ok_or("The faces do not come from larger ones"),
            Self::Rebuild => std::iter::successors(larger(mesh), larger)
                .last()
                .ok_or("The faces do not come from larger ones"),
            Self::ApplyBase => Ok(Levels::new(mesh, count).with_new_base(mesh)),
        }
    }

    /// The levels that are shown and sculpted then.
    ///
    /// # Arguments
    ///
    /// * `chosen` - Those of before.
    /// * `counts` - How many levels there were, then how many there are.
    fn chosen(self, chosen: Chosen, counts: [u32; 2]) -> Chosen {
        let [before, after] = counts;
        let Chosen { shown, sculpted } = chosen;
        match self {
            Self::Subdivide | Self::SubdivideFlat => Chosen {
                shown: after,
                sculpted: after,
            },
            Self::DeleteHigher | Self::ApplyBase => Chosen {
                shown: shown.min(after),
                sculpted,
            },
            Self::Unsubdivide | Self::Rebuild => {
                let more = after.saturating_sub(before);
                Chosen {
                    shown: shown + more,
                    sculpted: sculpted + more,
                }
            }
        }
    }
}

/// The same shape with larger faces, that are cut once more. `None` if they do not come from larger ones.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn larger(mesh: &EditMesh) -> Option<EditMesh> {
    rebuilt(mesh, &Levels::new(mesh, level_count(mesh)))
}

impl ChangeLevels {
    /// The levels to change.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What runs the action.
    ///
    /// # Errors
    ///
    /// Fails if there is no mesh to change, or if the change cannot be done.
    fn levels(&self, ctx: &ActionContext) -> Result<Levelled, ActionError> {
        let levels = Levelled::of(ctx, self.object)?;
        match self.change.is_possible(&levels) {
            true => Ok(levels),
            false if self.change == LevelChange::DeleteHigher => {
                Err(ActionError::new(tr("There is no higher level")))
            }
            false if self.change == LevelChange::ApplyBase => {
                Err(ActionError::new(tr("There is no level")))
            }
            false => Err(ActionError::new(tr("The mesh cannot have so many levels"))),
        }
    }
}

impl Ready {
    /// Whether it is what a change does to the levels of an object.
    ///
    /// # Arguments
    ///
    /// * `change` - The change.
    /// * `levels` - The levels.
    fn is_for(&self, change: LevelChange, levels: &Levelled) -> bool {
        self.change == change
            && self.sculpted == change.start(levels).sculpted
            && Arc::ptr_eq(&self.before, &levels.mesh)
    }
}

impl Action for ChangeLevels {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        self.levels(ctx).map(drop)
    }

    fn prepare(&self, ctx: &ActionContext) -> Option<Task<Prepared>> {
        let levels = self.levels(ctx).ok()?;
        let change = self.change;
        let sculpted = change.start(&levels).sculpted;
        let before = levels.mesh;
        Some(ctx.tasks.start(move || -> Prepared {
            let ready = Ready {
                change,
                after: change.changed(&before, sculpted),
                before,
                sculpted,
            };
            Box::new(move |session| session.insert(ready))
        }))
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let levels = self.levels(ctx)?;
        let start = self.change.start(&levels);
        let ready = ctx.session.remove::<Ready>();
        let after = match ready.filter(|ready| ready.is_for(self.change, &levels)) {
            Some(ready) => ready.after,
            None => self.change.changed(&levels.mesh, start.sculpted),
        };
        let after = after.map_err(|reason| ActionError::new(tr(reason)))?;
        let counts = [levels.count(), level_count(&after)];
        let chosen = self.change.chosen(start, counts);
        levels.change(ctx, self.change.label(), Some(after), chosen)
    }
}
