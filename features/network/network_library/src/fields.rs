//! Fields that hold something else than a number.

use crate::numbers::{MOST_BITS, check_bits, number, read_single, steps_of, write_single};
use engine_api::LogicRegistrar;
use engine_api::ecs::Value;
use network_types::{
    BitReader, BitWriter, Field, FieldKind, FieldKinds, FieldOption, NetworkError,
};
use std::f64::consts::FRAC_1_SQRT_2;

/// Adds the kinds of fields that are not numbers.
///
/// # Arguments
///
/// * `registrar` - Where to add them.
pub fn register(registrar: &mut LogicRegistrar) {
    registrar.provide::<FieldKinds>(Box::new(Flag));
    registrar.provide::<FieldKinds>(Box::new(Text));
    registrar.provide::<FieldKinds>(Box::new(Object));
    registrar.provide::<FieldKinds>(Box::new(Vector));
    registrar.provide::<FieldKinds>(Box::new(Rotation));
}

/// The numbers of a list, which must have exactly as many.
///
/// # Arguments
///
/// * `value` - The list.
fn numbers<const N: usize>(value: &Value) -> Result<[f64; N], NetworkError> {
    let items = value.as_array().filter(|items| items.len() == N);
    let wrong = || NetworkError::new(format!("{value} is not a list of {N} numbers"));
    let mut numbers = [0.0; N];
    for (number_, item) in numbers.iter_mut().zip(items.ok_or_else(wrong)?) {
        *number_ = number(item)?;
    }
    Ok(numbers)
}

/// True or false, in one bit.
struct Flag;

impl FieldKind for Flag {
    fn id(&self) -> &'static str {
        "bool"
    }

    fn write(&self, _: &Field, value: &Value, writer: &mut BitWriter) -> Result<(), NetworkError> {
        let wrong = || NetworkError::new(format!("{value} is not true or false"));
        writer.write(u64::from(value.as_bool().ok_or_else(wrong)?), 1);
        Ok(())
    }

    fn read(&self, _: &Field, reader: &mut BitReader) -> Result<Value, NetworkError> {
        Ok(Value::from(reader.read(1)? == 1))
    }
}

struct Text;

impl FieldKind for Text {
    fn id(&self) -> &'static str {
        "text"
    }

    fn write(&self, _: &Field, value: &Value, writer: &mut BitWriter) -> Result<(), NetworkError> {
        let wrong = || NetworkError::new(format!("{value} is not a text"));
        writer.write_bytes(value.as_str().ok_or_else(wrong)?.as_bytes());
        Ok(())
    }

    fn read(&self, _: &Field, reader: &mut BitReader) -> Result<Value, NetworkError> {
        let text = String::from_utf8(reader.read_bytes()?);
        let text = text.map_err(|_| NetworkError::new("a text is damaged"))?;
        Ok(Value::from(text))
    }
}

/// The number of an object, in one byte for the first 128.
struct Object;

impl FieldKind for Object {
    fn id(&self) -> &'static str {
        "object"
    }

    fn write(&self, _: &Field, value: &Value, writer: &mut BitWriter) -> Result<(), NetworkError> {
        let wrong = || NetworkError::new(format!("{value} is not an object"));
        writer.write_small(value.as_u64().ok_or_else(wrong)?);
        Ok(())
    }

    fn read(&self, _: &Field, reader: &mut BitReader) -> Result<Value, NetworkError> {
        reader.read_small().map(Value::from)
    }
}

/// Three numbers, such as a position.
struct Vector;

impl FieldKind for Vector {
    fn id(&self) -> &'static str {
        "vector"
    }

    fn write(&self, _: &Field, value: &Value, writer: &mut BitWriter) -> Result<(), NetworkError> {
        for number in numbers::<3>(value)? {
            write_single(&Value::from(number), writer)?;
        }
        Ok(())
    }

    fn read(&self, _: &Field, reader: &mut BitReader) -> Result<Value, NetworkError> {
        let numbers = (0..3).map(|_| read_single(reader));
        Ok(Value::Array(numbers.collect::<Result<_, _>>()?))
    }
}

/// A quaternion. Its largest part is left out, since the others are enough to find it.
struct Rotation;

const BITS: FieldOption = FieldOption {
    id: "bits",
    default: 10.0,
    step: Some(1.0),
    smallest: LEAST_BITS,
    largest: MOST_BITS,
};
/// With only one, no part could be 0, and every rotation would be a half turn.
const LEAST_BITS: f64 = 2.0;

impl FieldKind for Rotation {
    fn id(&self) -> &'static str {
        "rotation"
    }

    fn options(&self) -> &'static [FieldOption] {
        &[BITS]
    }

    fn check(&self, field: &Field) -> Result<(), NetworkError> {
        check_bits(field, &BITS)?;
        match field.option(&BITS) < LEAST_BITS {
            true => Err(NetworkError::new(
                "`bits` of a rotation must be from 2 to 32",
            )),
            false => Ok(()),
        }
    }

    /// Writes which part is the largest, then the three others, from which it can be
    /// found again. A quaternion and its opposite are the same rotation, so the largest
    /// part is always positive. Beside it, none is above 1 / √2.
    fn write(
        &self,
        field: &Field,
        value: &Value,
        writer: &mut BitWriter,
    ) -> Result<(), NetworkError> {
        let parts = numbers::<4>(value)?;
        let length = parts.iter().map(|part| part * part).sum::<f64>().sqrt();
        if !length.is_finite() || length < 1e-6 {
            return Err(NetworkError::new(format!("{value} is not a rotation")));
        }
        let size = |index: &usize| parts[*index].abs();
        let largest = (0..4).max_by(|a, b| size(a).total_cmp(&size(b)));
        let largest = largest.unwrap_or(0);
        writer.write(largest as u64, 2);
        let scale = length * parts[largest].signum();
        let (bits, steps) = precision(field);
        for index in (0..4).filter(|index| *index != largest) {
            let part = (parts[index] / scale / FRAC_1_SQRT_2 + 1.0) / 2.0;
            writer.write((part.clamp(0.0, 1.0) * steps).round() as u64, bits);
        }
        Ok(())
    }

    fn read(&self, field: &Field, reader: &mut BitReader) -> Result<Value, NetworkError> {
        let largest = reader.read(2)? as usize;
        let (bits, steps) = precision(field);
        let mut parts = [0.0; 4];
        for index in (0..4).filter(|index| *index != largest) {
            let part = reader.read(bits)? as f64 / steps;
            parts[index] = (part * 2.0 - 1.0) * FRAC_1_SQRT_2;
        }
        let others: f64 = parts.iter().map(|part| part * part).sum();
        parts[largest] = (1.0 - others).max(0.0).sqrt();
        let length = parts.iter().map(|part| part * part).sum::<f64>().sqrt();
        Ok(Value::from(parts.map(|part| part / length).to_vec()))
    }
}

/// How many bits each part of a rotation takes, and how many steps they can tell.
///
/// # Arguments
///
/// * `field` - The field.
fn precision(field: &Field) -> (u32, f64) {
    let bits = field.option(&BITS) as u32;
    (bits, steps_of(bits))
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_api::{Extensions, LogicPlugin, host::Registration};

    /// Writes a value and reads it back. Also gives the number of bytes.
    ///
    /// # Arguments
    ///
    /// * `kind` - Id of the kind of field.
    /// * `options` - Options of the field.
    /// * `value` - The value.
    fn exchange(
        kind: &str,
        options: &[(&str, f64)],
        value: Value,
    ) -> Result<(Value, usize), String> {
        let mut extensions = Extensions::default();
        for provide in Registration::of(&crate::LibraryPlugin as &dyn LogicPlugin).extensions {
            provide(&mut extensions, "library");
        }
        let options = options.iter().map(|(id, value)| ((*id).to_owned(), *value));
        let field = Field {
            name: "field".to_owned(),
            kind: kind.to_owned(),
            options: options.collect(),
        };
        let mut kinds = extensions.get::<FieldKinds>();
        let kind = kinds
            .find(|it| it.call(|it| it.id()) == Some(kind))
            .unwrap();
        let exchange = kind.call(|kind| {
            kind.check(&field)?;
            let mut writer = BitWriter::default();
            kind.write(&field, &value, &mut writer)?;
            let bytes = writer.finish();
            Ok((kind.read(&field, &mut BitReader::new(&bytes))?, bytes.len()))
        });
        exchange
            .unwrap()
            .map_err(|error: NetworkError| error.to_string())
    }

    #[test]
    fn values_come_back_the_same() {
        for (kind, value, size) in [
            ("bool", Value::from(true), 1),
            ("u8", Value::from(255), 1),
            ("u32", Value::from(u32::MAX), 4),
            ("i8", Value::from(-128), 1),
            ("i16", Value::from(-300), 2),
            ("i32", Value::from(i32::MIN), 4),
            ("f32", Value::from(0.5), 4),
            ("f64", Value::from(0.1), 8),
            ("text", Value::from("été"), 6),
            ("object", Value::from(100), 1),
            ("object", Value::from(1000), 2),
            ("vector", Value::from(vec![1.0, -2.5, 0.0]), 12),
        ] {
            assert_eq!(
                exchange(kind, &[], value.clone()),
                Ok((value, size)),
                "{kind}"
            );
        }
    }

    #[test]
    fn what_does_not_fit_is_refused() {
        for (kind, value) in [
            ("u8", Value::from(256)),
            ("u8", Value::from(-1)),
            ("i8", Value::from(128)),
            ("bool", Value::from(1)),
            ("f32", Value::from("far")),
            ("f32", Value::from(1e300)),
            ("vector", Value::from(vec![1.0, 2.0])),
            ("rotation", Value::from(vec![0.0; 4])),
            ("object", Value::Null),
        ] {
            assert!(exchange(kind, &[], value).is_err(), "{kind}");
        }
        let wrong = [("bits", 0.0), ("bits", 33.0), ("bits", 1.5), ("min", 500.0)];
        for option in wrong {
            assert!(exchange("fixed", &[option], Value::from(1.0)).is_err());
        }
        let still = Value::from(vec![0.0, 0.0, 0.0, 1.0]);
        for bits in [0.0, 1.0, 33.0] {
            let read = exchange("rotation", &[("bits", bits)], still.clone());
            assert!(read.is_err(), "{bits} → {read:?}");
        }
    }

    #[test]
    fn a_fixed_number_is_as_precise_as_its_bits() {
        let options = [("min", -10.0), ("max", 10.0), ("bits", 12.0)];
        let (value, size) = exchange("fixed", &options, Value::from(3.3)).unwrap();
        assert_eq!(size, 2);
        assert!((value.as_f64().unwrap() - 3.3).abs() <= 20.0 / 4095.0);
        let (value, _) = exchange("fixed", &options, Value::from(50.0)).unwrap();
        assert_eq!(value, Value::from(10.0));
    }

    #[test]
    fn a_fixed_number_that_comes_stays_in_its_bounds() {
        let bounds = [("min", -100.0), ("max", 100.0), ("bits", 2.0)];
        let field = Field {
            name: "field".to_owned(),
            kind: "fixed".to_owned(),
            options: bounds.map(|(id, value)| (id.to_owned(), value)).into(),
        };
        let mut extensions = Extensions::default();
        for provide in Registration::of(&crate::LibraryPlugin as &dyn LogicPlugin).extensions {
            provide(&mut extensions, "library");
        }
        let mut kinds = extensions.get::<FieldKinds>();
        let kind = kinds.find(|it| it.call(|it| it.id()) == Some("fixed"));
        let read = kind
            .unwrap()
            .call(|it| it.read(&field, &mut BitReader::new(&[0xff])));
        assert_eq!(read.unwrap().unwrap(), Value::from(100.0));
    }

    #[test]
    fn what_does_not_move_stays_in_place() {
        for bits in 2..=32 {
            let bits = [("bits", f64::from(bits))];
            let (value, _) = exchange("fixed", &bits, Value::from(0.0)).unwrap();
            assert_eq!(value, Value::from(0.0));
            let still = Value::from(vec![0.0, 0.0, 0.0, 1.0]);
            let (value, _) = exchange("rotation", &bits, still.clone()).unwrap();
            assert_eq!(value, still);
        }
    }

    #[test]
    fn a_rotation_takes_four_bytes() {
        for rotation in [
            [0.0, 0.0, 0.0, 1.0],
            [0.5, -0.5, 0.5, -0.5],
            [-0.8, 0.0, 0.6, 0.0],
        ] {
            let (value, size) = exchange("rotation", &[], rotation.to_vec().into()).unwrap();
            assert_eq!(size, 4);
            let read = numbers::<4>(&value).unwrap();
            let same: f64 = read.iter().zip(rotation).map(|(a, b)| a * b).sum();
            assert!(same.abs() > 0.9999, "{read:?}");
        }
    }
}
