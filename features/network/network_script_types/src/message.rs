//! Messages, from their text and back.

use full_moon::ast::{Expression as Lua, Field as LuaField, TableConstructor, UnOp};
use full_moon::tokenizer::{StringLiteralQuoteType, Symbol, TokenReference, TokenType};
use network_types::{Field, Message, Sender};
use std::fmt::Write;

/// The arguments of `message`. `None` if there is something else than plain values.
///
/// # Arguments
///
/// * `arguments` - What is given to `message`.
pub fn read(arguments: &[Lua]) -> Option<Message> {
    let [Lua::String(name), Lua::TableConstructor(content)] = arguments else {
        return None;
    };
    let mut message = Message {
        name: read_text(name)?,
        sender: Sender::default(),
        is_reliable: false,
        is_ordered: false,
        fields: Vec::new(),
    };
    for (key, value) in named(content)? {
        match (&*key, value) {
            ("from", Lua::String(sender)) => {
                message.sender = Sender::from_name(&read_text(sender)?)?;
            }
            ("reliable", Lua::Symbol(value)) => message.is_reliable = read_bool(value)?,
            ("ordered", Lua::Symbol(value)) => message.is_ordered = read_bool(value)?,
            ("fields", Lua::TableConstructor(fields)) => {
                let fields = fields.fields().iter().map(|field| match field {
                    LuaField::NoKey(Lua::TableConstructor(field)) => read_field(field),
                    _ => None,
                });
                message.fields = fields.collect::<Option<_>>()?;
            }
            _ => return None,
        }
    }
    Some(message)
}

/// The fields of a table, by name. `None` if one has no plain name.
///
/// # Arguments
///
/// * `table` - The table.
fn named(table: &TableConstructor) -> Option<Vec<(String, &Lua)>> {
    let fields = table.fields().iter().map(|field| match field {
        LuaField::NameKey { key, value, .. } => Some((key.token().to_string(), &**value)),
        _ => None,
    });
    fields.collect()
}

/// A field of a message. `None` if there is something else than its name, its kind and
/// numbers.
///
/// # Arguments
///
/// * `table` - The table.
fn read_field(table: &TableConstructor) -> Option<Field> {
    let mut names = Vec::new();
    let mut options = std::collections::BTreeMap::new();
    for field in table.fields().iter() {
        match field {
            LuaField::NoKey(Lua::String(text)) => names.push(read_text(text)?),
            LuaField::NameKey { key, value, .. } => {
                options.insert(key.token().to_string(), read_signed(value)?);
            }
            _ => return None,
        }
    }
    let [name, kind] = names.try_into().ok()?;
    Some(Field {
        name,
        kind,
        options,
    })
}

/// A text without its quotes. `None` for one that has a `\`, for one between brackets
/// such as `[[text]]`, and for anything else than a text.
///
/// # Arguments
///
/// * `token` - The value.
pub fn read_text(token: &TokenReference) -> Option<String> {
    match token.token_type() {
        TokenType::StringLiteral {
            literal,
            quote_type,
            ..
        } if *quote_type != StringLiteralQuoteType::Brackets && !literal.contains('\\') => {
            Some(literal.to_string())
        }
        _ => None,
    }
}

/// A number. `None` if Rust writes it in another way, as for `0xff`.
///
/// # Arguments
///
/// * `token` - The value.
pub fn read_number(token: &TokenReference) -> Option<f64> {
    token.token().to_string().parse().ok()
}

/// A number, which can have a minus before it. `None` for anything else.
///
/// # Arguments
///
/// * `value` - The value.
pub fn read_signed(value: &Lua) -> Option<f64> {
    match value {
        Lua::Number(token) => read_number(token),
        Lua::UnaryOperator {
            unop: UnOp::Minus(_),
            expression,
        } => match &**expression {
            Lua::Number(token) => read_number(token).map(|number| -number),
            _ => None,
        },
        _ => None,
    }
}

/// `true` or `false`. `None` for anything else.
///
/// # Arguments
///
/// * `token` - The value.
fn read_bool(token: &TokenReference) -> Option<bool> {
    match token.token_type() {
        TokenType::Symbol { symbol } if *symbol == Symbol::True => Some(true),
        TokenType::Symbol { symbol } if *symbol == Symbol::False => Some(false),
        _ => None,
    }
}

/// How a script declares a message.
///
/// Writing in a text never fails, so its result is left out.
///
/// # Arguments
///
/// * `message` - The message.
pub fn message_text(message: &Message) -> String {
    let mut text = format!("message({}, {{\n", text_literal(&message.name));
    let mut line = |line: String| {
        _ = writeln!(text, "    {line},");
    };
    line(format!("from = {}", text_literal(message.sender.name())));
    if message.is_reliable {
        line("reliable = true".to_owned());
    }
    if message.is_ordered {
        line("ordered = true".to_owned());
    }
    let fields = message.fields.iter().map(|field| {
        let names = [&field.name, &field.kind].map(|name| text_literal(name));
        let options = field.options.iter();
        let options = options.map(|(name, value)| format!("{name} = {value}"));
        let parts: Vec<_> = names.into_iter().chain(options).collect();
        format!("        {{ {} }},\n", parts.join(", "))
    });
    let fields: String = fields.collect();
    line(match fields.is_empty() {
        true => "fields = {}".to_owned(),
        false => format!("fields = {{\n{fields}    }}"),
    });
    text + "})"
}

/// A text as Lua writes it.
///
/// # Arguments
///
/// * `text` - The text.
pub fn text_literal(text: &str) -> String {
    let mut literal = String::from("\"");
    for letter in text.chars() {
        match letter {
            '\n' => literal.push_str("\\n"),
            '"' | '\\' => literal.extend(['\\', letter]),
            letter if letter.is_control() => _ = write!(literal, "\\u{{{:x}}}", letter as u32),
            letter => literal.push(letter),
        }
    }
    literal + "\""
}
