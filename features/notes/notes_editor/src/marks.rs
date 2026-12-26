use editor_api::WorldView;
use engine_api::ecs::{ChildOf, Entity};
use glam::{Affine3A, Vec3};
use notes_types::Notes;
use scene_editor_types::{Mark, ViewMark};
use scene_types::{GlobalTransform, Hidden};

/// Draws the notes of the scene.
pub struct NoteMarks;

impl ViewMark for NoteMarks {
    fn marks(&self, world: WorldView, _: &[Entity]) -> Vec<Mark> {
        let marks = visible(world).into_iter().map(|note| Mark {
            entity: note.entity,
            color: Some(note.notes.color),
            lines: note.lines().collect(),
        });
        marks.collect()
    }
}

/// Notes that the user sees.
pub struct Seen {
    pub entity: Entity,
    pub notes: Notes,
    /// From the object to the world.
    pub place: Affine3A,
}

impl Seen {
    /// The parts of the lines, in the world.
    fn lines(&self) -> impl Iterator<Item = [Vec3; 2]> {
        let parts = self
            .notes
            .strokes
            .iter()
            .flat_map(|stroke| stroke.points.windows(2));
        parts.map(|ends| [ends[0], ends[1]].map(|end| self.place.transform_point3(end)))
    }
}

/// The notes of the scene that are not hidden.
///
/// # Arguments
///
/// * `world` - The scene.
pub fn visible(world: WorldView) -> Vec<Seen> {
    let hidden = Hidden::spread(&world.query(), |it| world.sources::<ChildOf>(it));
    let all = world.query::<(Entity, &Notes, &GlobalTransform)>();
    let all = all.iter().map(|(entity, notes, place)| Seen {
        entity,
        notes: notes.clone(),
        place: place.affine,
    });
    all.filter(|seen| !hidden.contains(&seen.entity)).collect()
}
