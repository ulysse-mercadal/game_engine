use crate::dab::{Dab, DabPlace};
use crate::fine::{FineSurface, FreeZone};
use crate::{SculptStroke, SculptSurface};
use edit_mesh_types::Domain;
use glam::{Mat3, Vec3};
use mesh_detail_types::Detail;

/// The same as on a [`SculptSurface`], but the triangles below the brush first get the size that the user wants. Only for
/// the brushes that [build up](crate::SculptBrush::builds_up) and that do not need to know the surface of the start.
impl SculptStroke {
    /// Touches the surface. Returns the triangles that are drawn in another way. One can be there several times.
    ///
    /// # Arguments
    ///
    /// * `first` - The surface before the stroke.
    /// * `fine` - The surface now.
    /// * `place` - Where the brush is.
    /// * `detail` - How large the triangles have to be.
    pub fn touch_fine(
        &mut self,
        first: &SculptSurface,
        fine: &mut FineSurface,
        place: DabPlace,
        detail: &Detail,
    ) -> Vec<u32> {
        let places = self.ready(place).into_iter();
        let changed = places.flat_map(|place| self.refine_and_touch(first, fine, place, detail));
        changed.collect()
    }

    /// Does what is left once the user releases the brush. Returns the same as [`touch_fine`](Self::touch_fine).
    ///
    /// # Arguments
    ///
    /// * `first` - The surface before the stroke.
    /// * `fine` - The surface now.
    /// * `detail` - How large the triangles have to be.
    pub fn end_fine(
        &mut self,
        first: &SculptSurface,
        fine: &mut FineSurface,
        detail: &Detail,
    ) -> Vec<u32> {
        let left = self.left();
        left.map_or_else(Vec::new, |place| {
            self.refine_and_touch(first, fine, place, detail)
        })
    }

    /// Gives the right size to the triangles below the brush, then touches them.
    ///
    /// # Arguments
    ///
    /// * `first` - The surface before the stroke.
    /// * `fine` - The surface now.
    /// * `place` - Where the brush is.
    /// * `detail` - How large the triangles have to be.
    fn refine_and_touch(
        &mut self,
        first: &SculptSurface,
        fine: &mut FineSurface,
        place: DabPlace,
        detail: &Detail,
    ) -> Vec<u32> {
        self.limits = Some(fine.limits());
        let (brush, pushed) = self.pushed(place);
        let held_at = brush.held_at(pushed);
        let sides = self.sides_of(&held_at, fine.limits());
        let sides = sides.iter().map(|(key, side)| (*key, held_at.on(side)));
        let sides: Vec<_> = sides.collect();
        for (key, place) in &sides {
            self.guards.learn(first, *key, place, Domain::Vertex);
        }
        let zones = sides.iter().map(|(key, place)| FreeZone {
            refined: brush.footprint.refined(place),
            touched: brush.footprint.zone(&unturned(place)),
            free: self.guards.answer(*key),
        });
        let zones: Vec<_> = zones.collect();
        let mut changed = fine.refine(&zones, held_at.radius, detail);
        let Some(mut patch) = fine.patch(&zones) else {
            return changed;
        };
        self.guards.through = Some(std::mem::take(&mut patch.from));
        let moved = self.touch_now(&mut patch.surface, place).moved;
        self.guards.through = None;
        changed.extend(fine.take(&patch, &moved));
        changed
    }
}

/// A brush that does not know yet where the surface looks.
///
/// # Arguments
///
/// * `place` - Where it is.
fn unturned(place: &DabPlace) -> Dab {
    Dab {
        place: *place,
        normal: Vec3::Y,
        ahead: Vec3::X,
        middle: place.center,
        strength: 0.0,
        share: 0.0,
        own: [0.0; 2],
        free: Vec3::ONE,
        turn: Mat3::IDENTITY,
    }
}
