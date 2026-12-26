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
        visible(world, |seen| Mark {
            entity: seen.entity,
            color: Some(seen.notes.color),
            lines: seen.lines().collect(),
        })
    }
}

/// Notes that the user sees.
pub struct Seen<'a> {
    pub entity: Entity,
    pub notes: &'a Notes,
    /// From the object to the world.
    pub place: Affine3A,
}

impl Seen<'_> {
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

/// What is read in each of the notes of the scene that are not hidden.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `read` - Reads notes.
pub fn visible<T>(world: WorldView, mut read: impl FnMut(Seen) -> T) -> Vec<T> {
    let hidden = Hidden::spread(&world.query(), |it| world.sources::<ChildOf>(it));
    let all = world.query::<(Entity, &Notes, &GlobalTransform)>();
    let seen = all.iter().filter(|(entity, ..)| !hidden.contains(entity));
    let read = seen.map(|(entity, notes, place)| {
        let place = place.affine;
        read(Seen {
            entity,
            notes,
            place,
        })
    });
    read.collect()
}
