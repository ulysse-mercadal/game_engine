use engine_api::ecs::{ChildOf, Definition, Entity, Resource, World};
use render_api::{ExtractContext, Extractor, RenderError};
use scene_render_types::Highlight;
use std::collections::HashSet;

/// What the user works on and what is under the mouse, with everything below them.
#[derive(Resource, Debug, Default, PartialEq)]
#[resource(id = "overlay.highlight")]
pub struct Highlighted {
    pub selected: HashSet<Entity>,
    pub hovered: HashSet<Entity>,
}

impl Highlighted {
    /// Whether nothing is highlighted.
    pub fn is_empty(&self) -> bool {
        self.selected.is_empty() && self.hovered.is_empty()
    }
}

pub struct ExtractHighlight;

impl Extractor for ExtractHighlight {
    fn provides(&self) -> Definition {
        Definition::resource::<Highlighted>()
    }

    fn extract(&self, ctx: &mut ExtractContext) -> Result<(), RenderError> {
        let nothing = Highlight::default();
        let highlight = ctx.settings.get::<Highlight>().unwrap_or(&nothing);
        let mut found = Highlighted {
            selected: with_children(ctx.world, highlight.selected.iter().copied()),
            hovered: with_children(ctx.world, highlight.hovered),
        };
        if let Some(without) = highlight.without {
            found.selected.remove(&without);
            found.hovered.remove(&without);
        }
        ctx.inputs.insert(found);
        Ok(())
    }
}

/// Some entities, with everything below them.
///
/// # Arguments
///
/// * `world` - The world.
/// * `entities` - The entities.
fn with_children(world: &World, entities: impl IntoIterator<Item = Entity>) -> HashSet<Entity> {
    let mut found = HashSet::new();
    let mut waiting: Vec<_> = entities.into_iter().collect();
    while let Some(entity) = waiting.pop() {
        if found.insert(entity) {
            waiting.extend(world.sources::<ChildOf>(entity));
        }
    }
    found
}
