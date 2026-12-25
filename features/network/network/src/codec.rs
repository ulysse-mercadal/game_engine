//! Turns the values of a message into bytes, and back.

use engine_api::ecs::Value;
use engine_api::{Extensions, SharedExtension};
use network_types::{
    BitReader, BitWriter, Field, FieldKind, FieldKinds, Message, NetworkError, Protocol,
};
use std::collections::HashSet;

/// Reads and writes the messages of a protocol.
pub struct Codec {
    pub protocol: Protocol,
    /// Those of the fields of each message.
    kinds: Vec<Vec<SharedExtension<dyn FieldKind>>>,
}

/// More would be slower than what is simulated.
const FASTEST: f64 = 240.0;

impl Codec {
    /// Prepares a protocol. One that would not work is refused.
    ///
    /// # Arguments
    ///
    /// * `protocol` - What the script declares.
    /// * `extensions` - Where the kinds of fields are.
    ///
    /// # Errors
    ///
    /// Fails if the rate is not possible, if a name is declared twice, if a kind of
    /// field does not exist, or if the options of a field are wrong.
    pub fn new(protocol: Protocol, extensions: &Extensions) -> Result<Self, NetworkError> {
        if !(1.0..=FASTEST).contains(&protocol.rate) {
            let message = format!("the rate must be from 1 to {FASTEST}");
            return Err(NetworkError::new(message));
        }
        let mut names = HashSet::new();
        let twice = protocol.messages.iter().find(|it| !names.insert(&it.name));
        if let Some(message) = twice {
            let name = &message.name;
            return Err(NetworkError::new(format!("`{name}` is declared twice")));
        }
        let kinds = protocol.messages.iter().map(|it| kinds_of(it, extensions));
        Ok(Self {
            kinds: kinds.collect::<Result<_, _>>()?,
            protocol,
        })
    }

    /// Writes the content of a message.
    ///
    /// # Arguments
    ///
    /// * `index` - Place of the message in the protocol.
    /// * `values` - Value of each field, by name. One that is left out is null.
    ///
    /// # Errors
    ///
    /// Fails if there is a value for a field that does not exist, or if a value does
    /// not fit in its field.
    ///
    /// # Panics
    ///
    /// Panics if there is no message at this place in the protocol.
    pub fn encode(&self, index: usize, values: &Value) -> Result<Vec<u8>, NetworkError> {
        let message = &self.protocol.messages[index];
        let given = values.as_object();
        let known = |name: &&String| message.fields.iter().any(|field| field.name == **name);
        let mut names = given.iter().flat_map(|given| given.keys());
        if let Some(name) = names.find(|name| !known(name)) {
            let message = &message.name;
            let text = format!("the message `{message}` has no field `{name}`");
            return Err(NetworkError::new(text));
        }
        let mut writer = BitWriter::default();
        for (field, kind) in message.fields.iter().zip(&self.kinds[index]) {
            let value = given.and_then(|given| given.get(&field.name));
            let value = value.unwrap_or(&Value::Null);
            let written = kind.call(|kind| kind.write(field, value, &mut writer));
            at(message, field, written)?;
        }
        Ok(writer.finish())
    }

    /// Reads the content of a message, which comes from another machine.
    ///
    /// # Arguments
    ///
    /// * `index` - Place of the message in the protocol.
    /// * `bytes` - What arrived.
    ///
    /// # Errors
    ///
    /// Fails if the bytes are not what the fields expect, or if there are too many of
    /// them.
    ///
    /// # Panics
    ///
    /// Panics if there is no message at this place in the protocol.
    pub fn decode(&self, index: usize, bytes: &[u8]) -> Result<Value, NetworkError> {
        let message = &self.protocol.messages[index];
        let mut reader = BitReader::new(bytes);
        let fields = message.fields.iter().zip(&self.kinds[index]);
        let values = fields.map(|(field, kind)| {
            let value = kind.call(|kind| kind.read(field, &mut reader));
            Ok((field.name.clone(), at(message, field, value)?))
        });
        let values = values.collect::<Result<_, _>>()?;
        match reader.remaining() < 8 {
            true => Ok(Value::Object(values)),
            false => Err(NetworkError::new(format!("`{}` is too long", message.name))),
        }
    }
}

/// The kind of each field of a message.
///
/// # Arguments
///
/// * `message` - The message.
/// * `extensions` - Where the kinds of fields are.
fn kinds_of(
    message: &Message,
    extensions: &Extensions,
) -> Result<Vec<SharedExtension<dyn FieldKind>>, NetworkError> {
    let mut names = HashSet::new();
    let kinds = message.fields.iter().map(|field| {
        if !names.insert(&field.name) {
            let twice = Err(NetworkError::new("it is declared twice"));
            return at(message, field, Some(twice));
        }
        let mut kinds = extensions.get::<FieldKinds>();
        let kind = kinds.find(|it| it.call(|it| it.id() == field.kind) == Some(true));
        let unknown = || NetworkError::new(format!("there is no kind of field `{}`", field.kind));
        let kind = at(message, field, Some(kind.ok_or_else(unknown)))?;
        at(message, field, kind.call(|kind| check(kind, field)))?;
        Ok(kind.share())
    });
    kinds.collect()
}

/// Checks the options of a field.
///
/// # Arguments
///
/// * `kind` - Its kind.
/// * `field` - The field.
fn check(kind: &dyn FieldKind, field: &Field) -> Result<(), NetworkError> {
    let is_known = |name: &str| kind.options().iter().any(|option| option.id == name);
    match field.options.keys().find(|name| !is_known(name)) {
        Some(name) => Err(NetworkError::new(format!("there is no option `{name}`"))),
        None => kind.check(field),
    }
}

/// Adds the message and the field to an error, to tell where the problem is.
///
/// # Arguments
///
/// * `message` - The message.
/// * `field` - The field.
/// * `result` - What the plugin of the field gave, or `None` if it panicked.
fn at<T>(
    message: &Message,
    field: &Field,
    result: Option<Result<T, NetworkError>>,
) -> Result<T, NetworkError> {
    let result = result.unwrap_or_else(|| Err(NetworkError::new("its plugin stopped")));
    let place = format!("`{}.{}`", message.name, field.name);
    result.map_err(|error| NetworkError::new(format!("{place}: {error}")))
}
