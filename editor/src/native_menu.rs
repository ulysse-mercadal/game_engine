//! The menus, in the bar of macOS.

use crate::Editor;
use crate::menus::{Item, Line, Menu as Content};
use editor_api::Level;
use editor_api::egui::{Context, KeyboardShortcut};
use editor_api::ui_kit::{tr, tr_with};
use muda::accelerator::Accelerator;
use muda::{CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

pub struct NativeMenu {
    /// It is removed from the bar when it is dropped.
    bar: Option<Menu>,
    /// What the bar was made from.
    content: Vec<Content>,
    chosen: Receiver<MenuEvent>,
}

impl NativeMenu {
    /// A bar that is still empty. The window is drawn again when the user chooses
    /// something in it.
    ///
    /// A choice that comes while the window closes is lost.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    pub fn new(ctx: &Context) -> Self {
        let (sender, chosen) = channel();
        let ctx = ctx.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event| {
            let _ = sender.send(event);
            ctx.request_repaint();
        })));
        Self {
            bar: None,
            content: Vec::new(),
            chosen,
        }
    }

    /// Does what the user chose since the last frame, and shows what changed.
    ///
    /// The system checks and unchecks items by itself, so they are made again after a
    /// choice.
    ///
    /// # Arguments
    ///
    /// * `editor` - The editor.
    /// * `ctx` - The window.
    pub fn update(&mut self, editor: &mut Editor, ctx: &Context) {
        let mut has_events = false;
        for event in self.chosen.try_iter() {
            has_events = true;
            let items = self.content.iter().flat_map(|menu| &menu.lines);
            let items = items.cloned().filter_map(Line::item);
            let mut items = items.enumerate();
            let chosen = items.find(|(index, _)| event.id == index.to_string());
            if let Some((_, item)) = chosen {
                editor.choose_from_system(ctx, item);
            }
        }
        if has_events {
            self.content.clear();
        }
        let content = editor.menus();
        if self.bar.is_some() && content == self.content {
            return;
        }
        match build(&content) {
            Ok(bar) => {
                bar.init_for_nsapp();
                self.bar = Some(bar);
            }
            Err(error) => {
                let text = tr_with("The menus cannot be shown: {error}", &[("error", &error)]);
                editor.messages.add(Level::Error, "macOS", text);
            }
        }
        self.content = content;
    }
}

/// Makes the bar of the system. The id of an item is its position among all of them.
///
/// The first menu gets the name of the program from the system.
///
/// # Arguments
///
/// * `content` - The menus.
fn build(content: &[Content]) -> muda::Result<Menu> {
    let bar = Menu::new();
    let program = Submenu::with_items(
        "game_engine",
        true,
        &[
            &PredefinedMenuItem::hide(Some(tr("Hide"))),
            &PredefinedMenuItem::hide_others(Some(tr("Hide the others"))),
            &PredefinedMenuItem::show_all(Some(tr("Show all"))),
        ],
    )?;
    bar.append(&program)?;
    let mut next = 0;
    for menu in content {
        let submenu = Submenu::new(menu.title, true);
        for line in &menu.lines {
            submenu.append(&*native(line, &mut next))?;
        }
        bar.append(&submenu)?;
    }
    Ok(bar)
}

/// An item as the system wants it.
///
/// # Arguments
///
/// * `line` - The item, or a separator.
/// * `next` - The next id, which goes up by one for each item.
fn native(line: &Line, next: &mut usize) -> Box<dyn IsMenuItem> {
    let Line::Item(item) = line else {
        return Box::new(PredefinedMenuItem::separator());
    };
    let id = next.to_string();
    *next += 1;
    let Item {
        label,
        is_checked,
        is_enabled,
        ..
    } = item;
    let shortcut = item.shortcut.as_ref().and_then(accelerator);
    match item.choice.is_state() {
        true => Box::new(CheckMenuItem::with_id(
            id,
            label,
            *is_enabled,
            *is_checked,
            shortcut,
        )),
        false => Box::new(MenuItem::with_id(id, label, *is_enabled, shortcut)),
    }
}

/// A shortcut as the system wants it. A key without Cmd is left to the window, or the user
/// could not write with it.
///
/// # Arguments
///
/// * `shortcut` - The shortcut.
fn accelerator(shortcut: &KeyboardShortcut) -> Option<Accelerator> {
    let modifiers = shortcut.modifiers;
    if !modifiers.command {
        return None;
    }
    let parts = [
        (true, "Cmd+"),
        (modifiers.shift, "Shift+"),
        (modifiers.alt, "Alt+"),
    ];
    let used = parts.into_iter().filter(|(is_used, _)| *is_used);
    let text: String = used
        .map(|(_, name)| name)
        .chain([shortcut.logical_key.name()])
        .collect();
    text.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_api::egui::{Key, Modifiers};

    #[test]
    fn the_keys_that_write_are_left_to_the_window() {
        for modifiers in [Modifiers::NONE, Modifiers::SHIFT, Modifiers::ALT] {
            let shortcut = KeyboardShortcut::new(modifiers, Key::B);
            assert!(accelerator(&shortcut).is_none(), "{shortcut:?}");
        }
        let undo = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);
        assert!(accelerator(&undo).is_some());
    }
}
