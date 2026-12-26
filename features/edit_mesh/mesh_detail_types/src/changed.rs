/// What a change did to a surface.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changed {
    /// The triangles that are new, gone, or have another corner. One can be there several times.
    pub triangles: Vec<u32>,
    /// How many edges were cut or merged.
    pub edges: usize,
}

impl Changed {
    /// Adds what another change did after this one.
    ///
    /// # Arguments
    ///
    /// * `other` - The other change.
    pub fn extend(&mut self, other: Self) {
        self.triangles.extend(other.triangles);
        self.edges += other.edges;
    }
}
