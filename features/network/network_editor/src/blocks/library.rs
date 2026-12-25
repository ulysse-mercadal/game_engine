//! What blocks can be made of: the functions of the plugins, and what the scene and the
//! script have to choose from.

use editor_api::ui_kit::{Category, tr};
use editor_api::{PanelContext, WorldView};
use engine_api::ecs::Value;
use engine_api::{Extensions, Key, SharedExtension};
use network_editor_types::{FunctionLooks, NameLooks, ReadyBlock, ReadyBlocks};
use network_script_types::{Call, Expression, ExpressionKind, Script, text_literal};
use network_types::{
    BitWriter, Field, FieldKind, FieldKinds, FieldOption, Message, Parameter, ParameterKind,
    ScriptFunctions, Side, Transports,
};
use scene_types::Name;
use std::collections::BTreeSet;

pub struct Library {
    pub functions: Vec<Function>,
    pub transports: Vec<Named>,
    pub kinds: Vec<Kind>,
    pub messages: Vec<Message>,
    /// Components of the scene, with their fields.
    components: Vec<(String, Vec<String>)>,
    objects: Vec<String>,
    /// Of the whole script.
    pub variables: Vec<String>,
    /// Labels of the options of fields.
    options: Vec<(String, String)>,
    /// Blocks that plugins prepared.
    pub ready: Vec<ReadyBlock>,
}

pub struct Function {
    pub name: &'static str,
    pub parameters: &'static [Parameter],
    pub gives_value: bool,
    /// Translated. With each parameter between braces.
    pub phrase: String,
    pub category: Category,
    /// What a new block has, by parameter.
    examples: &'static [(&'static str, &'static str)],
}

pub struct Named {
    pub id: String,
    pub label: String,
    pub help: String,
    /// For a transport, see [`Transport::is_stream`](network_types::Transport::is_stream).
    pub is_stream: bool,
}

/// A kind of field.
pub struct Kind {
    pub name: Named,
    pub options: &'static [FieldOption],
    /// A value that it can write, in Lua.
    pub example: String,
    shared: SharedExtension<dyn FieldKind>,
}

/// Values to try, as Lua writes them. The first that works is the one of a new field.
///
/// The last ones are larger, for the kinds whose size is not always the same.
fn examples() -> [(Value, &'static str); 7] {
    [
        (Value::from(0), "0"),
        (Value::from(false), "false"),
        (Value::from(""), "\"\""),
        (Value::from(vec![0, 0, 0]), "{ 0, 0, 0 }"),
        (Value::from(vec![0, 0, 0, 1]), "{ 0, 0, 0, 1 }"),
        (Value::from(1000), "1000"),
        (Value::from("text"), "\"text\""),
    ]
}

impl Library {
    /// Reads what the blocks of a script need to know.
    ///
    /// # Arguments
    ///
    /// * `script` - The script.
    /// * `ctx` - What the panel can read and change.
    pub fn new(script: &Script, ctx: &PanelContext) -> Self {
        let empty = Extensions::default();
        let engine = ctx.world.resource::<Extensions>();
        let engine = engine.as_deref().unwrap_or(&empty);
        let names = |id: &str, is_stream| named(id, is_stream, ctx.extensions);
        let transports = engine.get::<Transports>().filter_map(|it| {
            let (id, is_stream) = it.call(|it| (it.id(), it.is_stream()))?;
            Some(names(id, is_stream))
        });
        let kinds: Vec<Kind> = engine
            .get::<FieldKinds>()
            .filter_map(|it| read_kind(it.share(), ctx.extensions))
            .collect();
        let options = kinds.iter().flat_map(|kind| kind.options);
        let options = options.map(|it| (it.id.to_owned(), names(it.id, false).label));
        Self {
            functions: functions(engine, ctx.extensions),
            transports: transports.collect(),
            options: options.collect(),
            kinds,
            messages: script.messages().cloned().collect(),
            components: components(ctx),
            objects: objects(ctx.world),
            variables: script.variables().map(str::to_owned).collect(),
            ready: ctx
                .extensions
                .get::<ReadyBlocks>()
                .filter_map(|it| it.call(Clone::clone))
                .collect(),
        }
    }

    /// The function that has a name, if a plugin gives it.
    ///
    /// # Arguments
    ///
    /// * `name` - Its name.
    pub fn function(&self, name: &str) -> Option<&Function> {
        self.functions.iter().find(|it| it.name == name)
    }

    /// The function of a call that blocks can show whole.
    ///
    /// # Arguments
    ///
    /// * `call` - The call.
    pub fn called(&self, call: &Call) -> Option<&Function> {
        let function = self.function(&call.function);
        function.filter(|it| call.arguments.len() <= it.parameters.len())
    }

    /// The kind of field that has an id.
    ///
    /// # Arguments
    ///
    /// * `id` - The id.
    pub fn kind(&self, id: &str) -> Option<&Kind> {
        self.kinds.iter().find(|kind| kind.name.id == id)
    }

    /// What the user reads for an option of a field. It is its id if nothing tells
    /// more.
    ///
    /// # Arguments
    ///
    /// * `id` - The id of the option.
    pub fn option_label<'a>(&'a self, id: &'a str) -> &'a str {
        let known = self.options.iter().find(|(option, _)| option == id);
        known.map_or(id, |(_, label)| label)
    }

    /// The message that has a name.
    ///
    /// # Arguments
    ///
    /// * `name` - Its name.
    pub fn message(&self, name: &str) -> Option<&Message> {
        self.messages.iter().find(|it| it.name == name)
    }

    /// The texts that a parameter can have. `None` if it is not one of a list, or if there
    /// is nothing in the list yet.
    ///
    /// # Arguments
    ///
    /// * `kind` - The kind of the parameter.
    /// * `before` - The arguments that come before.
    pub fn choices(&self, kind: ParameterKind, before: &[Expression]) -> Option<Vec<String>> {
        let choices: Vec<String> = match kind {
            ParameterKind::Message => self.messages.iter().map(|it| it.name.clone()).collect(),
            ParameterKind::Side => Side::ALL.map(|side| side.name().to_owned()).into(),
            ParameterKind::Key => Key::ALL.iter().map(|key| key.name().to_owned()).collect(),
            ParameterKind::Component => self.components.iter().map(|it| it.0.clone()).collect(),
            ParameterKind::ObjectName => self.objects.clone(),
            ParameterKind::ComponentField => {
                let component = before.iter().rev().find_map(|it| match &it.kind {
                    ExpressionKind::Text(text) => self.components.iter().find(|(id, _)| id == text),
                    _ => None,
                });
                component.map(|(_, fields)| fields.clone())?
            }
            _ => return None,
        };
        (!choices.is_empty()).then_some(choices)
    }

    /// What the user reads for one of the [`choices`](Self::choices).
    ///
    /// # Arguments
    ///
    /// * `kind` - The kind of the parameter.
    /// * `choice` - The choice.
    pub fn choice_label(kind: ParameterKind, choice: &str) -> &str {
        match (kind, choice) {
            (ParameterKind::Side, "server") => tr("the server"),
            (ParameterKind::Side, "client") => tr("a player"),
            _ => choice,
        }
    }

    /// A call that the user then changes.
    ///
    /// # Arguments
    ///
    /// * `function` - The function.
    pub fn new_call(&self, function: &Function) -> String {
        let mut arguments: Vec<String> = Vec::new();
        for parameter in function.parameters {
            let argument = self.new_argument(function, parameter, &arguments);
            arguments.push(argument);
        }
        format!("{}({})", function.name, arguments.join(", "))
    }

    /// What an argument is at first, as it is written in the script.
    ///
    /// # Arguments
    ///
    /// * `function` - The function.
    /// * `parameter` - The parameter that needs it.
    /// * `before` - The arguments that come before.
    pub fn new_argument(
        &self,
        function: &Function,
        parameter: &Parameter,
        before: &[String],
    ) -> String {
        let mut examples = function.examples.iter();
        if let Some((_, example)) = examples.find(|(name, _)| *name == parameter.name) {
            return (*example).to_owned();
        }
        let kind = parameter.kind;
        let first = |kind| {
            self.choices(kind, &[])
                .and_then(|all| all.into_iter().next())
        };
        let text = |text: Option<String>| text_literal(&text.unwrap_or_default());
        match kind {
            ParameterKind::Any | ParameterKind::Number => "0".to_owned(),
            ParameterKind::Object | ParameterKind::Player => "1".to_owned(),
            ParameterKind::ComponentField => {
                let known = self.components.iter();
                let mut known = known.filter(|(id, _)| before.contains(&text_literal(id)));
                text(known.next().and_then(|(_, fields)| fields.first().cloned()))
            }
            ParameterKind::MessageValues => {
                let known = self.messages.iter();
                let mut known = known.filter(|it| before.contains(&text_literal(&it.name)));
                known
                    .next()
                    .map_or("{}".to_owned(), |it| self.new_values(it, &[]))
            }
            ParameterKind::Text
            | ParameterKind::ObjectName
            | ParameterKind::Component
            | ParameterKind::Key
            | ParameterKind::Message
            | ParameterKind::Side => text(first(kind)),
        }
    }

    /// The table of the values of a message.
    ///
    /// # Arguments
    ///
    /// * `message` - The message.
    /// * `known` - The names of some fields, with the text of their values.
    pub fn new_values(&self, message: &Message, known: &[(String, String)]) -> String {
        let fields = message.fields.iter().map(|field| {
            let value = known.iter().find(|(name, _)| *name == field.name);
            let value = value.map(|(_, value)| value.as_str());
            let example = || self.kind(&field.kind).map_or("0", |kind| &*kind.example);
            format!("{} = {}", field.name, value.unwrap_or_else(example))
        });
        let fields: Vec<_> = fields.collect();
        match fields.is_empty() {
            true => "{}".to_owned(),
            false => format!("{{ {} }}", fields.join(", ")),
        }
    }

    /// How many bits a field takes. `None` if it depends on its value, or if its options are
    /// wrong: its kind then cannot write anything.
    ///
    /// # Arguments
    ///
    /// * `field` - One of a message, as it is in the script.
    pub fn bits(&self, field: &Field) -> Option<usize> {
        let kind = &self.kind(&field.kind)?.shared;
        let sizes = kind.call(|kind| {
            kind.check(field).ok()?;
            let sizes = sizes(kind, field).map(|(size, _)| size);
            Some(sizes.collect::<Vec<_>>())
        });
        let sizes = sizes.flatten()?;
        let first = sizes.first().copied();
        first.filter(|first| sizes.iter().all(|size| size == first))
    }
}

/// The position of the parameter that names a message, in the function of a call.
///
/// # Arguments
///
/// * `call` - The call.
/// * `library` - What blocks know about the project.
pub fn message_argument(call: &Call, library: &Library) -> Option<usize> {
    argument_of(call, library, ParameterKind::Message)
}

/// The position of the parameter that has the values of a message.
///
/// # Arguments
///
/// * `call` - The call.
/// * `library` - What blocks know about the project.
pub fn values_argument(call: &Call, library: &Library) -> Option<usize> {
    argument_of(call, library, ParameterKind::MessageValues)
}

/// The position of the first parameter of a kind, in the function of a call.
///
/// # Arguments
///
/// * `call` - The call.
/// * `library` - What blocks know about the project.
/// * `kind` - The kind of the parameter.
fn argument_of(call: &Call, library: &Library, kind: ParameterKind) -> Option<usize> {
    let function = library.function(&call.function)?;
    function.parameters.iter().position(|it| it.kind == kind)
}

/// What the user reads for an id. It is the id itself if nothing tells more.
///
/// # Arguments
///
/// * `id` - The id.
/// * `is_stream` - Whether it is a transport that never loses a packet.
/// * `extensions` - What the plugins bring to the editor.
fn named(id: &str, is_stream: bool, extensions: &Extensions) -> Named {
    let mut looks = extensions.get::<NameLooks>();
    let look = looks.find_map(|it| {
        let texts = it.call(|it| (it.id == id).then_some((it.label, it.help)));
        texts.flatten()
    });
    let (label, help) = look.map_or((id, ""), |(label, help)| (tr(label), help));
    Named {
        id: id.to_owned(),
        label: label.to_owned(),
        help: if help.is_empty() { "" } else { tr(help) }.to_owned(),
        is_stream,
    }
}

/// How many bits a field takes for each example that it accepts, with the text of the
/// example.
///
/// # Arguments
///
/// * `kind` - The kind of the field.
/// * `field` - The field, with its options.
fn sizes<'a>(
    kind: &'a dyn FieldKind,
    field: &'a Field,
) -> impl Iterator<Item = (usize, &'static str)> + 'a {
    examples().into_iter().filter_map(|(value, text)| {
        let mut writer = BitWriter::default();
        kind.write(field, &value, &mut writer).ok()?;
        Some((writer.size(), text))
    })
}

/// Reads a kind of field. `None` if its plugin fails.
///
/// # Arguments
///
/// * `shared` - The kind.
/// * `extensions` - What the plugins bring to the editor.
fn read_kind(shared: SharedExtension<dyn FieldKind>, extensions: &Extensions) -> Option<Kind> {
    let field = Field::default();
    let (id, options, example) = shared.call(|kind| {
        let example = sizes(kind, &field).next();
        (kind.id(), kind.options(), example.map(|(_, text)| text))
    })?;
    Some(Kind {
        name: named(id, false, extensions),
        options,
        example: example.unwrap_or("0").to_owned(),
        shared,
    })
}

/// The functions of the plugins, with what the user reads for them.
///
/// # Arguments
///
/// * `engine` - What the plugins bring to the engine.
/// * `extensions` - What the plugins bring to the editor.
fn functions(engine: &Extensions, extensions: &Extensions) -> Vec<Function> {
    let functions = engine.get::<ScriptFunctions>().filter_map(|it| {
        let (name, parameters, gives_value) =
            it.call(|it| (it.name(), it.parameters(), it.gives_value()))?;
        let mut looks = extensions.get::<FunctionLooks>();
        let look = looks.find_map(|it| {
            let look = it.call(|it| (it.name == name).then(|| it.clone()));
            look.flatten()
        });
        let plain = || {
            let names = parameters.iter().map(|it| format!(" {{{}}}", it.name));
            format!("{name}{}", names.collect::<String>())
        };
        Some(Function {
            name,
            parameters,
            gives_value,
            category: look.as_ref().map_or(Category::Purple, |look| look.category),
            examples: look.as_ref().map_or(&[], |look| look.examples),
            phrase: look.map_or_else(plain, |look| tr(look.phrase).to_owned()),
        })
    });
    functions.collect()
}

/// The components of the objects of the scene with the paths of their fields, but not
/// what plugins keep for themselves.
///
/// # Arguments
///
/// * `ctx` - What the panel can read and change.
fn components(ctx: &PanelContext) -> Vec<(String, Vec<String>)> {
    let mut found: Vec<(String, Vec<String>)> = Vec::new();
    for entity in ctx.world.entities() {
        for id in ctx.world.components_of(entity) {
            let is_hidden = ctx.looks.get(id).is_some_and(|look| look.is_hidden);
            if is_hidden || found.iter().any(|(known, _)| known == id) {
                continue;
            }
            if let Some(Ok(value)) = ctx.world.value(entity, id) {
                let mut fields = Vec::new();
                list_fields(&value, "", &mut fields);
                found.push((id.to_owned(), fields));
            }
        }
    }
    found.sort();
    found
}

/// Adds the paths of what a value holds, such as `translation.x`.
///
/// # Arguments
///
/// * `value` - The value.
/// * `start` - The path of the value, with a dot at its end. Empty for a whole component.
/// * `fields` - The list that gets them.
fn list_fields(value: &Value, start: &str, fields: &mut Vec<String>) {
    let parts: Vec<(String, &Value)> = match value {
        Value::Object(parts) => parts.iter().map(|(name, it)| (name.clone(), it)).collect(),
        Value::Array(parts) if (2..=4).contains(&parts.len()) => {
            let names = ["x", "y", "z", "w"].map(str::to_owned);
            names.into_iter().zip(parts).collect()
        }
        _ => return,
    };
    for (name, value) in parts {
        let path = format!("{start}{name}");
        fields.push(path.clone());
        list_fields(value, &format!("{path}."), fields);
    }
}

/// The names of the objects, in alphabetical order.
///
/// # Arguments
///
/// * `world` - The scene.
fn objects(world: WorldView) -> Vec<String> {
    let names = world.query::<&Name>();
    let names: BTreeSet<_> = names.iter().map(|name| name.0.clone()).collect();
    names.into_iter().collect()
}
