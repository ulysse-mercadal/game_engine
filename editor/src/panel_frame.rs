//! Draws the panels, and what is in the place of those that stopped.

use crate::dock::{Contents, Tab};
use crate::editor::Editor;
use crate::messages::EditorPanels;
use crate::panels::{PanelSlot, Panels};
use crate::party::RunningParty;
use editor_api::egui::{
    Context, Frame, Margin, Rect, RichText, ScrollArea, Sense, Ui, UiBuilder, vec2,
};
use editor_api::ui_kit::{
    Button, ButtonKind, Icon, Theme, empty_state, error_details, semibold, size, tr, tr_with,
};
use editor_api::{
    Commands, FilePicker, GameState, Level, Messages, PanelContext, PartyRequest, Selection, Stats,
    Thumbnails, Workspace, WorldView,
};
use engine::Engine;
use engine_api::ResourceMap;
use std::time::Instant;

/// What the user asked about a panel that stopped.
enum Repair {
    Restart,
    ShowMessages,
    Close,
}

/// What the panels use during a frame, and what they ask for.
struct PanelFrame<'a> {
    engine: &'a Engine,
    panels: &'a mut Panels,
    messages: &'a mut Messages,
    selection: &'a mut Selection,
    session: &'a mut ResourceMap,
    files: &'a mut FilePicker,
    thumbnails: &'a mut Thumbnails,
    stats: &'a Stats,
    party: &'a RunningParty,
    /// The name of the scene.
    scene: &'a str,
    game: GameState,
    workspace: &'a Workspace,
    commands: Commands,
    party_requests: Vec<PartyRequest>,
    /// What the user chose for the panels that stopped, by the id of the panel.
    repairs: Vec<(&'static str, Repair)>,
}

impl PanelFrame<'_> {
    /// Draws a panel, or tells why it cannot be.
    ///
    /// # Arguments
    ///
    /// * `id` - The id of the panel.
    /// * `ui` - Where to draw it.
    fn show(&mut self, id: &str, ui: &mut Ui) {
        let missing = self.panels.missing(id, self.engine);
        let Some(panel) = self.panels.get_mut(id) else {
            let help = tr_with("No extension has the panel “{id}”.", &[("id", &id)]);
            return empty_state(ui, Icon::Plugin, tr("Missing panel"), &help);
        };
        if !missing.is_empty() {
            let missing = missing.join(", ");
            let help = tr_with("It needs: {extensions}.", &[("extensions", &missing)]);
            return empty_state(ui, Icon::Plugin, tr("Extension stopped"), &help);
        }
        if let Some(failure) = panel.failure() {
            let repair = failed_ui(ui, tr(&panel.title), failure);
            self.repairs.extend(repair.map(|repair| (panel.id, repair)));
            return;
        }
        self.call(id, |panel, context| {
            panel.ui(&mut inside(ui, panel.is_full), context)
        });
    }

    /// Lets the panels that were not drawn go on with what they started.
    ///
    /// # Arguments
    ///
    /// * `window` - The window.
    fn follow_hidden(&mut self, window: &Context) {
        let hidden = self.panels.iter();
        let hidden = hidden.filter(|panel| !panel.is_drawn() && panel.failure().is_none());
        let hidden: Vec<_> = hidden.map(|panel| panel.id).collect();
        for id in hidden {
            if self.panels.missing(id, self.engine).is_empty() {
                self.call(id, |panel, context| panel.follow(window, context));
            }
        }
    }

    /// Runs the code of a panel, and tells the user if it stopped.
    ///
    /// # Arguments
    ///
    /// * `id` - The id of the panel.
    /// * `run` - The code. Returns why the panel stopped, if it did.
    fn call(
        &mut self,
        id: &str,
        run: impl FnOnce(&mut PanelSlot, &mut PanelContext) -> Option<String>,
    ) {
        let Some((panel, looks, extensions)) = self.panels.get_with_shared(id) else {
            return;
        };
        let mut view = std::mem::take(&mut panel.view);
        let mut context = PanelContext {
            world: WorldView::new(self.engine.world()),
            commands: &mut self.commands,
            selection: self.selection,
            view: &mut view,
            stats: self.stats,
            messages: self.messages,
            looks,
            extensions,
            session: self.session,
            files: self.files,
            thumbnails: self.thumbnails,
            scene: self.scene,
            game: self.game,
            party: self.party.view(),
            workspace: self.workspace,
        };
        let failure = run(panel, &mut context);
        self.party_requests.extend(context.party.take_requests());
        panel.view = view;
        if let Some(failure) = failure {
            let text = tr_with(
                "{panel} stopped: {error}",
                &[("panel", &tr(&panel.title)), ("error", &failure)],
            );
            self.messages.add(Level::Error, "extension", text);
        }
    }
}

impl Editor {
    /// Draws the panels. Returns what they asked for.
    ///
    /// # Arguments
    ///
    /// * `ui` - The window.
    /// * `area` - Where they go.
    pub(crate) fn show_panels(&mut self, ui: &mut Ui, area: Rect) -> (Commands, Vec<PartyRequest>) {
        let start = Instant::now();
        let tabs: Vec<_> = self.panels.iter().map(|it| (it.id, self.tab(it))).collect();
        let tab = |id: &str| {
            let known = tabs.iter().find(|(panel, _)| *panel == id);
            known.map(|(_, tab)| tab.clone())
        };
        let game = self.game_state();
        let workspace = self.workspace();
        let scene = self.scene_name().to_owned();
        self.panels.forget_areas();
        let layout = self.workspaces.layout(&workspace);
        let mut frame = PanelFrame {
            engine: &self.engine,
            panels: &mut self.panels,
            messages: &mut self.messages,
            selection: &mut self.selection,
            session: &mut self.session,
            files: &mut self.files,
            thumbnails: &mut self.thumbnails,
            stats: &self.stats,
            party: &self.party,
            scene: &scene,
            game,
            workspace: &workspace,
            commands: Commands::default(),
            party_requests: Vec::new(),
            repairs: Vec::new(),
        };
        layout.add_missing(&workspace.panels);
        let mut contents = Contents {
            tab: &tab,
            draw: &mut |id, ui| frame.show(id, ui),
            center: workspace.center(),
        };
        layout.ui(ui, area, &mut contents);
        frame.follow_hidden(ui.ctx());
        let PanelFrame {
            commands,
            party_requests,
            repairs,
            ..
        } = frame;
        for (panel, repair) in repairs {
            self.repair(panel, repair);
        }
        self.stats.panels = start.elapsed();
        (commands, party_requests)
    }

    /// What the tab of a panel shows. The one of the messages counts them.
    ///
    /// # Arguments
    ///
    /// * `panel` - The panel.
    fn tab(&self, panel: &PanelSlot) -> Tab {
        let count = |level| match panel.id {
            EditorPanels::MESSAGES => self.messages.count(level),
            _ => 0,
        };
        Tab {
            title: tr(&panel.title).to_owned(),
            icon: panel.icon,
            errors: count(Level::Error),
            warnings: count(Level::Warning),
            has_failed: panel.failure().is_some(),
            can_be_narrow: panel.can_be_narrow,
        }
    }

    /// Does what the user chose for a panel that stopped.
    ///
    /// # Arguments
    ///
    /// * `panel` - The id of the panel.
    /// * `repair` - What they chose.
    fn repair(&mut self, panel: &str, repair: Repair) {
        match repair {
            Repair::Restart => {
                if let Some(panel) = self.panels.get_mut(panel) {
                    panel.restart();
                }
            }
            Repair::ShowMessages => self.show_panel(EditorPanels::MESSAGES),
            Repair::Close => self.close_panel(panel),
        }
    }
}

/// The part of the place of a panel that it draws in, without the margin around it.
///
/// # Arguments
///
/// * `ui` - The place of the panel.
/// * `is_full` - Whether the panel takes all of it, without a margin.
fn inside(ui: &mut Ui, is_full: bool) -> Ui {
    let margin = if is_full { 0.0 } else { size::GAP };
    let area = ui.max_rect();
    let area = Rect::from_min_max(
        area.min + vec2(margin, margin / 3.0),
        area.max - vec2(margin, margin),
    );
    let mut inside = ui.new_child(UiBuilder::new().max_rect(area));
    inside.set_clip_rect(area.intersect(ui.clip_rect()));
    inside
}

/// What is in the place of a panel that stopped. Returns what the user chooses to do.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `title` - The title of the panel.
/// * `failure` - Why it stopped.
fn failed_ui(ui: &mut Ui, title: &str, failure: &str) -> Option<Repair> {
    let theme = Theme::of(ui);
    let margin = Margin::symmetric(14, 4);
    let content = |ui: &mut Ui| {
        ui.horizontal(|ui| {
            let (area, _) = ui.allocate_exact_size(vec2(20.0, 22.0), Sense::hover());
            Icon::Plugin.paint(ui, area.center(), 18.0, theme.error);
            let text = RichText::new(tr_with("{title} stopped", &[("title", &title)]));
            ui.label(text.font(semibold(13.0)));
        });
        let help = tr(
            "Only this panel stopped: the rest of the editor works, and your settings are kept.",
        );
        ui.label(RichText::new(help).color(theme.secondary));
        error_details(ui, failure, f32::INFINITY);
        ui.horizontal_wrapped(|ui| {
            let restart = Button::new(tr("Restart")).icon(Icon::Restart);
            let restart = restart.kind(ButtonKind::Main).show(ui).clicked();
            let show = Button::new(tr("Show the error")).show(ui).clicked();
            let close = Button::new(tr("Disable")).kind(ButtonKind::Quiet).show(ui);
            let restart = restart.then_some(Repair::Restart);
            let show = show.then_some(Repair::ShowMessages);
            let close = close.clicked().then_some(Repair::Close);
            restart.or(show).or(close)
        })
        .inner
    };
    ScrollArea::vertical()
        .show(ui, |ui| {
            Frame::new().inner_margin(margin).show(ui, content).inner
        })
        .inner
}
