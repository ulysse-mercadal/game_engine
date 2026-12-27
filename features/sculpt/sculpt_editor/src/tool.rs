use crate::WORKSPACE;
use crate::actions::Known;
use crate::area_view;
use crate::colors;
use crate::filter_view;
use crate::hand::{Hand, Sculpting, run_sections};
use crate::sculptor::Sculptor;
use crate::settings::{Held, SculptSettings};
use crate::target::{Target, kept_faces};
use crate::texture::BrushImages;
use edit_mesh_types::Domain;
use editor_api::egui::{Key, KeyboardShortcut, Modifiers, PointerButton, Ui};
use editor_api::ui_kit::{Icon, Theme, tr, tr_with};
use engine_api::{Extensions, ResourceMap};
use modeling_types::SculptObject;
use paint_editor_types::BRUSH_KEYS;
use scene_editor_types::{ToolContext, ToolKey, ToolView, ViewTool, view_hint};
use sculpt_editor_types::{
    DetailUse, SculptBrushKind, area_tools, sculpt_commands, sculpt_remakes, sculpt_spreads,
    section_keys,
};

/// Sculpts the selected mesh.
pub struct SculptTool;

impl ViewTool for SculptTool {
    fn id(&self) -> &'static str {
        "sculpt.tool"
    }

    fn label(&self) -> &'static str {
        "Sculpt"
    }

    fn icon(&self) -> Icon {
        Icon::Bump
    }

    fn key(&self) -> Option<Key> {
        None
    }

    fn order(&self) -> i32 {
        100
    }

    fn workspace(&self) -> Option<&str> {
        Some(WORKSPACE)
    }

    fn keys(&self, view: &ToolView) -> Vec<ToolKey> {
        let mut keys = [&BRUSH_KEYS[..], &colors::KEYS].concat();
        let commands = sculpt_commands(view.extensions).into_iter();
        keys.extend(commands.filter_map(|it| Some(tool_key(it.shortcut?, it.label))));
        let areas = area_tools(view.extensions).into_iter();
        keys.extend(areas.filter_map(|it| Some(ToolKey::new(Modifiers::NONE, it.key?, it.label))));
        let spreads = sculpt_spreads(view.extensions).into_iter();
        keys.extend(spreads.filter_map(|it| Some(tool_key(it.shortcut?, it.label))));
        let remakes = sculpt_remakes(view.extensions).into_iter();
        keys.extend(remakes.filter_map(|it| Some(tool_key(it.shortcut?, it.label))));
        let sections = section_keys(view.extensions).into_iter();
        keys.extend(sections.map(|it| tool_key(it.shortcut, it.label)));
        keys
    }

    fn uses_drag(
        &self,
        button: PointerButton,
        modifiers: Modifiers,
        session: &ResourceMap,
    ) -> bool {
        let settings = session.get::<SculptSettings>();
        let is_for_pivot = button == PointerButton::Secondary && modifiers.shift_only();
        is_for_pivot && settings.is_some_and(SculptSettings::may_use_pivot)
    }

    fn view_settings(&self, ctx: &ToolView, settings: &mut ResourceMap) {
        if let Some(sculptor) = ctx.session.get::<Sculptor>() {
            sculptor.show(ctx.world, settings);
        }
    }

    fn is_busy(&self, session: &ResourceMap) -> bool {
        let sculpting = session.get::<Sculpting>();
        sculpting.is_some_and(Sculpting::is_busy)
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut ToolContext) -> bool {
        let mut settings = ctx.session.remove::<SculptSettings>().unwrap_or_default();
        let mut sculpting = ctx.session.remove::<Sculpting>().unwrap_or_default();
        let mut sculptor = ctx.session.remove::<Sculptor>().unwrap_or_default();
        let mut images = ctx.session.remove::<BrushImages>().unwrap_or_default();
        ctx.session.remove::<Known>();
        let muted = Theme::of(ui).muted;
        let is_taken = match Target::find(ctx.world, ctx.selection.main()) {
            Ok(target) => {
                let mut hand = Hand {
                    ctx,
                    settings: &mut settings,
                    sculpting: &mut sculpting,
                    sculptor: &mut sculptor,
                    images: &mut images,
                    target: &target,
                };
                let is_taken = hand.work(ui);
                let faces = target.mesh.count(Domain::Face);
                let faces = tr_with("{count} faces", &[("count", &faces)]);
                let help = match sculptor.is_waiting() {
                    true => tr("The mesh is being prepared."),
                    false if is_useless(&settings, &target, ctx.extensions) => kept_faces(),
                    false if sculpting.whole.as_ref().is_some_and(|it| it.is_free) => {
                        tr("Click as far as wanted, Escape cancels")
                    }
                    false => help(&settings, ctx.extensions),
                };
                view_hint(ui, ctx.view.rect, &faces, help, muted);
                is_taken
            }
            Err(missing) => {
                if let Some(object) = missing.object() {
                    ctx.commands.hold(SculptObject(Some(object)));
                    ui.ctx().request_repaint();
                    if ui.rect_contains_pointer(ctx.view.rect) {
                        run_sections(ui, ctx, object);
                    }
                }
                let unknown = sculptor.start_again();
                if sculpting.give_up() {
                    ctx.commands.preview(unknown);
                }
                view_hint(ui, ctx.view.rect, tr("Sculpture"), missing.help(), muted);
                false
            }
        };
        ctx.session.insert(settings);
        ctx.session.insert(sculpting);
        ctx.session.insert(sculptor);
        ctx.session.insert(images);
        is_taken
    }
}

/// Whether the brush only changes the faces, when they have to stay.
///
/// # Arguments
///
/// * `settings` - What the user chose.
/// * `target` - What they sculpt.
/// * `extensions` - What the plugins provide.
fn is_useless(settings: &SculptSettings, target: &Target, extensions: &Extensions) -> bool {
    let only_faces = |brush: SculptBrushKind| brush.detail == DetailUse::Only;
    let is_brush = matches!(settings.held, Held::Brush);
    is_brush && target.check_faces().is_err() && settings.kind(extensions).is_some_and(only_faces)
}

/// What the mouse and the keys do with what the user holds.
///
/// # Arguments
///
/// * `settings` - What they chose.
/// * `extensions` - What the plugins provide.
fn help(settings: &SculptSettings, extensions: &Extensions) -> &'static str {
    if let Some(tool) = settings.held_area(extensions) {
        return area_view::help(&tool, tool.shape(settings.area.shape));
    }
    if let Some(filter) = settings.held_filter(extensions) {
        return filter_view::help(&filter);
    }
    if settings.held == Held::Spread {
        return tr("Drag as far as wanted");
    }
    if matches!(settings.held, Held::Transform(_)) {
        return tr("Ctrl goes step by step, Shift + right click places the pivot");
    }
    tr("Shift smooths, Ctrl does the opposite, F size, Shift + F strength")
}

/// The key that a shortcut of a plugin takes in the view.
///
/// # Arguments
///
/// * `shortcut` - The shortcut.
/// * `label` - What it does, in English.
fn tool_key(shortcut: KeyboardShortcut, label: &'static str) -> ToolKey {
    ToolKey { shortcut, label }
}
