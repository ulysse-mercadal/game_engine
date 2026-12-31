use schemars::JsonSchema;
use schemars::generate::SchemaSettings;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// What an AI can ask the editor. The comments below are what it reads.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(
    tag = "name",
    content = "arguments",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum Call {
    /// Describes what is open: the project and its folder, the scene, what is selected, the
    /// state of the game, the plugins. Start here.
    DescribeEditor {},
    /// Lists the objects of the scene as a tree, with their id, name and components.
    ListObjects {
        /// Only those whose name contains this text.
        #[serde(default)]
        search: Option<String>,
    },
    /// Reads every component of some objects.
    ReadObjects {
        /// Ids, such as `4v1`.
        objects: Vec<String>,
    },
    /// Lists the components that objects can have, with their fields, the values these take
    /// and what a new one holds.
    ListComponents {
        /// Only those whose id contains this text.
        #[serde(default)]
        search: Option<String>,
    },
    /// Changes the scene. The changes are made in order, all of them or none, and the user can
    /// undo them as one. Gives the ids of the new objects.
    ChangeScene {
        /// What the user reads in the menu to undo, in a few words.
        label: String,
        changes: Vec<Change>,
    },
    /// Looks for something that the editor can do, in every feature: arrange objects, edit a mesh,
    /// add a modifier, animate... Start here to change something: it is faster and more precise
    /// than the mouse. Without words, lists the ids of everything.
    SearchActions {
        /// What to do, in English, in a few words such as `round the edges`.
        #[serde(default)]
        words: Option<String>,
    },
    /// Tells what actions do and the settings that they take. Read it before you run one for the
    /// first time.
    DescribeActions { actions: Vec<ActionName> },
    /// Runs actions in order, all of them or none. The user can undo them as one. Each one works on
    /// what those before left, selection included. Gives what each one changed or found.
    RunActions {
        /// What the user reads in the menu to undo, in a few words.
        label: String,
        actions: Vec<ActionCall>,
    },
    /// Selects objects, as if the user clicked on them. None to select nothing.
    SelectObjects { objects: Vec<String> },
    /// Lists the items of the menus, with their id and whether they can be used now. They
    /// include undo, redo, the panels and the actions of plugins.
    ListMenus {},
    /// Uses an item of the menus.
    UseMenu {
        /// Id given by `list_menus`.
        item: String,
    },
    /// Replaces the scene by a new one, which is empty.
    NewScene {
        #[serde(default)]
        unsaved: OnUnsaved,
    },
    /// Opens a scene of the project.
    OpenScene {
        /// From the folder of the project, such as `scenes/start.scene`.
        path: String,
        #[serde(default)]
        unsaved: OnUnsaved,
    },
    /// Saves the scene.
    SaveScene {
        /// From the folder of the project, such as `scenes/cave.scene`. Where it was if there
        /// is none.
        #[serde(default)]
        path: Option<String>,
        /// Whether to replace another scene that is already there, or what another program
        /// wrote in this one. It cannot come back.
        #[serde(default)]
        replace: bool,
    },
    /// Starts or stops the game in the editor. The scene comes back as it was when the game
    /// stops. Click in the view of the game before pressing the keys that play it.
    ControlGame { action: GameAction },
    /// Lets time go by, for the game to run or something to load.
    Wait {
        /// 30 at most.
        seconds: f32,
    },
    /// Takes a picture of the window.
    TakeScreenshot {},
    /// Lists what is in the window: buttons, fields, texts, with their name, their value and
    /// where they are. More precise than a picture to click on something. What is `out of sight`
    /// has to be scrolled to first.
    ReadWindow {
        /// Only what has this text in its name or its value.
        #[serde(default)]
        search: Option<String>,
    },
    /// Clicks in the window.
    Click {
        target: Target,
        #[serde(default)]
        button: Button,
        /// 2 for a double click.
        #[serde(default = "one")]
        count: u8,
        /// Keys held meanwhile.
        #[serde(default)]
        modifiers: Vec<Modifier>,
    },
    /// Moves the mouse there, for instance to read what a button does.
    MoveMouse { target: Target },
    /// Drags something in the window.
    Drag {
        from: Target,
        to: Target,
        #[serde(default)]
        button: Button,
        #[serde(default)]
        modifiers: Vec<Modifier>,
    },
    /// Turns the wheel of the mouse.
    Scroll {
        target: Target,
        /// Lines, 100 at most, positive to see what is above or to get closer in the 3D view.
        lines: f32,
        #[serde(default)]
        modifiers: Vec<Modifier>,
    },
    /// Writes in the field that has the keyboard. Click on it first.
    TypeText { text: String },
    /// Presses keys together, then releases them.
    PressKeys {
        /// Such as `Enter`, `Escape`, `Delete`, `ArrowUp`, `Space`, `W` or `F2`.
        keys: Vec<String>,
        #[serde(default)]
        modifiers: Vec<Modifier>,
        /// How long to hold them, 10 at most. For a game.
        #[serde(default)]
        seconds: f32,
    },
    /// Reads the messages of the editor: errors, warnings and what happened, oldest first.
    ReadMessages {},
    /// Lists the files of the project.
    ListFiles {
        /// Only those whose path contains this text.
        #[serde(default)]
        search: Option<String>,
    },
    /// Reads a text file of the project, such as a scene, a shader or a pipeline.
    ReadFile {
        /// From the folder of the project.
        path: String,
    },
    /// Writes a text file of the project, new or not. This cannot be undone. The editor reads
    /// models, shaders and the open scene again, but `project.json` and the pipeline only when
    /// it is opened.
    WriteFile { path: String, content: String },
}

/// An action to read about.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ActionName {
    /// Id given by `search_actions`.
    pub action: String,
    /// The one of its kinds to read about, when it has some.
    #[serde(default)]
    pub kind: Option<String>,
}

/// An action to run.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ActionCall {
    /// Id given by `search_actions`.
    pub action: String,
    /// See `describe_actions`. Those that are missing have their default value. The text `$1`
    /// stands for the object that the first action of this call made or changed, `$2` for the one
    /// of the second. `$1.answer` stands for what the first one answered, and `$1.faces` for a
    /// part of it.
    #[serde(default)]
    pub settings: Map<String, Value>,
}

/// One change of the scene. `object` is the id of an object, such as `4v1`, or the `key` of one
/// that the same call creates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub enum Change {
    /// Adds an object.
    Create {
        /// To speak of it in the next changes of this call, such as `door`.
        #[serde(default)]
        key: Option<String>,
        #[serde(default)]
        name: Option<String>,
        /// The object it goes below.
        #[serde(default)]
        parent: Option<String>,
        /// Values by id of component. Fields that are missing get their default value.
        #[serde(default)]
        components: Map<String, Value>,
    },
    /// Removes an object and everything below it.
    Delete { object: String },
    /// Copies an object and everything below it.
    Duplicate { object: String },
    /// Changes a component, or adds it.
    Set {
        object: String,
        component: String,
        /// Fields that are missing keep the value they have, or get their default value. Lists
        /// and maps are replaced.
        #[serde(default)]
        value: Value,
    },
    /// Removes a component.
    Remove { object: String, component: String },
    /// Turns a component on or off without losing its values.
    Enable {
        object: String,
        component: String,
        enabled: bool,
    },
    /// Puts an object below another one, or below none.
    Move {
        object: String,
        #[serde(default)]
        parent: Option<String>,
    },
}

/// What to do with the changes that are not saved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OnUnsaved {
    /// Do nothing if there are some.
    #[default]
    Refuse,
    Save,
    /// They are lost.
    Discard,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GameAction {
    Start,
    Pause,
    Resume,
    /// Runs a single frame, then pauses.
    Step,
    Stop,
}

/// Something in the window.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Target {
    /// An element, by the id that `read_window` gives.
    Element { element: String },
    /// A point, from the top left corner, as in `read_window` and `take_screenshot`.
    Point { x: f32, y: f32 },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Button {
    #[default]
    Left,
    Middle,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Modifier {
    Shift,
    /// The command key on macOS.
    Control,
    Alt,
}

fn one() -> u8 {
    1
}

/// A [`Call`], as the protocol describes it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tool {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

/// Every [`Call`].
pub fn tools() -> Vec<Tool> {
    let settings = SchemaSettings::draft2020_12().with(|settings| {
        settings.inline_subschemas = true;
        settings.meta_schema = None;
    });
    let schema = settings.into_generator().into_root_schema_for::<Call>();
    let calls = schema.get("oneOf").and_then(Value::as_array);
    calls.into_iter().flatten().filter_map(tool).collect()
}

/// Describes one of the calls to the AI, or gives `None` if its schema has no name or
/// no description.
///
/// # Arguments
///
/// * `call` - The schema of one of the calls.
fn tool(call: &Value) -> Option<Tool> {
    Some(Tool {
        name: call["properties"]["name"]["const"].as_str()?.to_owned(),
        description: call["description"].as_str()?.replace('\n', " "),
        input_schema: call["properties"]["arguments"].clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_call_is_described() {
        let tools = tools();
        let names: Vec<_> = tools.iter().map(|tool| &*tool.name).collect();
        assert!(names.starts_with(&["describe_editor"]) && names.ends_with(&["write_file"]));
        for tool in &tools {
            assert!(!tool.description.is_empty(), "{}", tool.name);
            assert_eq!(tool.input_schema["type"], "object", "{}", tool.name);
        }
        let click = tools.iter().find(|tool| tool.name == "click").unwrap();
        assert_eq!(click.input_schema["required"], json!(["target"]));
    }

    #[test]
    fn a_mistake_is_not_ignored() {
        let read = |value: Value| serde_json::from_value::<Call>(value);
        let call = json!({ "name": "click", "arguments": { "target": { "x": 1, "y": 2 } } });
        let expected = Call::Click {
            target: Target::Point { x: 1.0, y: 2.0 },
            button: Button::Left,
            count: 1,
            modifiers: Vec::new(),
        };
        assert_eq!(read(call).unwrap(), expected);
        let call = json!({ "name": "save_scene", "arguments": { "file": "a.scene" } });
        let error = read(call).unwrap_err().to_string();
        assert!(error.contains("unknown field `file`"), "{error}");
    }
}
