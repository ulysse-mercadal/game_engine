//! Fields that hold a number.

use engine_api::LogicRegistrar;
use engine_api::ecs::Value;
use network_types::{
    BitReader, BitWriter, Field, FieldKind, FieldKinds, FieldOption, NetworkError,
};

/// Adds the kinds of fields that are numbers.
///
/// # Arguments
///
/// * `registrar` - Where to add them.
pub fn register(registrar: &mut LogicRegistrar) {
    for (id, bits) in [("u8", 8), ("u16", 16), ("u32", 32)] {
        registrar.provide::<FieldKinds>(Box::new(Unsigned { id, bits }));
    }
    for (id, bits) in [("i8", 8), ("i16", 16), ("i32", 32)] {
        registrar.provide::<FieldKinds>(Box::new(Signed { id, bits }));
    }
    registrar.provide::<FieldKinds>(Box::new(Single));
    registrar.provide::<FieldKinds>(Box::new(Double));
    registrar.provide::<FieldKinds>(Box::new(Fixed));
}

/// A value as a number.
///
/// # Arguments
///
/// * `value` - The value.
///
/// # Errors
///
/// Fails if it is something else.
pub fn number(value: &Value) -> Result<f64, NetworkError> {
    let number = value.as_f64();
    number.ok_or_else(|| NetworkError::new(format!("{value} is not a number")))
}

/// A value rounded to a whole number. Fails if it is not a number, or if the result is
/// not between these two, which are included.
///
/// # Arguments
///
/// * `value` - The value.
/// * `least` - The smallest one.
/// * `most` - The largest one.
fn integer(value: &Value, least: i64, most: i64) -> Result<i64, NetworkError> {
    let rounded = number(value)?.round();
    if rounded < least as f64 || rounded > most as f64 {
        let message = format!("{value} is not between {least} and {most}");
        return Err(NetworkError::new(message));
    }
    Ok(rounded as i64)
}

/// Without a sign nor decimals.
struct Unsigned {
    id: &'static str,
    bits: u32,
}

impl FieldKind for Unsigned {
    fn id(&self) -> &'static str {
        self.id
    }

    fn write(&self, _: &Field, value: &Value, writer: &mut BitWriter) -> Result<(), NetworkError> {
        let number = integer(value, 0, (1 << self.bits) - 1)?;
        writer.write(number as u64, self.bits);
        Ok(())
    }

    fn read(&self, _: &Field, reader: &mut BitReader) -> Result<Value, NetworkError> {
        reader.read(self.bits).map(Value::from)
    }
}

/// With a sign, without decimals.
struct Signed {
    id: &'static str,
    bits: u32,
}

impl Signed {
    /// How many negative numbers there are.
    fn half(&self) -> i64 {
        1 << (self.bits - 1)
    }
}

impl FieldKind for Signed {
    fn id(&self) -> &'static str {
        self.id
    }

    fn write(&self, _: &Field, value: &Value, writer: &mut BitWriter) -> Result<(), NetworkError> {
        let number = integer(value, -self.half(), self.half() - 1)?;
        writer.write((number + self.half()) as u64, self.bits);
        Ok(())
    }

    fn read(&self, _: &Field, reader: &mut BitReader) -> Result<Value, NetworkError> {
        let number = reader.read(self.bits)? as i64;
        Ok(Value::from(number - self.half()))
    }
}

/// A number as a value. Fails if it is infinite or not a number, because JSON cannot
/// hold those, and no game wants them.
///
/// # Arguments
///
/// * `number` - The number.
fn finite(number: f64) -> Result<Value, NetworkError> {
    match number.is_finite() {
        true => Ok(Value::from(number)),
        false => Err(NetworkError::new("a number is infinite")),
    }
}

/// With about 7 digits.
struct Single;

/// Writes a number with 32 bits.
///
/// # Arguments
///
/// * `value` - The value.
/// * `writer` - Where to write.
///
/// # Errors
///
/// Fails if the value is not a number, or is too large for 32 bits.
pub fn write_single(value: &Value, writer: &mut BitWriter) -> Result<(), NetworkError> {
    let number = number(value)? as f32;
    if !number.is_finite() {
        return Err(NetworkError::new(format!("{value} is too large")));
    }
    writer.write(u64::from(number.to_bits()), 32);
    Ok(())
}

/// Reads what [`write_single`] wrote.
///
/// # Arguments
///
/// * `reader` - Where to read.
///
/// # Errors
///
/// Fails if the data ends too early, or if the number is not finite.
pub fn read_single(reader: &mut BitReader) -> Result<Value, NetworkError> {
    let number = f32::from_bits(reader.read(32)? as u32);
    finite(f64::from(number))
}

impl FieldKind for Single {
    fn id(&self) -> &'static str {
        "f32"
    }

    fn write(&self, _: &Field, value: &Value, writer: &mut BitWriter) -> Result<(), NetworkError> {
        write_single(value, writer)
    }

    fn read(&self, _: &Field, reader: &mut BitReader) -> Result<Value, NetworkError> {
        read_single(reader)
    }
}

/// With about 15 digits.
struct Double;

impl FieldKind for Double {
    fn id(&self) -> &'static str {
        "f64"
    }

    fn write(&self, _: &Field, value: &Value, writer: &mut BitWriter) -> Result<(), NetworkError> {
        writer.write(number(value)?.to_bits(), 64);
        Ok(())
    }

    fn read(&self, _: &Field, reader: &mut BitReader) -> Result<Value, NetworkError> {
        finite(f64::from_bits(reader.read(64)?))
    }
}

/// With decimals, between two bounds, and only as precise as its bits allow. What is outside
/// of the bounds is brought back to them.
struct Fixed;

const MIN: FieldOption = FieldOption {
    id: "min",
    default: -100.0,
    step: None,
    smallest: f64::NEG_INFINITY,
    largest: f64::INFINITY,
};
const MAX: FieldOption = FieldOption {
    id: "max",
    default: 100.0,
    step: None,
    smallest: f64::NEG_INFINITY,
    largest: f64::INFINITY,
};
const BITS: FieldOption = FieldOption {
    id: "bits",
    default: 16.0,
    step: Some(1.0),
    smallest: 1.0,
    largest: MOST_BITS,
};

/// That the number of a field can take.
pub const MOST_BITS: f64 = 32.0;

/// The bounds, and how many steps there are between them.
///
/// # Arguments
///
/// * `field` - The field.
fn steps(field: &Field) -> (f64, f64, f64) {
    let steps = steps_of(bits(field));
    (field.option(&MIN), field.option(&MAX), steps)
}

/// How many bits the field takes.
///
/// # Arguments
///
/// * `field` - The field.
fn bits(field: &Field) -> u32 {
    field.option(&BITS) as u32
}

impl FieldKind for Fixed {
    fn id(&self) -> &'static str {
        "fixed"
    }

    fn options(&self) -> &'static [FieldOption] {
        &[MIN, MAX, BITS]
    }

    fn check(&self, field: &Field) -> Result<(), NetworkError> {
        check_bits(field, &BITS)?;
        let is_right = field.option(&MIN) < field.option(&MAX);
        if !is_right {
            return Err(NetworkError::new("`min` must be below `max`"));
        }
        Ok(())
    }

    fn write(
        &self,
        field: &Field,
        value: &Value,
        writer: &mut BitWriter,
    ) -> Result<(), NetworkError> {
        let (min, max, steps) = steps(field);
        let part = (number(value)?.clamp(min, max) - min) / (max - min);
        writer.write((part * steps).round() as u64, bits(field));
        Ok(())
    }

    /// Bits can tell one step more than there are, that only a wrong program sends.
    fn read(&self, field: &Field, reader: &mut BitReader) -> Result<Value, NetworkError> {
        let (min, max, steps) = steps(field);
        let part = (reader.read(bits(field))? as f64 / steps).min(1.0);
        finite(min + part * (max - min))
    }
}

/// How many steps some bits can tell. From 2 bits, there is an even number of them, for
/// the middle to be exact: it is often 0, and what does not move must stay in place.
/// Fewer bits tell a single step.
///
/// # Arguments
///
/// * `bits` - How many bits, at most 63.
pub fn steps_of(bits: u32) -> f64 {
    match bits {
        0 | 1 => 1.0,
        bits => ((1_u64 << bits) - 2) as f64,
    }
}

/// Checks the number of bits that a field asks for.
///
/// # Arguments
///
/// * `field` - The field.
/// * `option` - The option that gives it.
///
/// # Errors
///
/// Fails if it is not a whole number from 1 to 32.
pub fn check_bits(field: &Field, option: &FieldOption) -> Result<(), NetworkError> {
    let bits = field.option(option);
    match bits.fract() == 0.0 && (1.0..=MOST_BITS).contains(&bits) {
        true => Ok(()),
        false => Err(NetworkError::new("`bits` must be from 1 to 32")),
    }
}
