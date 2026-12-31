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

    /// What the script can choose for a field of this kind.
    fn options(&self) -> &'static [FieldOption] {
        &[]
    }

    /// Refuses options that make no sense together.
    ///
    /// # Arguments
    ///
    /// * `field` - The field, with its options.
    ///
    /// # Errors
    ///
    /// Fails if the options make no sense together.
    fn check(&self, field: &Field) -> Result<(), NetworkError> {
        _ = field;
        Ok(())
    }

    /// Writes a value.
    ///
    /// # Arguments
    ///
    /// * `field` - The field, with its options.
    /// * `value` - The value, which can be anything that a script gives. It is null if the script left it out.
    /// * `writer` - Where to write.
    ///
    /// # Errors
    ///
    /// Fails if the value does not fit in the field.
    fn write(
        &self,
        field: &Field,
        value: &Value,
        writer: &mut BitWriter,
    ) -> Result<(), NetworkError>;

    /// The data comes from another machine, so it can be anything.
    ///
    /// # Arguments
    ///
    /// * `field` - The field, with its options.
    /// * `reader` - Where to read.
    ///
    /// # Errors
    ///
    /// Fails if the data ends too early, or if it is not such a value.
    fn read(&self, field: &Field, reader: &mut BitReader) -> Result<Value, NetworkError>;
}

/// A number that changes how a field is written, such as its number of bits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FieldOption {
    pub id: &'static str,
    pub default: f64,
    /// It is always a multiple of it. `None` for any number.
    pub step: Option<f64>,
    /// Bounds of what makes sense, which can be infinite.
    pub smallest: f64,
    pub largest: f64,
}

impl Field {
    /// The value of an option, or its default one.
    ///
    /// # Arguments
    ///
    /// * `option` - The option.
    pub fn option(&self, option: &FieldOption) -> f64 {
        self.options
            .get(option.id)
            .copied()
            .unwrap_or(option.default)
    }
}
