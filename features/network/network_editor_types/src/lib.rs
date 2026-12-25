//! How plugins show what they add to the network. What has no look is shown with its name in
//! scripts.

use editor_api::ui_kit::Category;

engine_api::extension_point! {
    /// How blocks show the functions of scripts.
    pub FunctionLooks("network_editor.functions"): FunctionLook
}

engine_api::extension_point! {
    /// How to show the defects of a link.
    pub EffectLooks("network_editor.effects"): EffectLook
}

engine_api::extension_point! {
    /// What the user reads for the other names of scripts.
    pub NameLooks("network_editor.names"): NameLook
}

engine_api::extension_point! {
    /// Links that the user can try, such as the one of a phone.
    pub LinkPresets("network_editor.presets"): LinkPreset
}

engine_api::extension_point! {
    /// Blocks that the user can take, apart from those of the functions.
    pub ReadyBlocks("network_editor.blocks"): ReadyBlock
}

/// Texts are in English, and translated when they are shown.
#[derive(Clone, Debug)]
pub struct FunctionLook {
    /// In scripts.
    pub name: &'static str,
    /// What the block says, with each parameter where it goes: `send {message}`.
    pub phrase: &'static str,
    pub category: Category,
    /// What some parameters are in a new block, in Lua. The others get what the scene and the
    /// script have.
    pub examples: &'static [(&'static str, &'static str)],
}

/// Something that goes in an event.
#[derive(Clone, Debug)]
pub struct ReadyBlock {
    pub label: &'static str,
    /// In Lua.
    pub text: &'static str,
    pub category: Category,
}

#[derive(Clone, Debug)]
pub struct EffectLook {
    /// Of the [`LinkEffect`](../network_types/trait.LinkEffect.html).
    pub id: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub unit: &'static str,
}

/// For a transport, a kind of field or one of its options.
#[derive(Clone, Debug)]
pub struct NameLook {
    /// In scripts.
    pub id: &'static str,
    pub label: &'static str,
    pub help: &'static str,
}

#[derive(Clone, Debug)]
pub struct LinkPreset {
    pub label: &'static str,
    /// By defect. Those that are absent are at 0.
    pub amounts: &'static [(&'static str, f32)],
}
