use crate::folders::{self, ROOT};
use crate::import::{self, Import};
use asset_editor_types::{
    AddAsset, AssetFiles, KindInfo, Listing, OpenAsset, can_open, kind_of, kinds, name_of,
    parent_of, picture, spawn,
};
use editor_api::egui::{
    Align, Align2, Context, FontId, Id, Key, LayerId, Layout, Order, Rect, Response, RichText,
    ScrollArea, StrokeKind, Ui, UiBuilder, vec2,
};
use editor_api::ui_kit::{
    Button, Entry, Icon, SMALL, Theme, Tile, choice, context_menu, empty_state, icon_button,
    line_text, search, size, tr,
};
use editor_api::{DraggedFile, Panel, PanelContext};
use engine_api::Assets;
use std::sync::Arc;

/// Below this width, the folders are a list above the files.
const NARROW: f32 = 520.0;
/// Of the folders beside the files.
const FOLDERS: f32 = 172.0;
const TILE: f32 = 89.0;
/// In a narrow panel.
const FEWEST_TILES: usize = 3;
const ALL_KINDS: &str = "All types";

/// The panel that shows the files.
#[derive(Default)]
pub struct Browser {
    /// From the one of the assets, which is empty.
    folder: String,
    wanted: String,
    /// Id of the only kind to show.
    kind: Option<&'static str>,
    selected: Option<String>,
    import: Import,
    found: Found,
}

/// The files to show, which only change with this.
#[derive(Default)]
struct Found {
    listing: Arc<Listing>,
    folder: String,
    wanted: String,
    kind: Option<KindInfo>,
    files: Arc<[String]>,
}

/// What the user asks for a file.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Choice {
    /// Whatever makes the most sense for it.
    Use,
    CopyPath,
}

impl Panel for Browser {
    fn title(&self) -> &str {
        "Assets"
    }

    fn icon(&self) -> Icon {
        Icon::Folder
    }

    fn takes_files(&self) -> bool {
        true
    }

    fn follow(&mut self, window: &Context, ctx: &mut PanelContext) {
        let assets = ctx.world.resource::<Assets>();
        if let Some(assets) = assets.map(|assets| assets.folder.clone()) {
            self.import.follow(window, ctx, &assets);
        }
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let assets = ctx.world.resource::<Assets>();
        let Some(assets) = assets.map(|assets| assets.folder.clone()) else {
            return;
        };
        self.import.update(ui, ctx, &assets, &self.folder);
        let files = ctx.session.get_or_default::<AssetFiles>();
        let Some(listing) = files.update(&assets, ui.ctx()) else {
            return;
        };
        if !listing.has_folder(&self.folder) {
            self.folder.clear();
        }
        let kinds = kinds(ctx.extensions, ctx.world);
        let area = ui.available_rect_before_wrap();
        if area.width() < NARROW {
            self.narrow(ui, ctx, &listing, &kinds);
        } else {
            self.wide(ui, ctx, &listing, &kinds, area);
        }
        show_where_files_are_dropped(ui, area);
    }
}

impl Browser {
    /// Draws the folders beside the files.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `ctx` - What the panel can read and change.
    /// * `listing` - The folders and the files.
    /// * `kinds` - The kinds of files that are known.
    /// * `area` - Where to draw.
    fn wide(
        &mut self,
        ui: &mut Ui,
        ctx: &mut PanelContext,
        listing: &Arc<Listing>,
        kinds: &[KindInfo],
        area: Rect,
    ) {
        let left = area.with_max_x(area.left() + FOLDERS);
        let mut left_ui = ui.new_child(UiBuilder::new().max_rect(left));
        folders::tree(&mut left_ui, listing, &mut self.folder);
        let line = Rect::from_min_max(left.right_top(), left.right_bottom() + vec2(1.0, 0.0));
        let line = line.translate(vec2(size::GAP, 0.0));
        ui.painter().rect_filled(line, 0.0, Theme::of(ui).line);
        let right = area.with_min_x(line.right() + size::GAP + 2.0);
        let mut ui = ui.new_child(UiBuilder::new().max_rect(right));
        self.toolbar(&mut ui, ctx, kinds);
        self.files(&mut ui, ctx, listing, kinds);
    }

    /// Draws the path, then what filters the files.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `ctx` - What the panel can read and change.
    /// * `kinds` - The kinds of files that are known.
    fn toolbar(&mut self, ui: &mut Ui, ctx: &mut PanelContext, kinds: &[KindInfo]) {
        let (_, line) = ui.allocate_space(vec2(ui.available_width(), size::SEARCH));
        let layout = Layout::right_to_left(Align::Center);
        let mut ui = ui.new_child(UiBuilder::new().max_rect(line).layout(layout));
        let import = Button::new(tr("Import")).icon(Icon::Add);
        if import.show(&mut ui).clicked() {
            import::ask(ctx);
        }
        let space = vec2(120.0, size::FIELD);
        ui.allocate_ui(space, |ui| self.kind_choice(ui, kinds));
        let space = vec2(190.0, size::SEARCH);
        ui.allocate_ui(space, |ui| {
            search(ui, tr("Search for an asset"), &mut self.wanted);
        });
        let place = line.with_max_x(ui.min_rect().left() - size::GAP);
        self.path(&ui, place);
    }

    /// Writes the parents of the folder, then its name.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `area` - Where to write.
    fn path(&self, ui: &Ui, area: Rect) {
        let theme = Theme::of(ui);
        let font = FontId::proportional(12.0);
        let (parents, name) = match (parent_of(&self.folder), &*self.folder) {
            (_, "") => (String::new(), ROOT),
            ("", name) => (format!("{ROOT} / "), name),
            (parent, path) => {
                let parents = parent.replace('/', " / ");
                (format!("{parents} / "), name_of(path))
            }
        };
        let align = Align2::LEFT_CENTER;
        let shown = line_text(ui, area, &parents, font.clone(), theme.muted, align);
        let left = shown.area.right();
        if left < area.right() {
            line_text(ui, area.with_min_x(left), name, font, theme.text, align);
        }
    }

    /// Lets the user show only one kind of files.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `kinds` - The kinds of files that are known.
    fn kind_choice(&mut self, ui: &mut Ui, kinds: &[KindInfo]) {
        let labels = std::iter::once(ALL_KINDS)
            .chain(kinds.iter().map(|kind| kind.label))
            .map(tr);
        let labels: Vec<_> = labels.collect();
        let current = kinds.iter().position(|kind| Some(kind.id) == self.kind);
        let current = current.map_or(0, |index| index + 1);
        if let Some(chosen) = choice(ui, tr("Type of asset"), Some(labels[current]), &labels) {
            self.kind = chosen.checked_sub(1).map(|index| kinds[index].id);
        }
    }

    /// Draws the folders above the files, when there is little room.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `ctx` - What the panel can read and change.
    /// * `listing` - The folders and the files.
    /// * `kinds` - The kinds of files that are known.
    fn narrow(
        &mut self,
        ui: &mut Ui,
        ctx: &mut PanelContext,
        listing: &Arc<Listing>,
        kinds: &[KindInfo],
    ) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let space = vec2(ui.available_width() - 28.0, size::SEARCH);
            ui.allocate_ui(space, |ui| {
                search(ui, tr("Search for an asset"), &mut self.wanted);
            });
            if icon_button(ui, Icon::Add, tr("Import")).clicked() {
                import::ask(ctx);
            }
        });
        folders::list(ui, listing, &mut self.folder);
        self.kind_choice(ui, kinds);
        self.files(ui, ctx, listing, kinds);
    }

    /// The files of the folder, or those below that a search finds.
    ///
    /// # Arguments
    ///
    /// * `listing` - The folders and the files.
    /// * `kinds` - The kinds of files that are known.
    fn find(&mut self, listing: &Arc<Listing>, kinds: &[KindInfo]) -> Arc<[String]> {
        let kind = kinds.iter().find(|kind| Some(kind.id) == self.kind);
        let found = &self.found;
        let is_same = Arc::ptr_eq(&found.listing, listing)
            && (&found.folder, &found.wanted) == (&self.folder, &self.wanted)
            && found.kind.as_ref() == kind;
        if !is_same {
            let files = listing.files.iter();
            let files = files.filter(|path| self.is_found(path, kind));
            self.found = Found {
                files: files.cloned().collect(),
                listing: listing.clone(),
                folder: self.folder.clone(),
                wanted: self.wanted.clone(),
                kind: kind.cloned(),
            };
        }
        self.found.files.clone()
    }

    /// Whether a file is in the folder, or below it with a name that the user looks
    /// for.
    ///
    /// # Arguments
    ///
    /// * `path` - The file, from the folder of the assets.
    /// * `kind` - The kind to show. `None` for all of them.
    fn is_found(&self, path: &str, kind: Option<&KindInfo>) -> bool {
        let wanted = self.wanted.trim().to_lowercase();
        let is_named = if wanted.is_empty() {
            parent_of(path) == self.folder
        } else {
            let rest = path.strip_prefix(&self.folder);
            let is_below = self.folder.is_empty() || rest.is_some_and(|it| it.starts_with('/'));
            is_below && name_of(path).to_lowercase().contains(&wanted)
        };
        is_named && kind.is_none_or(|kind| kind.includes(path))
    }

    /// Draws the files, and only the lines that are seen: a folder can have thousands
    /// of files.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `ctx` - What the panel can read and change.
    /// * `listing` - The folders and the files.
    /// * `kinds` - The kinds of files that are known.
    fn files(
        &mut self,
        ui: &mut Ui,
        ctx: &mut PanelContext,
        listing: &Arc<Listing>,
        kinds: &[KindInfo],
    ) {
        let files = self.find(listing, kinds);
        if files.is_empty() {
            return self.nothing(ui);
        }
        ui.spacing_mut().item_spacing = vec2(size::GAP, size::GAP);
        let width = ui.available_width();
        let count = ((width + size::GAP) / (TILE + size::GAP)) as usize;
        let count = count.max(FEWEST_TILES);
        let gaps = size::GAP * (count - 1) as f32;
        let tile = ((width - gaps) / count as f32).clamp(1.0, TILE);
        let height = Tile::space(tile).y;
        let scroll = ScrollArea::vertical().id_salt("files").auto_shrink(false);
        scroll.show_rows(ui, height, files.len().div_ceil(count), |ui, lines| {
            for line in files.chunks(count).take(lines.end).skip(lines.start) {
                ui.horizontal(|ui| {
                    for path in line {
                        self.file(ui, ctx, path, kinds, tile);
                    }
                });
            }
        });
    }

    /// Tells why there is no file.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    fn nothing(&self, ui: &mut Ui) {
        if self.wanted.trim().is_empty() && self.kind.is_none() {
            let help = tr("Click Import to copy files here.");
            return empty_state(ui, Icon::Folder, tr("This folder is empty"), help);
        }
        let text = RichText::new(tr("No asset matches."));
        let text = text.color(Theme::of(ui).muted);
        ui.add_space(8.0);
        ui.vertical_centered(|ui| ui.label(text));
    }

    /// Draws a file, and does what the user asks for it.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `ctx` - What the panel can read and change.
    /// * `path` - The file, from the folder of the assets.
    /// * `kinds` - The kinds of files that are known.
    /// * `width` - The width of its tile.
    fn file(
        &mut self,
        ui: &mut Ui,
        ctx: &mut PanelContext,
        path: &str,
        kinds: &[KindInfo],
        width: f32,
    ) {
        let icon = kind_of(kinds, path).map_or(Icon::File, |kind| kind.icon);
        let tile = Tile {
            label: name_of(path),
            icon,
            picture: picture(ctx, path),
            is_selected: self.selected.as_deref() == Some(path),
        };
        let response = tile.show(ui, Id::unique(("asset", path)), width);
        if response.clicked() || response.secondary_clicked() || response.drag_started() {
            self.selected = Some(path.to_owned());
        }
        drag(ui, &response, path, icon);
        let mut choice = response.double_clicked().then_some(Choice::Use);
        if response.has_focus() && ui.input(|input| input.key_pressed(Key::Enter)) {
            choice = Some(Choice::Use);
        }
        context_menu(&response, |ui| {
            choice = menu(ui, ctx, path).or(choice);
        });
        match choice {
            Some(Choice::Use) => use_file(ctx, path),
            Some(Choice::CopyPath) => ui.ctx().copy_text(path.to_owned()),
            None => {}
        }
    }
}

/// Draws the menu of a file. Returns what the user chose.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `ctx` - What the panel can read and change.
/// * `path` - The file, from the folder of the assets.
fn menu(ui: &mut Ui, ctx: &PanelContext, path: &str) -> Option<Choice> {
    let mut choice = None;
    let use_it = match spawn(ctx.extensions, ctx.world, path) {
        Some(_) => Entry::new(tr("Add to the scene")).icon(Icon::Add),
        None => Entry::new(tr("Open")).enabled(can_open(ctx.extensions, ctx.world, path)),
    };
    if use_it.show(ui).clicked() {
        choice = Some(Choice::Use);
    }
    let copy = Entry::new(tr("Copy the path")).icon(Icon::Duplicate);
    if copy.show(ui).clicked() {
        choice = Some(Choice::CopyPath);
    }
    choice
}

/// Adds the file to the scene in the middle of the world, or opens it.
///
/// # Arguments
///
/// * `ctx` - What the panel can read and change.
/// * `path` - The file, from the folder of the assets.
fn use_file(ctx: &mut PanelContext, path: &str) {
    match spawn(ctx.extensions, ctx.world, path) {
        Some(_) => ctx.commands.act(&AddAsset {
            path: path.to_owned(),
            ..AddAsset::default()
        }),
        None => ctx.commands.act(&OpenAsset {
            path: path.to_owned(),
        }),
    }
}

/// Lets the user drag the file, and shows it beside the pointer meanwhile.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `response` - What the user does with the file.
/// * `path` - The file, from the folder of the assets.
/// * `icon` - The icon of the file.
fn drag(ui: &Ui, response: &Response, path: &str, icon: Icon) {
    response.dnd_set_drag_payload(DraggedFile {
        path: path.to_owned(),
    });
    let pointer = ui.input(|input| input.pointer.latest_pos());
    let Some(pointer) = pointer.filter(|_| response.dragged()) else {
        return;
    };
    let id = response.id.with("dragged");
    let place = Rect::from_min_size(pointer + vec2(12.0, 8.0), vec2(160.0, size::ROW));
    let layer = LayerId::new(Order::Tooltip, id);
    let builder = UiBuilder::new().layer_id(layer).max_rect(place);
    let ui = &Ui::new(ui.ctx().clone(), id, builder);
    let theme = Theme::of(ui);
    ui.painter().rect_filled(place, size::ROW / 2.0, theme.menu);
    icon.paint(ui, place.left_center() + vec2(15.0, 0.0), SMALL, theme.text);
    let inside = place.with_min_x(place.left() + 28.0);
    let inside = inside.with_max_x(place.right() - 10.0);
    let font = FontId::proportional(12.0);
    let align = Align2::LEFT_CENTER;
    line_text(ui, inside, name_of(path), font, theme.text, align);
}

/// Draws the panel in another color while files of another program are over the window.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `area` - The panel.
fn show_where_files_are_dropped(ui: &Ui, area: Rect) {
    if ui.input(|input| input.raw.hovered_files.is_empty()) {
        return;
    }
    let theme = Theme::of(ui);
    let painter = ui.painter();
    painter.rect_filled(area, 9.0, theme.drop);
    let line = (2.0, theme.green_text);
    painter.rect_stroke(area, 9.0, line, StrokeKind::Inside);
}
