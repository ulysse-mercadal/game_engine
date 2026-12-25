use crate::{BitReader, BitWriter, Field, NetworkError};
use engine_api::ecs::Value;

engine_api::extension_point! {
    /// What the messages of a protocol can hold.
    pub FieldKinds("network.fields"): dyn FieldKind
}

/// How a value is written in binary.
pub trait FieldKind: Send + Sync {
    /// Name in scripts, such as `f32`.
    fn id(&self) -> &'static str;

    fn options(&self) -> &'static [FieldOption] {
        &[]
    }

    /// Refuses options that make no sense together.
    fn check(&self, field: &Field) -> Result<(), NetworkError> {
        _ = field;
        Ok(())
    }

    fn write(
        &self,
        field: &Field,
        value: &Value,
        writer: &mut BitWriter,
    ) -> Result<(), NetworkError>;

    /// The data comes from another machine, so it can be anything.
    fn read(&self, field: &Field, reader: &mut BitReader) -> Result<Value, NetworkError>;
}

/// A number that changes how a field is written, such as its number of bits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FieldOption {
    pub id: &'static str,
    pub default: f64,
}

impl Field {
    /// The value of an option, or its default one.
    pub fn option(&self, option: &FieldOption) -> f64 {
        self.options
            .get(option.id)
            .copied()
            .unwrap_or(option.default)
    }
}
