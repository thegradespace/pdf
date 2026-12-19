//! Home tab, in the design Gradespace Sheets and Slides have on File › Home: a greeting by the time of day, Back to
//! document while one is open, a card to carry on with the last file, the tools to start with, the pinned tools, the
//! recent files in a bordered card (local only, never another app's list) and the pinned folders, on the framework's
//! start screen.

use std::cell::RefCell;

use craft::behavior::keyed;
use craft::behavior::{DisplayOrder, ItemSource, SizeHint};
use craft::keymap::CommandRef;
use craft::theme::TypeRole;
use craft::theme::variant::{Tone, Variant};
use craft::ui::buttons::{Button, IconButton};
use craft::ui::contract::Gap;
use craft::ui::contract::{ActivateOn, CollectionEvent, Pad, Props as _, Show as _, ShowCollection as _, ShowContainer as _, clicked};
use craft::ui::contract::{Entry, SelectMode, Sizing};
use craft::ui::display::Text;
use craft::ui::display::{Icon, Shade};
use craft::ui::layout::RowAlign;
use craft::ui::layout_components::{Row, Stack};
use craft::ui::list::{List, ListRow, RowEvent, TrailingFace, TrailingPart};
use craft::ui::menu::Menu;
use craft::ui::notices::Notice;
use craft::ui::primitives::IconSpec;
use craft::ui::runtime::env::Env;
use craft::ui::sections::{HeaderStrength, Section, TitleRow};
use craft::ui::shell::{StartAction, StartPlace, StartScreen};
use craft::ui::style::{DataColor, SurfaceKind, rgba_color};
use craft::ui::tile_grid::{CaptionPlace, GridZoom, Tile, TileGrid, TilePartEvent};
use pdfcraft_engine::catalog::{self, ToolGroup};

use crate::{PdfCraftApp, panels::human_size};

pub mod folders_ui;

const RECOMMENDED: [&str; 5] = ["organize", "comment", "form", "edit", "protect"];

/// What a section of the page asked for; the page runs it once the screen has been shown.
enum Asked {
    Select(&'static str),
    Open,
    Unpin(&'static str),
    PinTools,
    CloseCommunityCard,
    Link(&'static str),
    /// Back to document: show the document tab again.
    Back,
    OpenRecent(String),
    RemoveRecent(String),
    ClearRecent,
    Reveal(String),
}

/// Recommended actions use the compact cards, followed by the file picker.
fn recommended_grid(ui: &mut egui::Ui, groups: &[&'static ToolGroup], asked: &RefCell<Vec<Asked>>) {
    let out = TileGrid::<usize>::new(tl!("Recommended tools").to_string())
        .activate(ActivateOn::Click)
        .natural_height(true)
        .card()
        .caption(CaptionPlace::None)
        .aspect(2.0)
        .zoom(GridZoom::Fixed(1.05))
        .show_items(ui, &Tools(groups.len() + 1), &mut |key, _| {
            if let Some(g) = groups.get(*key) {
                let description =
                    g.sections.first().map(|s| s.items.iter().take(3).map(|i| tl!(i.label)).collect::<Vec<_>>().join(" · ")).unwrap_or_default();
                tool_tile(g, false).accessible_name(tl!(g.label).to_string()).detail(description).summary_action(tl!("Use now").to_string())
            } else {
                Tile::new(tl!("Open file").to_string()).icon(crate::icons::id("folder_open")).summary_action("")
            }
        });
    for event in out.response.events {
        if let CollectionEvent::Activate(key) = event {
            if let Some(g) = groups.get(key) {
                asked.borrow_mut().push(Asked::Select(g.id));
            } else if key == groups.len() {
                asked.borrow_mut().push(Asked::Open);
            }
        }
    }
}

/// Tool tiles keyed by their position in the shown list.
struct Tools(usize);

impl DisplayOrder<usize> for Tools {
    fn len(&self) -> usize {
        self.0
    }

    fn key(&self, at: usize) -> usize {
        at
    }

    fn index_of(&self, key: &usize) -> Option<usize> {
        (*key < self.0).then_some(*key)
    }
}

impl ItemSource<usize> for Tools {
    fn size_hint(&self, _at: usize) -> SizeHint {
        SizeHint::Aspect(1.0)
    }
}

/// The tile of tool group `g`; `unpinnable` adds the hover action that takes it off Home.
fn tool_tile(g: &'static ToolGroup, unpinnable: bool) -> Tile<'static> {
    let hue = DataColor::new(egui::Color32::from_rgb(g.hue[0], g.hue[1], g.hue[2]));
    let tile = Tile::new(tl!(g.label).to_string()).icon(crate::icons::id(g.icon)).hue(hue);
    if unpinnable { tile.action(crate::icons::id("close"), CommandRef::new("home.unpin_tool")) } else { tile }
}

/// A grid of the tools `groups`; a click selects a tool and, with `unpinnable`, the hover action unpins it.
///
/// The start page scrolls as a whole, so the grid takes the height of its rows and owns no scroll.
fn tool_grid(ui: &mut egui::Ui, name: &str, groups: &[&'static ToolGroup], unpinnable: bool, asked: &RefCell<Vec<Asked>>) {
    let out = TileGrid::<usize>::new(name.to_string()).activate(ActivateOn::Click).natural_height(true).show_items(
        ui,
        &Tools(groups.len()),
        &mut |key, _| tool_tile(groups[*key], unpinnable),
    );
    for event in out.response.events {
        match event {
            CollectionEvent::Activate(key) => {
                if let Some(g) = groups.get(key) {
                    asked.borrow_mut().push(Asked::Select(g.id));
                }
            }
            CollectionEvent::Item(key, TilePartEvent::Action(0)) => {
                if let Some(g) = groups.get(key) {
                    asked.borrow_mut().push(Asked::Unpin(g.id));
                }
            }
            _ => {}
        }
    }
}

/// The greeting for an hour of the local clock (0 to 23).
fn greeting_for(hour: u8) -> &'static str {
    match hour {
        0..=11 => tl!("Good morning"),
        12..=17 => tl!("Good afternoon"),
        _ => tl!("Good evening"),
    }
}

/// Home's heading: the greeting for the local time of day.
fn greeting() -> &'static str {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let hour = craft_i18n::DateTime::from_unix(i64::try_from(now).unwrap_or(0), craft_i18n::TimeZone::Local).hour;
    greeting_for(hour)
}

/// The folder a file is in, as Home shows it: its last two folders, the nearer last ("Documents › Contracts"). A
/// folder in the home folder is named from there ("Desktop"), so the user's own folder name never stands in for it.
fn short_folder(path: &str) -> String {
    short_folder_under(path, home_folder().as_deref())
}

/// The user's home folder; `None` on the web, or where the system names none.
fn home_folder() -> Option<std::path::PathBuf> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).filter(|home| !home.is_empty()).map(std::path::PathBuf::from)
    }
    #[cfg(target_arch = "wasm32")]
    None
}

/// [`short_folder`] with `home` as the home folder.
fn short_folder_under(path: &str, home: Option<&std::path::Path>) -> String {
    let Some(parent) = std::path::Path::new(path).parent() else { return String::new() };
    let named = |p: &std::path::Path| -> Vec<String> {
        p.components().filter(|c| matches!(c, std::path::Component::Normal(_))).filter_map(|c| c.as_os_str().to_str().map(str::to_owned)).collect()
    };
    let names = match home.and_then(|home| parent.strip_prefix(home).ok()) {
        Some(inside) if inside.as_os_str().is_empty() => return tl!("Home folder").to_owned(),
        Some(inside) => named(inside),
        None => named(parent),
    };
    let from = names.len().saturating_sub(2);
    names[from..].join(" › ")
}

/// When the file at `path` was last changed, in seconds since the Unix epoch; `None` when it can't be read.
fn modified_at(path: &str) -> Option<i64> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let at = std::fs::metadata(path).and_then(|meta| meta.modified()).ok()?;
        let since = at.duration_since(std::time::UNIX_EPOCH).ok()?;
        i64::try_from(since.as_secs()).ok()
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = path;
        None
    }
}

/// The recent paths whose change times were read, and the times: read once per change of the list, not every pass.
#[derive(Clone, Default)]
struct Modified(Vec<String>, Vec<Option<i64>>);

/// Each recent file's last change, read again only when the recent list changes.
fn recent_times(ui: &egui::Ui, paths: &[String]) -> Vec<Option<i64>> {
    let id = egui::Id::unique("gs-home-modified");
    let known: Option<Modified> = ui.ctx().data(|d| d.get_temp(id));
    if let Some(Modified(seen, times)) = known
        && seen == paths
    {
        return times;
    }
    let times: Vec<Option<i64>> = paths.iter().map(|path| modified_at(path)).collect();
    ui.ctx().data_mut(|d| d.insert_temp(id, Modified(paths.to_vec(), times.clone())));
    times
}

/// The stack of a card: the panel surface, padded, filling the row.
fn card_stack<'a>(salt: &str) -> Stack<'a> {
    Stack::new().id_salt(salt).surface(SurfaceKind::Panel).pad(Pad::Regular).gap(Gap::Stack).fill_width()
}

/// The theme's border round a card shown at `rect`.
fn outline(ui: &egui::Ui, rect: egui::Rect) {
    let env = Env::of(ui);
    let t = &env.tokens;
    let corners = egui::CornerRadius::same(t.shape.radius.panel.round().clamp(0.0, 255.0) as u8);
    let edge = egui::Stroke::new(t.stroke.thin, rgba_color(t.color.line.border));
    ui.painter().rect_stroke(rect, corners, edge, egui::StrokeKind::Inside);
}

/// A section's heading on Home.
fn subheading(ui: &mut egui::Ui, text: &str) {
    let _ = Text::new(text.to_string()).role(TypeRole::Heading).show(ui);
}

/// "Carry on where you left off": the last file's page icon, its name, when it was changed and its folder, and Open at
/// the card's end. The button is named with the file, so it is told apart from the title bar's Open.
fn carry_on(ui: &mut egui::Ui, file: &crate::RecentFile, edited: Option<String>, asked: &RefCell<Vec<Asked>>) {
    let name = tl!("Open {name}").replace("{name}", &file.name);
    let stack = card_stack("home-carry-on").footer(|ui, _| {
        if clicked(&Button::new(name.clone()).painted(tl!("Open").to_string()).id_salt("home-carry-on-open").variant(Variant::PRIMARY).show(ui)) {
            asked.borrow_mut().push(Asked::OpenRecent(file.path.clone()));
        }
    });
    let shown = stack.footer_beside().show(ui, |ui, _| {
        let _ = Row::new().gap(Gap::Section).align(RowAlign::Center).show(ui, |ui, _| {
            let _ = Icon::new(IconSpec::svg(crate::icons::id("file-text"))).show(ui);
            let _ = Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
                let _ = Text::new(tl!("Carry on where you left off").to_string()).role(TypeRole::Caption).shade(Shade::Muted).show(ui);
                let _ = Text::new(file.name.clone()).role(TypeRole::Heading).show(ui);
                let folder = short_folder(&file.path);
                let line = match &edited {
                    Some(age) => tl!("Edited {age} · {folder}").replace("{age}", age).replace("{folder}", &folder),
                    None => folder,
                };
                let _ = Text::new(line).shade(Shade::Muted).show(ui);
            });
        });
    });
    outline(ui, shown.output.rect);
}

/// The remove button of a recent row.
const REMOVE: TrailingPart = TrailingPart::new(0);

/// The context menu's entries on a recent row.
const MENU_OPEN: u8 = 0;
const MENU_REVEAL: u8 = 1;
const MENU_REMOVE: u8 = 2;
const MENU_CLEAR: u8 = 3;

/// The recent files in a bordered card, one line each: the file's icon, its name, its short folder ([`short_folder`])
/// after it and its pages and size at the end, with the full path as the row's tooltip. A click opens a file; the
/// row's remove button, the Delete key and its menu take it off the list.
fn recent_card(ui: &mut egui::Ui, files: &[crate::RecentFile], ages: &[Option<String>], asked: &RefCell<Vec<Asked>>) {
    let menu_id = egui::Id::unique("gs-home-recent-menu");
    let mut menu_row: Option<String> = ui.ctx().data(|d| d.get_temp(menu_id));
    let shown = card_stack("home-recent").show(ui, |ui, _| {
        let _ = TitleRow::new(tl!("Recent").to_string()).strength(HeaderStrength::Heading).level(2).show(ui);
        if files.is_empty() {
            let _ = Text::new(tl!("Files you open in PdfCraft appear here").to_string()).shade(Shade::Muted).show(ui);
            return;
        }
        let file_of = |path: &String| files.iter().position(|file| &file.path == path);
        let source = keyed(files, |file: &crate::RecentFile| file.path.clone()).with_text(|file| std::borrow::Cow::Borrowed(file.name.as_str()));
        let out = List::<String>::new(tl!("Recent").to_string())
            .id_salt("home-recent-rows")
            .select(SelectMode::Single)
            .deletable(true)
            .activate(ActivateOn::Click)
            .sizing(Sizing::FillWidth)
            .natural_height(true)
            .show_items(ui, &source, &mut |path, _| {
                let Some(at) = file_of(path) else { return ListRow::new(String::new()) };
                let file = &files[at];
                let remove = tl!("Remove {name} from Recent").replace("{name}", &file.name);
                let pages = crate::i18n::trn(crate::i18n::current(), file.pages as u64, "{n} page", "{n} pages");
                let note = match ages.get(at).cloned().flatten() {
                    Some(age) => format!("{pages} · {age}"),
                    None => format!("{pages} · {}", human_size(file.size)),
                };
                ListRow::new(file.name.clone())
                    .detail(short_folder(&file.path))
                    .tooltip(file.path.clone())
                    .icon(IconSpec::svg(crate::icons::id("file-text")))
                    .trailing(note)
                    .trailing_part_revealed(REMOVE, TrailingFace::Icon(IconSpec::svg(crate::icons::id("close"))), remove)
            });
        for event in out.events {
            match event {
                CollectionEvent::Activate(path) => asked.borrow_mut().push(Asked::OpenRecent(path)),
                CollectionEvent::Delete(paths) => asked.borrow_mut().extend(paths.into_iter().map(Asked::RemoveRecent)),
                CollectionEvent::Item(path, RowEvent::Trailing { part, .. }) if part == REMOVE => asked.borrow_mut().push(Asked::RemoveRecent(path)),
                CollectionEvent::ContextMenu(request) => menu_row = Some(request.key),
                _ => {}
            }
        }
        if let Some(path) = menu_row.clone() {
            let mut entries = vec![Entry::new(MENU_OPEN, tl!("Open").to_string())];
            if cfg!(not(target_arch = "wasm32")) {
                entries.push(Entry::new(MENU_REVEAL, tl!("Show in Folder").to_string()));
            }
            entries.push(Entry::new(MENU_REMOVE, tl!("Remove from List").to_string()));
            entries.push(Entry::new(MENU_CLEAR, tl!("Clear Recent Files").to_string()));
            let menu = Menu::context(tl!("Recent file"), &out.response).pick(ui, &entries);
            match menu.picked {
                Some(MENU_OPEN) => asked.borrow_mut().push(Asked::OpenRecent(path)),
                Some(MENU_REVEAL) => asked.borrow_mut().push(Asked::Reveal(path)),
                Some(MENU_REMOVE) => asked.borrow_mut().push(Asked::RemoveRecent(path)),
                Some(MENU_CLEAR) => asked.borrow_mut().push(Asked::ClearRecent),
                _ => {}
            }
            if menu.closed.is_some() {
                menu_row = None;
            }
        }
    });
    outline(ui, shown.output.rect);
    ui.ctx().data_mut(|d| {
        if let Some(row) = menu_row {
            d.insert_temp(menu_id, row);
        } else {
            d.remove::<String>(menu_id);
        }
    });
}

/// The document tab Back to document returns to: the main pane's first tab, else any open document.
fn back_target(app: &PdfCraftApp) -> Option<usize> {
    app.tabs_in(crate::panes::Place::Main).first().copied().or_else(|| (!app.views.is_empty()).then_some(0))
}

/// Draw the Home page: a greeting, Back to document while one is open, the carry-on card for the last file, the tools
/// to start with, the pinned tools, the recent files in a card and the pinned folders.
pub fn show(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    #[cfg(not(target_arch = "wasm32"))]
    app.refresh_pinned(ui.input(|i| i.time));

    let recent: Vec<crate::RecentFile> = app
        .recent
        .iter()
        .take(app.recent_limit)
        .map(|r| crate::RecentFile { name: r.name.clone(), path: r.path.clone(), pages: r.pages, size: r.size })
        .collect();
    let paths: Vec<String> = recent.iter().map(|r| r.path.clone()).collect();
    let times = recent_times(ui, &paths);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok().and_then(|d| i64::try_from(d.as_secs()).ok());
    let env = Env::of(ui);
    let ages: Vec<Option<String>> =
        times.iter().map(|at| Some(env.relative_age(now?.saturating_sub((*at)?).max(0).unsigned_abs(), craft::i18n::AgeStyle::Long))).collect();
    #[cfg(not(target_arch = "wasm32"))]
    let pinned_folders = app.pinned_folders(&Env::of(ui));

    let pinned_tools: Vec<&'static ToolGroup> = app.pinned_tools.iter().filter_map(|id| catalog::group(id)).collect();
    let recommended: Vec<&'static ToolGroup> = RECOMMENDED.iter().filter(|id| !app.is_tool_pinned(id)).filter_map(|id| catalog::group(id)).collect();
    // Gradespace PDF: upstream's community card invites people to upstream's Discord (`brand::COMMUNITY_CHAT`).
    let community_card = crate::brand::COMMUNITY_CHAT && !app.community_card_closed;
    let back = back_target(app);
    let asked = RefCell::new(Vec::new());

    // PLAN: assumed fields `recent_view: RecentView` and `recent_sort: RecentSort` on PdfCraftApp (pdf-hub-w1).
    let (mut view, mut sort) = (app.recent_view, app.recent_sort);
    let mut screen = StartScreen::new(craft::ui::contract::Bind::bound(&mut view), craft::ui::contract::Bind::bound(&mut sort), &[])
        // Home draws the recent files in its own card (with each file's folder named briefly), so the framework's
        // Recent section is left out.
        .max_recent(0)
        .heading_sections()
        .pinned_first()
        .offers_new(false)
        // Open is in the title bar, as in production.
        .offers_open(false)
        .pinned_title(tl!("Folders").to_string())
        .section(StartPlace::BeforeRecent, |ui, _| {
            if back.is_some()
                && clicked(
                    &Button::new(tl!("Back to document").to_string())
                        .id_salt("home-back")
                        .variant(Variant::GHOST)
                        .icon(crate::icons::id("arrow-left"))
                        .show(ui),
                )
            {
                asked.borrow_mut().push(Asked::Back);
            }
            let _ = Text::new(greeting().to_string()).role(TypeRole::Display).show(ui);
            if let Some(last) = recent.first() {
                carry_on(ui, last, ages.first().cloned().flatten(), &asked);
            }
            if community_card {
                Stack::new().label(tl!("Join the ArtCraft community")).fill_width().surface(SurfaceKind::Raised).pad(Pad::Regular).show(
                    ui,
                    |ui, _| {
                        Row::new().show(ui, |ui, _| {
                            let _ = Text::new(tl!("Join the ArtCraft community").to_string()).role(TypeRole::Heading).show(ui);
                            if clicked(&IconButton::new(crate::icons::id("close")).id_salt("community-close").label(tl!("Close")).show(ui)) {
                                asked.borrow_mut().push(Asked::CloseCommunityCard);
                            }
                        });
                        let _ = Text::new(tl!("Get help, share feedback and follow development on Discord.").to_string()).show(ui);
                        Row::new().wrap(true).show(ui, |ui, _| {
                            for (i, link) in pdfcraft_engine::links::LINKS.iter().enumerate() {
                                let label = tl!(link.label);
                                let variant = if i == 0 { craft::theme::Variant::PRIMARY } else { craft::theme::Variant::SECONDARY };
                                if clicked(&Button::new(label.to_string()).variant(variant).icon(crate::icons::id(link.icon)).show(ui)) {
                                    asked.borrow_mut().push(Asked::Link(link.command));
                                }
                            }
                        });
                    },
                );
            }
            subheading(ui, tl!("Start with a tool"));
            recommended_grid(ui, &recommended, &asked);
            // The heading is the page's, with "Pin a tool…" at its end, as the framework's own sections show theirs.
            let _ = Section::fixed(tl!("Pinned Tools").to_string())
                .strength(HeaderStrength::Heading)
                .quiet_header()
                .header_gap(Gap::Section)
                .controls(|ui, _| {
                    if Button::new(tl!("Pin a tool…").to_string())
                        .id_salt("pin-a-tool")
                        .variant(Variant::GHOST)
                        .icon(crate::icons::id("pin"))
                        .show(ui)
                        .clicks
                        > 0
                    {
                        asked.borrow_mut().push(Asked::PinTools);
                    }
                })
                .show(ui, |ui, _| {
                    if pinned_tools.is_empty() {
                        let _ = Notice::new(Tone::Neutral, tl!("Pin your favorite tools here for quick access.").to_string()).show(ui);
                    } else {
                        tool_grid(ui, tl!("Pinned Tools"), &pinned_tools, true, &asked);
                    }
                });
            ui.add_space(Env::of(ui).tokens.space.gap.section);
            if app.recent_limit > 0 {
                recent_card(ui, &recent, &ages, &asked);
            }
        })
        .section(StartPlace::AfterSections, |ui, _| {
            let _ = Text::new(tl!("Privacy").to_uppercase()).role(TypeRole::Label).show(ui);
            let _ =
                Text::new(tl!("PdfCraft works offline. No telemetry, no account, and no cloud processing unless you add a provider.").to_string())
                    .show(ui);
        });
    #[cfg(not(target_arch = "wasm32"))]
    {
        screen = screen.pinned(&pinned_folders);
    }
    let actions = screen.show(ui).actions;
    app.recent_view = view;
    app.recent_sort = sort;

    for action in actions {
        match action {
            StartAction::Open => app.open_dialog(),
            StartAction::OpenRecent(path) | StartAction::OpenPinnedFile(path) => app.open_recent(&path.to_string_lossy()),
            StartAction::RemoveRecent(path) => {
                let path = path.to_string_lossy();
                app.recent.retain(|r| r.path != path);
            }
            StartAction::ClearRecent => {
                app.execute(ui.ctx(), "file.clear_recent");
            }
            #[cfg(not(target_arch = "wasm32"))]
            StartAction::RevealRecent(path) | StartAction::OpenPinned(path) => crate::menus::tab_context::reveal_on_jobs(app, path),
            StartAction::PinFolder => app.pin_folder_dialog(),
            StartAction::UnpinFolder(path) => app.unpin_folder(&path.to_string_lossy()),
            StartAction::FoldPinned(path) => app.pinned.toggle_collapsed(&path.to_string_lossy()),
            StartAction::ExpandPinned(path) => app.pinned.toggle_expanded(&path.to_string_lossy()),
            _ => {}
        }
    }
    for ask in asked.into_inner() {
        match ask {
            Asked::Select(id) => app.select_tool(ui.ctx(), id),
            Asked::Open => app.open_dialog(),
            Asked::Unpin(id) => app.unpin_tool(id),
            // PLAN: assumed `PdfCraftApp::open_pin_tools(&mut self)` (pdf-dialogs-w9).
            Asked::PinTools => app.open_pin_tools(),
            Asked::CloseCommunityCard => app.community_card_closed = true,
            Asked::Link(id) => {
                app.execute(ui.ctx(), id);
            }
            Asked::Back => {
                if let Some(index) = back_target(app) {
                    app.active = Some(index);
                }
            }
            Asked::OpenRecent(path) => app.open_recent(&path),
            Asked::RemoveRecent(path) => app.recent.retain(|r| r.path != path),
            Asked::ClearRecent => {
                app.execute(ui.ctx(), "file.clear_recent");
            }
            #[cfg(not(target_arch = "wasm32"))]
            Asked::Reveal(path) => crate::menus::tab_context::reveal_on_jobs(app, std::path::PathBuf::from(path)),
            #[cfg(target_arch = "wasm32")]
            Asked::Reveal(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn review_pinned_recommended_tools_appear_once() {
        use egui_kittest::kittest::Queryable;
        let label = catalog::group("edit").map_or("", |g| g.label);
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1500.0, 1200.0)).build_eframe(|cc| {
            crate::PdfCraftApp::install_runtime(&cc.egui_ctx);
            {
                let info = craft::host::AppInfo { id: "pdfcraft", name: "Gradespace PDF", version: "0" };
                let jobs = std::sync::Arc::new(craft::host::ManualJobs::new());
                let host = craft::host::Host::builder(info).jobs(jobs).build();
                let mut app = PdfCraftApp::for_unit_tests_on(std::sync::Arc::new(host));
                app.set_option(&egui::Context::default(), "language", "en").ok();
                app.pinned_tools = vec!["edit".into()];
                app
            }
        });
        h.run_steps(4);
        // The tiles of Home's two tool grids; the All tools panel beside Home lists the tool too.
        let tiles: usize = [tl!("Recommended tools"), tl!("Pinned Tools")]
            .into_iter()
            .filter_map(|grid| h.query_by_role_and_label(egui::accesskit::Role::ListBox, grid))
            .map(|grid| grid.query_all_by_role_and_label(egui::accesskit::Role::ListItem, tl!(label)).count())
            .sum();
        assert_eq!(tiles, 1, "one tile for the tool");
    }
}
