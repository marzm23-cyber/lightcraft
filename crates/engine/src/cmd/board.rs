//! `board.*`: the Board view as commands (milestone B1). See [`crate::board`] for what a board is.
//!
//! The boards live in [`Session::boards`] and are saved to `boards.json` after every change, so the app, CLI, control
//! channel and MCP all see the same boards. Nothing here touches the catalog, so none of it is journaled; `board.undo`
//! and `board.redo` go back and forward over the board changes. Lengths are board units (pixels on a digital track,
//! hundredths of an inch on a print track); `board.frame.add` takes the size of a free-size frame in the track's own
//! unit (pixels or inches). Frames are named by `frame`, placed photos by `item`, boards by `board` (default: the one
//! that is open); `ids` are catalog photos.
//!
//! * `board.list`, `board.get {board?}`, `board.new {name?, track?}`, `board.open {board}`, `board.rename {board?, name}`,
//!   `board.delete {board?}`, `board.track {track}`
//! * `board.frame.add|move|set|delete|duplicate`
//! * `board.photo.add|move|resize|crop|resetCrop|stack|delete|duplicate`
//! * `board.slots`, `board.photo.fill` (slots: named places on a frame a photo is sized to; B2)
//! * `board.undo`, `board.redo`
use serde_json::{Value, json};

use super::{CommandSpec, always, bad, cmd};
use crate::board::slots::{self, slot_near};
use crate::board::{Anchor, Board, Landing, Order, Preset, Track};
use crate::{Result, Session};

fn state(s: &Session, id: u64, extra: Value) -> Result<Value> {
    let board = s.boards.get(id).ok_or_else(|| bad("board.get", format!("no board {id}")))?;
    let mut out = json!({
        "board": board,
        "current": s.boards.current_id(),
        "canUndo": s.boards.can_undo(),
        "canRedo": s.boards.can_redo(),
        "presets": Preset::for_track(board.track).into_iter().map(|p| json!({"id": p.id(), "label": p.label(), "freeSize": p.has_free_size()})).collect::<Vec<_>>(),
        "unit": board.track.unit_name(),
        "unitsPerUnit": board.track.units(),
    });
    if let (Some(o), Some(e)) = (out.as_object_mut(), extra.as_object()) {
        o.extend(e.clone());
    }
    Ok(out)
}

/// The board a call names (`board`), else the one that is open.
fn board_id(s: &Session, p: &Value, cmd: &str) -> Result<u64> {
    match p.get("board") {
        None | Some(Value::Null) => s.boards.current_id().ok_or_else(|| bad(cmd, "no board is open (board.new or board.open)")),
        Some(v) => {
            let id = v.as_u64().ok_or_else(|| bad(cmd, "`board` must be a board id"))?;
            s.boards.get(id).map(|b| b.id).ok_or_else(|| bad(cmd, format!("no board {id} (board.list)")))
        }
    }
}

fn track_of(s: &Session, id: u64) -> Track {
    s.boards.get(id).map(|b| b.track).unwrap_or_default()
}

fn uint(p: &Value, key: &str, cmd: &str) -> Result<u32> {
    p.get(key)
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
        .ok_or_else(|| bad(cmd, format!("missing or invalid `{key}` (a whole number)")))
}

fn num(p: &Value, key: &str, cmd: &str) -> Result<f64> {
    p.get(key).and_then(Value::as_f64).filter(|v| v.is_finite()).ok_or_else(|| bad(cmd, format!("missing or invalid `{key}` (a number)")))
}

fn opt_num(p: &Value, key: &str, cmd: &str) -> Result<Option<f64>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(_) => num(p, key, cmd).map(Some),
    }
}

fn opt_str<'a>(p: &'a Value, key: &str, cmd: &str) -> Result<Option<&'a str>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_str().map(Some).ok_or_else(|| bad(cmd, format!("`{key}` must be text"))),
    }
}

fn flag(p: &Value, key: &str, default: bool, cmd: &str) -> Result<bool> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v.as_bool().ok_or_else(|| bad(cmd, format!("`{key}` must be true or false"))),
    }
}

/// Writes `boards.json` after a change; the change stays in memory when the write fails (and is written by the next one).
fn saved(s: &mut Session) -> Result<()> {
    s.save_boards()
}

fn list(s: &mut Session, _: &Value) -> Result<Value> {
    let boards: Vec<Value> = s
        .boards
        .list()
        .iter()
        .map(|b| {
            let n = |f: fn(&Board) -> usize| f(b);
            json!({
                "id": b.id, "name": b.name, "track": b.track.id(), "folder": b.parent,
                "frames": n(|b| b.digital.frames.len() + b.print.frames.len()),
                "photos": n(|b| b.digital.photos.len() + b.print.photos.len()),
            })
        })
        .collect();
    Ok(json!({"boards": boards, "current": s.boards.current_id()}))
}

fn get(s: &mut Session, p: &Value) -> Result<Value> {
    let id = board_id(s, p, "board.get")?;
    state(s, id, json!({}))
}

fn new(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "board.new";
    let track = match opt_str(p, "track", ID)? {
        None => Track::Digital,
        Some(t) => Track::parse(t).ok_or_else(|| bad(ID, "`track` is digital or print"))?,
    };
    let folder = folder_param(s, p, ID)?;
    let id = s.boards.create(opt_str(p, "name", ID)?, track).map_err(|e| bad(ID, e))?;
    if let Some(folder) = folder {
        // filed straight away: the creation is the one undo step, so the filing is not a second one
        s.boards.file_in_place(id, folder);
    }
    saved(s)?;
    state(s, id, json!({}))
}

fn open(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "board.open";
    let id = board_id(s, p, ID)?;
    s.boards.open(id).map_err(|e| bad(ID, e))?;
    saved(s)?;
    state(s, id, json!({}))
}

fn rename(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "board.rename";
    let id = board_id(s, p, ID)?;
    let name = opt_str(p, "name", ID)?.ok_or_else(|| bad(ID, "missing `name`"))?;
    let name = crate::board::clean_name(name).map_err(|e| bad(ID, e))?;
    s.boards
        .edit(id, |b| {
            b.name = name;
            Ok(())
        })
        .map_err(|e| bad(ID, e))?;
    saved(s)?;
    state(s, id, json!({}))
}

/// `folder`: an album folder's id, or null for the top level; `None` when the call does not say. Errors for an id that is
/// no folder.
fn folder_param(s: &Session, p: &Value, cmd: &str) -> Result<Option<Option<u64>>> {
    match p.get("folder") {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(None)),
        Some(v) => {
            let id = v.as_u64().ok_or_else(|| bad(cmd, "`folder` is an album folder's id, or null for the top level"))?;
            match s.catalog.album(lightcraft_catalog::AlbumId(id)) {
                Some(a) if a.folder => Ok(Some(Some(id))),
                _ => Err(bad(cmd, format!("no album folder {id}"))),
            }
        }
    }
}

fn move_to_folder(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "board.move";
    let id = board_id(s, p, ID)?;
    let folder = folder_param(s, p, ID)?.ok_or_else(|| bad(ID, "missing `folder` (an album folder's id, or null for the top level)"))?;
    s.boards
        .edit(id, |b| {
            b.parent = folder;
            Ok(())
        })
        .map_err(|e| bad(ID, e))?;
    saved(s)?;
    state(s, id, json!({}))
}

fn delete(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "board.delete";
    let id = board_id(s, p, ID)?;
    s.boards.delete(id).map_err(|e| bad(ID, e))?;
    saved(s)?;
    list(s, &Value::Null)
}

fn set_track(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "board.track";
    let id = board_id(s, p, ID)?;
    let track = Track::parse(opt_str(p, "track", ID)?.ok_or_else(|| bad(ID, "missing `track` (digital or print)"))?)
        .ok_or_else(|| bad(ID, "`track` is digital or print"))?;
    s.boards
        .edit(id, |b| {
            b.track = track;
            Ok(())
        })
        .map_err(|e| bad(ID, e))?;
    saved(s)?;
    state(s, id, json!({}))
}

fn frame_add(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "board.frame.add";
    let id = board_id(s, p, ID)?;
    let track = track_of(s, id);
    let preset = Preset::parse(opt_str(p, "preset", ID)?.ok_or_else(|| bad(ID, "missing `preset`"))?).ok_or_else(|| {
        let all = Preset::for_track(track).iter().map(|p| p.id()).collect::<Vec<_>>().join(", ");
        bad(ID, format!("unknown `preset`, use one of {all}"))
    })?;
    let at = match (opt_num(p, "x", ID)?, opt_num(p, "y", ID)?) {
        (Some(x), Some(y)) => Some((x, y)),
        (None, None) => None,
        _ => return Err(bad(ID, "give both `x` and `y`, or neither")),
    };
    let slides = match p.get("slides") {
        None | Some(Value::Null) => 2,
        Some(_) => uint(p, "slides", ID)?,
    };
    let size = match (opt_num(p, "width", ID)?, opt_num(p, "height", ID)?) {
        (Some(w), Some(h)) => Some((w, h)),
        (None, None) => None,
        _ => return Err(bad(ID, "give both `width` and `height`, or neither")),
    };
    let name = opt_str(p, "name", ID)?;
    let frame = s.boards.edit(id, |b| b.layer_mut(track).add_frame(track, preset, name, at, slides, size)).map_err(|e| bad(ID, e))?;
    saved(s)?;
    state(s, id, json!({"frame": frame}))
}

fn frame_move(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "board.frame.move";
    let id = board_id(s, p, ID)?;
    let track = track_of(s, id);
    let (frame, x, y) = (uint(p, "frame", ID)?, num(p, "x", ID)?, num(p, "y", ID)?);
    let with = flag(p, "withPhotos", true, ID)?;
    s.boards.edit(id, |b| b.layer_mut(track).move_frame(frame, x, y, with)).map_err(|e| bad(ID, e))?;
    saved(s)?;
    state(s, id, json!({}))
}

fn frame_set(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "board.frame.set";
    let id = board_id(s, p, ID)?;
    let track = track_of(s, id);
    let frame = uint(p, "frame", ID)?;
    let name = opt_str(p, "name", ID)?;
    let slides = match p.get("slides") {
        None | Some(Value::Null) => None,
        Some(_) => Some(uint(p, "slides", ID)?),
    };
    let size = match (opt_num(p, "width", ID)?, opt_num(p, "height", ID)?) {
        (Some(w), Some(h)) => Some((w, h)),
        (None, None) => None,
        _ => return Err(bad(ID, "give both `width` and `height`, or neither")),
    };
    let margin = margin_param(p).map_err(|e| bad(ID, e))?;
    let gutter = opt_num(p, "gutter", ID)?;
    s.boards
        .edit(id, |b| {
            let l = b.layer_mut(track);
            l.set_frame(track, frame, name, slides, size)?;
            if let Some(m) = margin {
                // a number sets every side; an object sets the sides it names and keeps the others
                let now = l.frame(frame).map_or([0.0; 4], |f| f.margin.map(|v| v / track.units()));
                l.set_margin(track, frame, [m[0].unwrap_or(now[0]), m[1].unwrap_or(now[1]), m[2].unwrap_or(now[2]), m[3].unwrap_or(now[3])])?;
            }
            if let Some(g) = gutter {
                l.set_gutter(track, frame, g)?;
            }
            Ok(())
        })
        .map_err(|e| bad(ID, e))?;
    saved(s)?;
    state(s, id, json!({}))
}

/// `margin`: a number (every side) or `{top?, right?, bottom?, left?}`; inches. Sides in the order top, right, bottom, left.
fn margin_param(p: &Value) -> std::result::Result<Option<[Option<f64>; 4]>, String> {
    let side = |v: &Value, what: &str| {
        v.as_f64().filter(|n| n.is_finite() && *n >= 0.0).ok_or_else(|| format!("`margin` {what} must be a number of inches, 0 or more"))
    };
    match p.get("margin") {
        None | Some(Value::Null) => Ok(None),
        Some(v @ Value::Number(_)) => {
            let n = side(v, "")?;
            Ok(Some([Some(n); 4]))
        }
        Some(Value::Object(o)) => {
            let mut out = [None; 4];
            for (i, key) in ["top", "right", "bottom", "left"].into_iter().enumerate() {
                if let Some(v) = o.get(key) {
                    out[i] = Some(side(v, key)?);
                }
            }
            Ok(Some(out))
        }
        Some(_) => Err("`margin` is a number or {top, right, bottom, left} in inches".into()),
    }
}

fn frame_delete(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "board.frame.delete";
    let id = board_id(s, p, ID)?;
    let track = track_of(s, id);
    let frame = uint(p, "frame", ID)?;
    let with = flag(p, "withPhotos", false, ID)?;
    let removed = s.boards.edit(id, |b| b.layer_mut(track).delete_frame(frame, with)).map_err(|e| bad(ID, e))?;
    saved(s)?;
    state(s, id, json!({"photosRemoved": removed}))
}

fn frame_duplicate(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "board.frame.duplicate";
    let id = board_id(s, p, ID)?;
    let track = track_of(s, id);
    let frame = uint(p, "frame", ID)?;
    let (new, photos) = s.boards.edit(id, |b| b.layer_mut(track).duplicate_frame(frame)).map_err(|e| bad(ID, e))?;
    saved(s)?;
    state(s, id, json!({"frame": new, "items": photos}))
}

/// Puts catalog photos on the board: on `frame`, or on the frame under `x, y`, or on open board at `x, y` (default: the
/// first frame's middle, else the origin). Each further photo steps down and right, so a drop of many does not stack.
fn photo_add(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "board.photo.add";
    let id = board_id(s, p, ID)?;
    let track = track_of(s, id);
    let photos = s.targets(p).map_err(|e| bad(ID, e.to_string()))?;
    if photos.is_empty() {
        return Err(bad(ID, "no photos: give `ids` or select some"));
    }
    let named = match p.get("frame") {
        None | Some(Value::Null) => None,
        Some(_) => Some(uint(p, "frame", ID)?),
    };
    let at = match (opt_num(p, "x", ID)?, opt_num(p, "y", ID)?) {
        (Some(x), Some(y)) => Some((x, y)),
        (None, None) => None,
        _ => return Err(bad(ID, "give both `x` and `y`, or neither")),
    };
    let mut landings = Vec::new();
    let mut skipped = 0usize;
    for photo in &photos {
        match s.slide_photo_aspect(*photo) {
            Some(aspect) => landings.push((photo.0, aspect)),
            None => skipped += 1,
        }
    }
    let layer = s.boards.get(id).map(|b| b.layer(track).clone()).unwrap_or_default();
    let (x, y) =
        at.or_else(|| layer.frame(named.unwrap_or(0)).or(layer.frames.first()).map(|f| (f.x + f.w / 2.0, f.y + f.h / 2.0))).unwrap_or((0.0, 0.0));
    let frame = named.or_else(|| at.and_then(|(ax, ay)| layer.frame_at(ax, ay)));
    // `slot` names the slot to fill; `fill: true` fills the one the drop means (the frame's slot nearest x, y)
    let slot = opt_str(p, "slot", ID)?.map(str::to_string);
    let fill = slot.is_some() || flag(p, "fill", false, ID)?;
    if slot.is_some() && frame.is_none() {
        return Err(bad(ID, "`slot` needs a `frame` (or x, y over one)"));
    }
    let (added, filled) = s
        .boards
        .edit(id, |b| {
            let l = b.layer_mut(track);
            let mut added = Vec::new();
            for (n, (photo, aspect)) in landings.iter().enumerate() {
                let step = 40.0 * n as f64;
                added.push(l.add_photo(track, Landing { photo: *photo, aspect: *aspect, x: x + step, y: y + step, frame })?);
            }
            // only the first photo of a drop fills the slot: the rest would swap it out again
            let mut filled = None;
            if let (true, Some(fid), Some(first)) = (fill, frame, added.first().copied()) {
                let name = match &slot {
                    Some(name) => name.clone(),
                    None => {
                        let f = l.frame(fid).ok_or_else(|| format!("no frame {fid} on this track"))?;
                        slot_near(f, x, y).map(|s| s.id).ok_or("that frame has no slots")?
                    }
                };
                filled = Some(l.fill_slot(first, fid, &name, false)?);
            }
            Ok((added, filled))
        })
        .map_err(|e| bad(ID, e))?;
    saved(s)?;
    state(s, id, json!({"items": added, "skipped": skipped, "filled": filled.map(|f| json!({"slot": f.slot, "swapped": f.swapped}))}))
}

/// The slots of a frame, in board units.
fn slots_of(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "board.slots";
    let id = board_id(s, p, ID)?;
    let track = track_of(s, id);
    let frame = uint(p, "frame", ID)?;
    let board = s.boards.get(id).ok_or_else(|| bad(ID, format!("no board {id}")))?;
    let f = board.layer(track).frame(frame).ok_or_else(|| bad(ID, format!("no frame {frame} on this track")))?;
    let all: Vec<Value> =
        slots::slots(f).into_iter().map(|s| json!({"id": s.id, "label": s.label, "x": s.x, "y": s.y, "w": s.w, "h": s.h})).collect();
    Ok(json!({"frame": frame, "slots": all, "unit": track.unit_name(), "unitsPerUnit": track.units()}))
}

/// Sizes a placed photo to a slot of a frame; a photo already there swaps out.
fn photo_fill(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "board.photo.fill";
    let id = board_id(s, p, ID)?;
    let track = track_of(s, id);
    let item = uint(p, "item", ID)?;
    let slot = opt_str(p, "slot", ID)?.ok_or_else(|| bad(ID, "missing `slot` (board.slots lists them)"))?.to_string();
    let named = match p.get("frame") {
        None | Some(Value::Null) => None,
        Some(_) => Some(uint(p, "frame", ID)?),
    };
    let filled = s
        .boards
        .edit(id, |b| {
            let l = b.layer_mut(track);
            let frame = named.or_else(|| l.frame_of(item)).ok_or("the photo is not on a frame: give `frame`")?;
            l.fill_slot(item, frame, &slot, true)
        })
        .map_err(|e| bad(ID, e))?;
    saved(s)?;
    state(s, id, json!({"filled": {"slot": filled.slot, "swapped": filled.swapped}}))
}

fn photo_move(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "board.photo.move";
    let id = board_id(s, p, ID)?;
    let track = track_of(s, id);
    let (item, x, y) = (uint(p, "item", ID)?, num(p, "x", ID)?, num(p, "y", ID)?);
    s.boards.edit(id, |b| b.layer_mut(track).move_photo(item, x, y)).map_err(|e| bad(ID, e))?;
    saved(s)?;
    state(s, id, json!({}))
}

fn photo_resize(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "board.photo.resize";
    let id = board_id(s, p, ID)?;
    let track = track_of(s, id);
    let (item, width) = (uint(p, "item", ID)?, num(p, "width", ID)?);
    let anchor = match opt_str(p, "anchor", ID)? {
        None => Anchor::TopLeft,
        Some(a) => Anchor::parse(a).ok_or_else(|| bad(ID, "`anchor` is tl, tr, bl or br"))?,
    };
    s.boards.edit(id, |b| b.layer_mut(track).resize_photo(item, width, anchor)).map_err(|e| bad(ID, e))?;
    saved(s)?;
    state(s, id, json!({}))
}

fn photo_crop(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "board.photo.crop";
    let id = board_id(s, p, ID)?;
    let track = track_of(s, id);
    let item = uint(p, "item", ID)?;
    let (x, y, w, h) = (num(p, "x", ID)?, num(p, "y", ID)?, num(p, "width", ID)?, num(p, "height", ID)?);
    s.boards.edit(id, |b| b.layer_mut(track).crop_photo(item, x, y, w, h)).map_err(|e| bad(ID, e))?;
    saved(s)?;
    state(s, id, json!({}))
}

fn photo_reset_crop(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "board.photo.resetCrop";
    let id = board_id(s, p, ID)?;
    let track = track_of(s, id);
    let item = uint(p, "item", ID)?;
    s.boards.edit(id, |b| b.layer_mut(track).reset_crop(item)).map_err(|e| bad(ID, e))?;
    saved(s)?;
    state(s, id, json!({}))
}

fn photo_stack(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "board.photo.stack";
    let id = board_id(s, p, ID)?;
    let track = track_of(s, id);
    let item = uint(p, "item", ID)?;
    let order = Order::parse(opt_str(p, "order", ID)?.ok_or_else(|| bad(ID, "missing `order`"))?)
        .ok_or_else(|| bad(ID, "`order` is toFront, toBack, forward or backward"))?;
    s.boards.edit(id, |b| b.layer_mut(track).stack(item, order)).map_err(|e| bad(ID, e))?;
    saved(s)?;
    state(s, id, json!({}))
}

fn photo_delete(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "board.photo.delete";
    let id = board_id(s, p, ID)?;
    let track = track_of(s, id);
    let items: Vec<u32> = match p.get("items") {
        Some(Value::Array(a)) => a
            .iter()
            .map(|v| v.as_u64().and_then(|v| u32::try_from(v).ok()).ok_or_else(|| bad(ID, "`items` must be placed photo ids")))
            .collect::<Result<_>>()?,
        _ => vec![uint(p, "item", ID)?],
    };
    let removed = s.boards.edit(id, |b| Ok(b.layer_mut(track).delete_photos(&items))).map_err(|e| bad(ID, e))?;
    if removed == 0 {
        return Err(bad(ID, "none of those photos is on this track"));
    }
    saved(s)?;
    state(s, id, json!({"removed": removed}))
}

fn photo_duplicate(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "board.photo.duplicate";
    let id = board_id(s, p, ID)?;
    let track = track_of(s, id);
    let item = uint(p, "item", ID)?;
    let new = s.boards.edit(id, |b| b.layer_mut(track).duplicate_photo(item)).map_err(|e| bad(ID, e))?;
    saved(s)?;
    state(s, id, json!({"item": new}))
}

fn undo(s: &mut Session, _: &Value) -> Result<Value> {
    let went = s.boards.undo();
    saved(s)?;
    after_history(s, went)
}

fn redo(s: &mut Session, _: &Value) -> Result<Value> {
    let went = s.boards.redo();
    saved(s)?;
    after_history(s, went)
}

fn after_history(s: &Session, changed: bool) -> Result<Value> {
    let extra = json!({"changed": changed});
    match s.boards.current_id() {
        Some(id) => state(s, id, extra),
        None => Ok(json!({"board": null, "current": null, "canUndo": s.boards.can_undo(), "canRedo": s.boards.can_redo(), "changed": changed})),
    }
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(read "board.list", "Boards", [], None, "{} → {boards: [{id, name, track, frames, photos}], current}", always, list),
        cmd!(read "board.get", "Board", [], None,
            "{board?} → {board: {id, name, track: digital|print, digital|print: {frames: [{id, preset, name, x, y, w, h, slides}], photos: [{id, photo, x, y, w, h, aspect, crop: [l,t,r,b]}] (back to front)}}, current, canUndo, canRedo, presets (of the board's track), unit}; lengths are board units: px on a digital track, 1/100 in on a print track",
            always, get),
        cmd!(query "board.new", "New Board", [], None, "{name?, track?: digital|print, folder?} → board.get; opens it", always, new),
        cmd!(query "board.open", "Open Board", [], None, "{board} → board.get", always, open),
        cmd!(query "board.move", "Move Board to Folder", [], None, "{board?, folder: album folder id | null} — files the board in an album folder (null: the top level) → board.get", always, move_to_folder),
        cmd!(query "board.rename", "Rename Board", [], None, "{board?, name} → board.get", always, rename),
        cmd!(query "board.delete", "Delete Board", [], None, "{board?} → board.list; board.undo brings it back", always, delete),
        cmd!(query "board.track", "Board Track", [], None, "{board?, track: digital|print} — which track the board shows → board.get", always, set_track),
        cmd!(query "board.frame.add", "Add Board Frame", [], None,
            "{board?, preset: igCarousel|igBorderPost|story|web (digital) | printBorder|zineSpread|bookSpread (print) | custom, slides?: 1..20 (igCarousel, default 2), width?, height? (custom and printBorder, in px or inches; both or neither), x?, y? (board units; both or neither: default is right of the frames already there), name?} → board.get + {frame}",
            always, frame_add),
        cmd!(query "board.frame.move", "Move Board Frame", [], None, "{board?, frame, x, y, withPhotos?: true} — photos whose centre is on the frame come along → board.get", always, frame_move),
        cmd!(query "board.frame.set", "Change Board Frame", [], None, "{board?, frame, name?, slides? (carousel), width?, height? (custom, printBorder), margin? (print: inches, a number or {top,right,bottom,left}), gutter? (zine/book spread: inches)} → board.get", always, frame_set),
        cmd!(query "board.frame.delete", "Delete Board Frame", [], None, "{board?, frame, withPhotos?: false} → board.get + {photosRemoved}", always, frame_delete),
        cmd!(query "board.frame.duplicate", "Duplicate Board Frame", [], None, "{board?, frame} — the frame and its photos, to its right → board.get + {frame, items}", always, frame_duplicate),
        cmd!(query "board.photo.add", "Add Photos to Board", [], None,
            "{board?, ids? (default selection), x?, y? (board units, where the drop is: the photo's centre), frame?, fill?: false, slot?} — `fill` (or a named `slot`) fits the first photo into the frame's slot nearest the drop and swaps out any photo there; on `frame`, or on the frame under x,y, or on open board; each photo is aspect-locked at the size it shows (cropped, straightened) → board.get + {items: placed ids, skipped}",
            always, photo_add),
        cmd!(read "board.slots", "Board Frame Slots", [], None, "{board?, frame} → {slots: [{id, label, x, y, w, h}] in board units, unit, unitsPerUnit}", always, slots_of),
        cmd!(query "board.photo.fill", "Fill Board Slot", [], None,
            "{board?, item, slot, frame? (default: the frame the photo is on)} — fits the photo inside the slot, centred; a photo already there swaps places with it → board.get + {filled: {slot, swapped}}",
            always, photo_fill),
        cmd!(query "board.photo.move", "Move Board Photo", [], None, "{board?, item, x, y} — the top left, board units; never refused for what is under it → board.get", always, photo_move),
        cmd!(query "board.photo.resize", "Resize Board Photo", [], None, "{board?, item, width, anchor?: tl|tr|bl|br} — height follows (aspect locked); the anchor corner stays → board.get", always, photo_resize),
        cmd!(query "board.photo.crop", "Crop Board Photo", [], None,
            "{board?, item, x, y, width, height} — the new box: what is inside keeps its scale, the rest is hidden (Shift-resize); a box can grow back to the whole photo, no further → board.get",
            always, photo_crop),
        cmd!(query "board.photo.resetCrop", "Show Whole Board Photo", [], None, "{board?, item} → board.get", always, photo_reset_crop),
        cmd!(query "board.photo.stack", "Arrange Board Photo", [], None, "{board?, item, order: toFront|toBack|forward|backward} → board.get", always, photo_stack),
        cmd!(query "board.photo.delete", "Remove Photos from Board", [], None, "{board?, item | items: [placed ids]} → board.get + {removed}", always, photo_delete),
        cmd!(query "board.photo.duplicate", "Duplicate Board Photo", [], None, "{board?, item} → board.get + {item: the copy}", always, photo_duplicate),
        cmd!(query "board.undo", "Undo Board Change", [], None, "{} — goes back one board change → board.get + {changed}", always, undo),
        cmd!(query "board.redo", "Redo Board Change", [], None, "{} → board.get + {changed}", always, redo),
    ]
}
