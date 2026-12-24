//! The menus, in the bar of macOS.

use crate::Editor;
use crate::menus::{Item, Line, Menu as Content};
use editor_api::Level;
use editor_api::egui::{Context, Key, KeyboardShortcut};
use muda::accelerator::Accelerator;
use muda::{CheckMenuItem, IsMenuItem, Menu, MenuEvent, PredefinedMenuItem, Submenu};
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
    pub fn new(ctx: &Context) -> Self {
        let (sender, chosen) = channel();
        let ctx = ctx.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event| {
            // The window may be closing.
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
    pub fn update(&mut self, editor: &mut Editor, ctx: &Context) {
        for event in self.chosen.try_iter() {
            let items = self.content.iter().flat_map(|menu| &menu.lines);
            let items = items.cloned().filter_map(Line::item);
            let mut items = items.enumerate();
            let chosen = items.find(|(index, _)| event.id == index.to_string());
            if let Some((_, item)) = chosen {
                editor.choose_from_system(ctx, item);
            }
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
                let text = format!("Les menus ne s'affichent pas : {error}");
                editor.messages.add(Level::Error, "macOS", text);
            }
        }
        self.content = content;
    }
}

fn build(content: &[Content]) -> muda::Result<Menu> {
    let bar = Menu::new();
    // The system gives the first one the name of the program.
    let program = Submenu::with_items(
        "game_engine",
        true,
        &[
            &PredefinedMenuItem::hide(None),
            &PredefinedMenuItem::hide_others(None),
            &PredefinedMenuItem::show_all(None),
        ],
    )?;
    bar.append(&program)?;
    // The position of an item, among all of them, is its id.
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
    let item = CheckMenuItem::with_id(id, label, *is_enabled, *is_checked, shortcut);
    Box::new(item)
}

fn accelerator(shortcut: &KeyboardShortcut) -> Option<Accelerator> {
    let modifiers = shortcut.modifiers;
    let key = match shortcut.logical_key {
        Key::Delete => "Backspace",
        key => key.name(),
    };
    let parts = [
        (modifiers.command, "Cmd+"),
        (modifiers.shift, "Shift+"),
        (modifiers.alt, "Alt+"),
    ];
    let used = parts.into_iter().filter(|(is_used, _)| *is_used);
    let text: String = used.map(|(_, name)| name).chain([key]).collect();
    text.parse().ok()
}
