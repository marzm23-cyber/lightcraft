//! The sidebar's Boards section: the library's boards, filed in the same album folders the Albums section shows. A
//! board is kept in `boards.json` with the id of its folder (see `lightcraft_engine::board::Board::parent`), so the
//! catalog is untouched: a folder lists the albums the catalog puts in it and the boards that name it.

use std::collections::HashMap;

use egui::Ui;
use lightcraft_catalog::AlbumId;

use super::albums::{HOVER_OPEN_SECS, pointer_over_row};
use super::rows::{MAX_DEPTH, MenuAt, SideEvent, SideRow, SideSpec, entry, host_menu, rule, set_tree_open, side_list, submenu, tree_open};
use super::{LightcraftApp, json};
use crate::text_field::{Ending, TextField};

/// The Boards list's salt (it keeps this list's folder-hover timers apart from the Albums list's).
pub(crate) const BOARDS_LIST: &str = "boards";

/// A board's row key: `board:<id>`. The key of a folder row of this list is `boardfolder:<id>`.
pub(crate) fn board_key(id: u64) -> String {
    format!("board:{id}")
}

/// The boards in each folder (`None`: the top level) as (id, name, frames, photos). A folder the catalog no longer has
/// (or that is no folder) counts as the top level.
pub(crate) type BoardKids = HashMap<Option<u64>, Vec<(u64, String, usize, usize)>>;

pub(crate) fn boards_by_folder(app: &LightcraftApp) -> BoardKids {
    let mut out: BoardKids = HashMap::new();
    for b in app.session.boards.list() {
        let parent = b.parent.filter(|p| app.session.catalog.album(AlbumId(*p)).is_some_and(|a| a.folder));
        let frames = b.digital.frames.len() + b.print.frames.len();
        let photos = b.digital.photos.len() + b.print.photos.len();
        out.entry(parent).or_default().push((b.id, b.name.clone(), frames, photos));
    }
    for v in out.values_mut() {
        v.sort_by_key(|(_, name, ..)| name.to_lowercase());
    }
    out
}

/// What a row of this list stands for.
enum Meta {
    Folder { open_id: egui::Id, open: bool },
    Board(u64),
}

/// Whether `folder` holds a board, or a folder that does.
fn holds_boards(app: &LightcraftApp, boards: &BoardKids, folder: AlbumId, depth: usize) -> bool {
    if boards.contains_key(&Some(folder.0)) {
        return true;
    }
    if depth > MAX_DEPTH {
        return false;
    }
    app.session.catalog.albums().filter(|a| a.folder && a.parent == Some(folder)).any(|a| holds_boards(app, boards, a.id, depth + 1))
}

fn flatten(
    app: &LightcraftApp,
    ui: &Ui,
    boards: &BoardKids,
    parent: Option<AlbumId>,
    depth: usize,
    rows: &mut Vec<SideRow>,
    meta: &mut HashMap<String, Meta>,
) {
    if depth > MAX_DEPTH {
        return;
    }
    let mut folders: Vec<_> = app.session.catalog.albums().filter(|a| a.folder && a.parent == parent && holds_boards(app, boards, a.id, 0)).collect();
    folders.sort_by_key(|a| a.name.to_lowercase());
    for a in folders {
        let open_id = egui::Id::unique(("board-folder-open", a.id.0));
        let is_open = tree_open(ui, open_id, true, None);
        let key = format!("boardfolder:{}", a.id.0);
        rows.push(SideRow::new(key.clone(), "folder", a.name.clone()).depth(depth).group(is_open, format!("boardFolderToggle:{}", a.id.0)));
        meta.insert(key, Meta::Folder { open_id, open: is_open });
        if is_open {
            flatten(app, ui, boards, Some(a.id), depth + 1, rows, meta);
        }
    }
    for (id, name, frames, photos) in boards.get(&parent.map(|p| p.0)).into_iter().flatten() {
        let key = board_key(*id);
        let detail = crate::i18n::tr_format!("{frames} frames · {photos} photos", frames = frames, photos = photos);
        rows.push(SideRow::new(key.clone(), "image", name.clone()).depth(depth).tip(detail));
        meta.insert(key, Meta::Board(*id));
    }
}

/// Opens a board in the Board view.
pub(crate) fn open_board(app: &mut LightcraftApp, id: u64) {
    let _ = app.run("board.open", json!({"board": id}));
    let _ = app.run("view.board", json!({}));
}

/// The section's body: a rename field when one is being edited, and the folders and boards.
pub(super) fn board_rows(app: &mut LightcraftApp, ui: &mut Ui) {
    rename_field(app, ui);
    let boards = boards_by_folder(app);
    let mut rows = Vec::new();
    let mut meta = HashMap::new();
    flatten(app, ui, &boards, None, 0, &mut rows, &mut meta);
    let open = (app.ui.view == crate::state::ViewMode::Board).then(|| app.session.boards.current_id()).flatten().map(board_key);
    let spec = SideSpec::new(BOARDS_LIST, crate::i18n::tr("Boards"), false).selected(open.as_deref()).album_drag();
    let out = side_list(ui, spec, rows);
    // a board dragged over a folder row goes inside it
    for row in &out.shown {
        let Some(Meta::Folder { open_id, open }) = meta.get(&row.key) else { continue };
        let Some(folder) =
            row.key.strip_prefix("boardfolder:").and_then(|n| n.parse::<u64>().ok()).and_then(|n| app.session.catalog.album(AlbumId(n))).cloned()
        else {
            continue;
        };
        let mut now_open = *open;
        if board_drag_over(app, ui, row.rect, &folder, Some(&mut now_open), BOARDS_LIST) && now_open != *open {
            set_tree_open(ui, *open_id, true);
        }
    }
    let mut request = None;
    for event in &out.events {
        match event {
            SideEvent::Open { key, open } => {
                if let Some(Meta::Folder { open_id, .. }) = meta.get(key) {
                    set_tree_open(ui, *open_id, *open);
                }
            }
            SideEvent::Activate(key) => match meta.get(key) {
                Some(Meta::Board(id)) => open_board(app, *id),
                Some(Meta::Folder { open_id, open, .. }) => set_tree_open(ui, *open_id, !open),
                None => {}
            },
            SideEvent::Menu { key, at } => {
                if meta.contains_key(key) {
                    request = Some((key.clone(), MenuAt::Point(*at)));
                }
            }
        }
    }
    host_menu(ui, "boards", crate::i18n::tr("Board"), out.response.as_ref(), request, |ui, key| {
        if let Some(Meta::Board(id)) = meta.get(key) {
            board_menu(app, ui, *id);
        }
    });
}

/// A board's context menu: open, rename, file in a folder, delete.
pub(crate) fn board_menu(app: &mut LightcraftApp, ui: &mut Ui, id: u64) {
    if entry("board", crate::i18n::tr("Open Board")).show(ui) {
        open_board(app, id);
    }
    if entry("board", crate::i18n::tr("Rename…")).show(ui) {
        app.ui.board.renaming = app.session.boards.get(id).map(|b| (id, b.name.clone()));
        crate::text_field::focus(ui.ctx(), "field:boardName");
    }
    let here = app.session.boards.get(id).and_then(|b| b.parent);
    let folders: Vec<(u64, String)> = app.session.catalog.albums().filter(|a| a.folder).map(|a| (a.id.0, a.name.clone())).collect();
    submenu(ui, crate::i18n::tr("Move to Folder"), Some("button:boardMove"), true, |ui, _| {
        if entry("board", crate::i18n::tr("No Folder")).enabled(here.is_some()).show(ui) {
            let _ = app.run("board.move", json!({"board": id, "folder": null}));
        }
        if !folders.is_empty() {
            rule(ui);
        }
        for (fid, name) in &folders {
            if entry("board", name).enabled(here != Some(*fid)).show(ui) {
                let _ = app.run("board.move", json!({"board": id, "folder": fid}));
            }
        }
    });
    rule(ui);
    if entry("board", crate::i18n::tr("Delete"))
        .tip(crate::i18n::tr("The photos stay in the library. You can undo this from the Board view."))
        .show(ui)
    {
        let _ = app.run("board.delete", json!({"board": id}));
    }
}

fn rename_field(app: &mut LightcraftApp, ui: &mut Ui) {
    let Some((id, mut text)) = app.ui.board.renaming.take() else { return };
    let shown =
        TextField::singleline("field:boardName", &mut text).label(crate::i18n::tr("Board name")).width(f32::INFINITY).select_on_focus(true).show(ui);
    match shown.ending {
        Some(Ending::Return | Ending::Away) => {
            if !text.trim().is_empty()
                && let Err(e) = app.run("board.rename", json!({"board": id, "name": text}))
            {
                app.toast_error(ui.ctx(), e);
            }
        }
        Some(Ending::Escape) => {}
        None => app.ui.board.renaming = Some((id, text)),
    }
}

/// Whether the board `board` may be filed in `target` (`None`: the top level): somewhere other than where it shows now.
pub(crate) fn can_file_board(app: &LightcraftApp, board: u64, target: Option<AlbumId>) -> bool {
    let Some(b) = app.session.boards.get(board) else { return false };
    // (a folder the catalog no longer has counts as the top level, as in the list)
    let here = b.parent.filter(|p| app.session.catalog.album(AlbumId(*p)).is_some_and(|a| a.folder));
    match target {
        None => here.is_some(),
        Some(t) => app.session.catalog.album(t).is_some_and(|a| a.folder) && here != Some(t.0),
    }
}

/// Files the dragged board in a folder (`board.move`, one undo step; `None`: the top level) and ends the drag. The
/// folder opens, in this list and in Albums, so the board shows in its new place.
pub(crate) fn drop_board(app: &mut LightcraftApp, ui: &Ui, board: u64, folder: Option<AlbumId>) {
    super::albums::forget_hover(app, ui.ctx());
    match app.run("board.move", json!({"board": board, "folder": folder.map(|f| f.0)})) {
        Ok(_) => {
            if let Some(f) = folder {
                set_tree_open(ui, egui::Id::unique(("board-folder-open", f.0)), true);
                set_tree_open(ui, egui::Id::unique(("folder-open", f.0)), true);
            }
            ui.ctx().request_repaint();
        }
        Err(e) => app.toast_error(ui.ctx(), e),
    }
    app.ui.dragging_board = None;
}

/// While a board is dragged: a folder row under the pointer is outlined, a release there files the board in it, and a
/// closed folder opens after the pointer rests on it. Returns whether it opened. `salt`: which list the row is in.
pub(super) fn board_drag_over(
    app: &mut LightcraftApp,
    ui: &mut Ui,
    rect: egui::Rect,
    folder: &lightcraft_catalog::Album,
    open: Option<&mut bool>,
    salt: &str,
) -> bool {
    let Some(board) = app.ui.dragging_board else { return false };
    let hover_id = egui::Id::unique(("album-hover", salt, folder.id.0));
    let over = ui.input(|i| i.pointer.latest_pos()).is_some() && pointer_over_row(ui, rect);
    if !over || !can_file_board(app, board, Some(folder.id)) {
        if ui.data(|d| d.get_temp::<f64>(hover_id)).is_some() {
            ui.data_mut(|d| d.remove_temp::<f64>(hover_id));
        }
        return false;
    }
    let mut opened = false;
    if let Some(open) = open
        && !*open
    {
        let now = ui.input(|i| i.time);
        let since = ui.data_mut(|d| *d.get_temp_mut_or_insert_with(hover_id, || now));
        if now - since >= HOVER_OPEN_SECS {
            *open = true;
            opened = true;
        } else {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
    let t = crate::theme::Tokens::get(ui.ctx());
    ui.painter().rect_stroke(rect.shrink2(egui::vec2(8.0, 1.0)), 4.0, egui::Stroke::new(1.5, t.accent), egui::StrokeKind::Inside);
    if ui.input(|i| i.pointer.primary_released()) {
        drop_board(app, ui, board, Some(folder.id));
    }
    opened
}
