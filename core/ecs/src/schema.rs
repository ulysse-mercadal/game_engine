/// Identifies one compilation of a type's definition.
///
/// Rust gives a type the same `TypeId` after its fields change. Its layout also
/// depends on types that no macro can see, such as those of its private fields.
/// So the schema changes each time the crate that defines the type is compiled:
/// two libraries that agree on it were built from the very same definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Schema(u64);

impl Schema {
    /// `token` must come from [`unique_token!`](crate::unique_token), called in
    /// the crate that defines the type. The derive macros do it.
    pub const fn new(token: u64) -> Self {
        Self(token)
    }
}
