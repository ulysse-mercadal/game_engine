//! What the user reads for what comes with the engine.

use crate::ScriptFiles;
use editor_api::ui_kit::{Category, Icon};
use editor_api::{ComponentLook, EditorRegistrar, FieldKind, FieldLook};
use network_editor_types::{
    EffectLook, EffectLooks, FunctionLook, FunctionLooks, LinkPreset, LinkPresets, NameLook,
    NameLooks, ReadyBlock, ReadyBlocks,
};

const FUNCTIONS: &[(&str, &str, Category)] = &[
    ("send", "send {message} with {values}", Category::Blue),
    (
        "send_to",
        "send to the player {player} {message} with {values}",
        Category::Blue,
    ),
    (
        "set",
        "set of {object} {component} {field} to {value}",
        Category::Green,
    ),
    (
        "get",
        "value {component} {field} of {object}",
        Category::Green,
    ),
    ("object", "the object {name}", Category::Green),
    (
        "player_object",
        "the object of the player {player}",
        Category::Green,
    ),
    ("log", "write {value} in the log", Category::Purple),
    ("key", "key {key} is held", Category::Purple),
    (
        "axis",
        "from -1 with {negative} to 1 with {positive}",
        Category::Purple,
    ),
    ("player", "my number", Category::Purple),
    ("players", "the players", Category::Purple),
    ("time", "the time", Category::Purple),
    ("delta", "the time since the last call", Category::Purple),
    ("ping", "the ping", Category::Purple),
    ("mix", "between {from} and {to} at {part}", Category::Purple),
    ("distance", "distance from {from} to {to}", Category::Purple),
];

const OBJECT: (&str, &str) = ("object", "player_object(1)");
const COMPONENT: (&str, &str) = ("component", "\"scene.transform\"");
const FIELD: (&str, &str) = ("field", "\"translation\"");
const EXAMPLES: &[(&str, &[(&str, &str)])] = &[
    ("get", &[OBJECT, COMPONENT, FIELD]),
    ("set", &[OBJECT, COMPONENT, FIELD, ("value", "{ 0, 0, 0 }")]),
];

const BLOCKS: &[ReadyBlock] = &[
    ReadyBlock {
        label: "if",
        text: "if true then\nend",
        category: Category::Orange,
    },
    ReadyBlock {
        label: "if, or else",
        text: "if true then\nelse\nend",
        category: Category::Orange,
    },
    ReadyBlock {
        label: "for each player",
        text: "for _, player in ipairs(players()) do\nend",
        category: Category::Orange,
    },
    ReadyBlock {
        label: "count",
        text: "for number = 1, 10 do\nend",
        category: Category::Orange,
    },
    ReadyBlock {
        label: "new variable",
        text: "local value = 0",
        category: Category::Purple,
    },
    ReadyBlock {
        label: "change a variable",
        text: "value = 0",
        category: Category::Purple,
    },
];

/// The id, the name, what it does and its unit.
const EFFECTS: &[(&str, &str, &str, &str)] = &[
    (
        "delay",
        "Delay",
        "How long each packet takes to go, in each direction.",
        "ms",
    ),
    (
        "jitter",
        "Jitter",
        "The delay changes by up to this much from a packet to the next.",
        "ms",
    ),
    (
        "loss",
        "Loss",
        "Packets that never arrive. TCP sends them again, so they are late instead.",
        "%",
    ),
    (
        "duplication",
        "Duplicates",
        "Packets that arrive twice. TCP hides them.",
        "%",
    ),
    (
        "bandwidth",
        "Bandwidth",
        "How much can go through. Packets wait for those before them. 0 for no limit.",
        "kbit/s",
    ),
];

const NAMES: &[(&str, &str, &str)] = &[
    (
        "udp",
        "UDP",
        "Fast. Packets can be lost: each message tells if it must arrive, and in order.",
    ),
    (
        "tcp",
        "TCP",
        "Everything arrives in order, but a loss makes everything behind it wait.",
    ),
    ("bool", "Yes or no", "1 bit."),
    ("u8", "Integer from 0 to 255", "8 bits."),
    ("u16", "Integer from 0 to 65,535", "16 bits."),
    ("u32", "Integer from 0 to 4 billion", "32 bits."),
    ("i8", "Integer from -128 to 127", "8 bits."),
    ("i16", "Integer up to ±32,768", "16 bits."),
    ("i32", "Integer up to ±2 billion", "32 bits."),
    ("f32", "Number", "32 bits, about 7 digits."),
    ("f64", "Precise number", "64 bits, about 16 digits."),
    (
        "fixed",
        "Number between two limits",
        "As many bits as you want: more bits, more precise.",
    ),
    ("text", "Text", "8 bits for a letter, and 8 for the size."),
    ("object", "Object", "The number of an object of the scene."),
    ("vector", "Position", "Three numbers of 32 bits."),
    (
        "rotation",
        "Rotation",
        "Its three smallest parts, and 2 bits.",
    ),
    ("min", "from", ""),
    ("max", "to", ""),
    ("bits", "bits", ""),
];

const PRESETS: &[LinkPreset] = &[
    LinkPreset {
        label: "Perfect",
        amounts: &[],
    },
    LinkPreset {
        label: "Fiber",
        amounts: &[("delay", 10.0), ("jitter", 2.0)],
    },
    LinkPreset {
        label: "Wi-Fi",
        amounts: &[("delay", 20.0), ("jitter", 15.0), ("loss", 1.0)],
    },
    LinkPreset {
        label: "Phone (4G)",
        amounts: &[("delay", 45.0), ("jitter", 25.0), ("loss", 2.0)],
    },
    LinkPreset {
        label: "Other continent",
        amounts: &[("delay", 120.0), ("jitter", 10.0), ("loss", 1.0)],
    },
    LinkPreset {
        label: "Very bad",
        amounts: &[
            ("delay", 150.0),
            ("jitter", 100.0),
            ("loss", 15.0),
            ("duplication", 5.0),
            ("bandwidth", 256.0),
        ],
    },
];

/// Adds what the user reads for the network: its functions, blocks, defects, names, ready
/// links and components.
///
/// # Arguments
///
/// * `registrar` - What gets them.
pub fn register(registrar: &mut EditorRegistrar) {
    for &(name, phrase, category) in FUNCTIONS {
        let examples = EXAMPLES.iter().find(|(it, _)| *it == name);
        registrar.provide::<FunctionLooks>(Box::new(FunctionLook {
            name,
            phrase,
            category,
            examples: examples.map_or(&[], |(_, examples)| examples),
        }));
    }
    for block in BLOCKS {
        registrar.provide::<ReadyBlocks>(Box::new(block.clone()));
    }
    for &(id, label, help, unit) in EFFECTS {
        registrar.provide::<EffectLooks>(Box::new(EffectLook {
            id,
            label,
            help,
            unit,
        }));
    }
    for &(id, label, help) in NAMES {
        registrar.provide::<NameLooks>(Box::new(NameLook { id, label, help }));
    }
    for preset in PRESETS {
        registrar.provide::<LinkPresets>(Box::new(preset.clone()));
    }
    let script = FieldLook::new("script", "Protocol").kind(FieldKind::File(ScriptFiles::ID));
    registrar.component(
        ComponentLook::new("network.game", Icon::Link)
            .named("Network game")
            .field(script),
    );
    let number = FieldLook::new("number", "Player");
    registrar.component(
        ComponentLook::new("network.player", Icon::StartPoint)
            .named("Network player")
            .field(number),
    );
}
