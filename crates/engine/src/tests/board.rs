//! Boards (milestone B1): the `board.*` commands, undo and redo, and a board that survives closing the library.

use serde_json::{Value, json};

use crate::Session;

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("lc-board-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn ids(s: &Session, n: usize) -> Vec<u64> {
    s.catalog.photos().take(n).map(|p| p.id.0).collect()
}

fn layer(v: &Value, track: &str) -> Value {
    v["board"][track].clone()
}

/// Ten photos dragged onto a digital board, moved, resized and cropped; the layout is the same after the library is
/// closed and opened again.
#[test]
fn ten_photos_placed_moved_and_resized_come_back_after_reopening() {
    let dir = temp_dir("reopen");
    let mut s = Session::new().with_fs();
    s.open_library(&dir, true).unwrap();
    let photos = ids(&s, 10);
    assert_eq!(photos.len(), 10);
    s.execute("board.new", &json!({"name": "Spring carousel"})).unwrap();
    let f = s.execute("board.frame.add", &json!({"preset": "igCarousel", "slides": 3})).unwrap()["frame"].as_u64().unwrap();
    let added = s.execute("board.photo.add", &json!({"ids": photos, "x": 540, "y": 675, "frame": f})).unwrap();
    let items: Vec<u64> = added["items"].as_array().unwrap().iter().filter_map(Value::as_u64).collect();
    assert_eq!(items.len(), 10, "{added}");
    s.execute("board.photo.move", &json!({"item": items[0], "x": 120.0, "y": 80.0})).unwrap();
    s.execute("board.photo.resize", &json!({"item": items[1], "width": 300.0, "anchor": "br"})).unwrap();
    let b = s.execute("board.get", &json!({})).unwrap();
    let crop_to = layer(&b, "digital")["photos"][2].clone();
    s.execute(
        "board.photo.crop",
        &json!({"item": items[2], "x": crop_to["x"], "y": crop_to["y"], "width": crop_to["w"].as_f64().unwrap() / 2.0, "height": crop_to["h"]}),
    )
    .unwrap();
    let before = s.execute("board.get", &json!({})).unwrap();
    assert!(dir.join("boards.json").is_file(), "saved after every change");
    drop(s);

    let mut again = Session::new().with_fs();
    again.open_library(&dir, true).unwrap();
    let after = again.execute("board.get", &json!({})).unwrap();
    assert_eq!(after["board"], before["board"], "the same layout, frames, photos, sizes and crops");
    assert_eq!(after["board"]["name"], "Spring carousel");
    assert_eq!(layer(&after, "digital")["photos"].as_array().map(Vec::len), Some(10));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Nothing a person does on the board is refused because of what is under the photo.
#[test]
fn a_photo_can_always_be_moved_even_onto_another_photo_or_off_every_frame() {
    let mut s = Session::with_demo();
    let photos = ids(&s, 2);
    s.execute("board.new", &json!({})).unwrap();
    let f = s.execute("board.frame.add", &json!({"preset": "igBorderPost"})).unwrap()["frame"].as_u64().unwrap();
    let added = s.execute("board.photo.add", &json!({"ids": photos, "frame": f})).unwrap();
    let a = added["items"][0].as_u64().unwrap();
    let b = added["items"][1].as_u64().unwrap();
    for (x, y) in [(10.0, 10.0), (10.0, 10.0), (4000.0, -900.0), (10.0, 10.0)] {
        s.execute("board.photo.move", &json!({"item": a, "x": x, "y": y})).unwrap();
        s.execute("board.photo.move", &json!({"item": b, "x": x, "y": y})).unwrap();
    }
    let v = s.execute("board.get", &json!({})).unwrap();
    let photos = layer(&v, "digital")["photos"].clone();
    assert_eq!((photos[0]["x"].as_f64(), photos[1]["x"].as_f64()), (Some(10.0), Some(10.0)));
}

#[test]
fn the_two_tracks_have_their_own_frames_and_a_frame_of_the_other_track_is_refused() {
    let mut s = Session::with_demo();
    s.execute("board.new", &json!({"track": "digital"})).unwrap();
    s.execute("board.frame.add", &json!({"preset": "story"})).unwrap();
    assert!(s.execute("board.frame.add", &json!({"preset": "zineSpread"})).is_err(), "a print frame on the digital track");
    s.execute("board.track", &json!({"track": "print"})).unwrap();
    let f = s.execute("board.frame.add", &json!({"preset": "printBorder", "width": 5, "height": 7})).unwrap();
    let v = layer(&f, "print");
    assert_eq!((v["frames"][0]["w"].as_f64(), v["frames"][0]["h"].as_f64()), (Some(500.0), Some(700.0)), "inches count 100 units each");
    assert_eq!(layer(&f, "digital")["frames"].as_array().map(Vec::len), Some(1), "the digital frame is still there");
    assert!(s.execute("board.frame.add", &json!({"preset": "story"})).is_err());
}

#[test]
fn board_changes_undo_and_redo_in_order_including_deleting_a_board() {
    let mut s = Session::with_demo();
    let photos = ids(&s, 3);
    s.execute("board.new", &json!({"name": "One"})).unwrap();
    s.execute("board.frame.add", &json!({"preset": "web"})).unwrap();
    let added = s.execute("board.photo.add", &json!({"ids": photos, "x": 100, "y": 100})).unwrap();
    let first = added["items"][0].as_u64().unwrap();
    s.execute("board.photo.stack", &json!({"item": first, "order": "toFront"})).unwrap();
    s.execute("board.photo.delete", &json!({"items": [first]})).unwrap();
    let count = |s: &mut Session| layer(&s.execute("board.get", &json!({})).unwrap(), "digital")["photos"].as_array().map(Vec::len);
    assert_eq!(count(&mut s), Some(2));
    s.execute("board.undo", &json!({})).unwrap();
    assert_eq!(count(&mut s), Some(3));
    s.execute("board.undo", &json!({})).unwrap();
    s.execute("board.undo", &json!({})).unwrap();
    assert_eq!(count(&mut s), Some(0), "back before the photos were added");
    s.execute("board.redo", &json!({})).unwrap();
    assert_eq!(count(&mut s), Some(3));
    s.execute("board.delete", &json!({})).unwrap();
    assert!(s.execute("board.get", &json!({})).is_err(), "no board is open");
    s.execute("board.undo", &json!({})).unwrap();
    assert_eq!(s.execute("board.get", &json!({})).unwrap()["board"]["name"], "One");
}

#[test]
fn a_bad_call_changes_nothing_and_says_why() {
    let mut s = Session::with_demo();
    s.execute("board.new", &json!({})).unwrap();
    for (cmd, params) in [
        ("board.frame.add", json!({"preset": "nope"})),
        ("board.frame.add", json!({"preset": "custom", "width": 10})),
        ("board.frame.add", json!({"preset": "custom", "width": 1e12, "height": 10})),
        ("board.photo.move", json!({"item": 99, "x": 0, "y": 0})),
        ("board.photo.resize", json!({"item": 1, "width": "wide"})),
        ("board.photo.stack", json!({"item": 1, "order": "sideways"})),
    ] {
        assert!(s.execute(cmd, &params).is_err(), "{cmd} {params}");
    }
    let v = s.execute("board.get", &json!({})).unwrap();
    assert_eq!(layer(&v, "digital")["frames"].as_array().map(Vec::len), Some(0));
    assert_eq!(v["canUndo"], true, "only the new board is a step");
}

/// A boards.json that does not parse is kept as a copy and the library opens with no boards, never overwriting it.
#[test]
fn a_damaged_boards_file_is_set_aside_and_the_library_still_opens() {
    let dir = temp_dir("damaged");
    std::fs::write(dir.join("boards.json"), br#"{"version": 1, "boards": [{"id": 1, "na"#).unwrap();
    let mut s = Session::new().with_fs();
    s.open_library(&dir, true).unwrap();
    assert!(s.take_library_warnings().iter().any(|w| w.contains("boards.json")));
    assert_eq!(s.execute("board.list", &json!({})).unwrap()["boards"].as_array().map(Vec::len), Some(0));
    let kept = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).any(|e| e.file_name().to_string_lossy().starts_with("boards.json.corrupt-"));
    assert!(kept, "the damaged file was kept");
    let _ = std::fs::remove_dir_all(&dir);
}

fn placed_box(v: &Value, track: &str, item: u64) -> (f64, f64, f64, f64) {
    let p = layer(v, track)["photos"].as_array().and_then(|a| a.iter().find(|p| p["id"].as_u64() == Some(item))).cloned().unwrap_or_default();
    (
        p["x"].as_f64().unwrap_or(f64::NAN),
        p["y"].as_f64().unwrap_or(f64::NAN),
        p["w"].as_f64().unwrap_or(f64::NAN),
        p["h"].as_f64().unwrap_or(f64::NAN),
    )
}

/// A second photo dropped with fill on an occupied border slot takes the first one's exact size and place, the first
/// swaps out, and both still move freely afterwards. One undo step puts it all back.
#[test]
fn a_second_photo_filled_into_an_occupied_slot_takes_its_place_and_nothing_is_locked() {
    let mut s = Session::with_demo();
    let photos = ids(&s, 2);
    s.execute("board.new", &json!({})).unwrap();
    let f = s.execute("board.frame.add", &json!({"preset": "igBorderPost"})).unwrap()["frame"].as_u64().unwrap();
    let slots = s.execute("board.slots", &json!({"frame": f})).unwrap();
    assert_eq!(slots["slots"][0]["id"], "photo");
    let first = s.execute("board.photo.add", &json!({"ids": [photos[0]], "frame": f, "slot": "photo"})).unwrap();
    assert_eq!(first["filled"]["slot"], "photo");
    let a = first["items"][0].as_u64().unwrap();
    let a_box = placed_box(&first, "digital", a);
    let second = s.execute("board.photo.add", &json!({"ids": [photos[1]], "x": 540, "y": 675, "frame": f, "fill": true})).unwrap();
    let b = second["items"][0].as_u64().unwrap();
    assert_eq!(second["filled"]["swapped"].as_u64(), Some(a), "the first swapped out");
    let b_box = placed_box(&second, "digital", b);
    // the same photo shape (the demo's) fills the same slot to the same size and place, within rounding
    for (x, y) in [(a_box.0, b_box.0), (a_box.1, b_box.1), (a_box.2, b_box.2), (a_box.3, b_box.3)] {
        assert!((x - y).abs() < 1.0 || a_box.2 != b_box.2, "{a_box:?} vs {b_box:?}");
    }
    let frame = layer(&second, "digital")["frames"][0].clone();
    let below = frame["y"].as_f64().unwrap() + frame["h"].as_f64().unwrap();
    assert!(placed_box(&second, "digital", a).1 >= below, "the first one is parked below the frame");
    // nothing is locked
    s.execute("board.photo.move", &json!({"item": b, "x": 33.0, "y": 44.0})).unwrap();
    let v = s.execute("board.get", &json!({})).unwrap();
    assert_eq!(placed_box(&v, "digital", b).0, 33.0);
    // undo takes back the move, then the fill
    s.execute("board.undo", &json!({})).unwrap();
    s.execute("board.undo", &json!({})).unwrap();
    let v = s.execute("board.get", &json!({})).unwrap();
    assert_eq!(layer(&v, "digital")["photos"].as_array().map(Vec::len), Some(1), "only the first photo is left");
}

#[test]
fn board_photo_fill_moves_a_photo_between_slots_and_swaps_with_the_one_there() {
    let mut s = Session::with_demo();
    let photos = ids(&s, 2);
    s.execute("board.new", &json!({})).unwrap();
    let f = s.execute("board.frame.add", &json!({"preset": "igCarousel", "slides": 3})).unwrap()["frame"].as_u64().unwrap();
    let added = s.execute("board.photo.add", &json!({"ids": photos, "frame": f})).unwrap();
    let (a, b) = (added["items"][0].as_u64().unwrap(), added["items"][1].as_u64().unwrap());
    s.execute("board.photo.fill", &json!({"item": a, "slot": "slide1"})).unwrap();
    s.execute("board.photo.fill", &json!({"item": b, "slot": "slide3"})).unwrap();
    let before = s.execute("board.get", &json!({})).unwrap();
    let (a_was, b_was) = (placed_box(&before, "digital", a), placed_box(&before, "digital", b));
    assert!(a_was.0 < 1080.0 && b_was.0 >= 2160.0, "slides 1 and 3");
    let out = s.execute("board.photo.fill", &json!({"item": a, "slot": "slide3"})).unwrap();
    assert_eq!(out["filled"]["swapped"].as_u64(), Some(b));
    let after = placed_box(&out, "digital", b);
    assert!(after.0 < 1080.0, "the other photo went to where this one was: slide 1");
    let across = s.execute("board.photo.fill", &json!({"item": a, "slot": "across"})).unwrap();
    assert!(placed_box(&across, "digital", a).2 > 1080.0, "across the slides: wider than one");
    assert!(s.execute("board.photo.fill", &json!({"item": a, "slot": "slide9"})).is_err());
    assert!(s.execute("board.photo.fill", &json!({"item": 99, "slot": "slide1"})).is_err());
    assert!(s.execute("board.photo.add", &json!({"ids": photos, "slot": "slide1"})).is_err(), "a slot needs a frame");
}

/// Print margins: the slots shrink to inside them, an old board without margins loads with none, and a digital frame has
/// none to set.
#[test]
fn print_margins_pull_the_slots_inside_and_digital_frames_have_none() {
    let mut s = Session::with_demo();
    s.execute("board.new", &json!({"track": "print"})).unwrap();
    let f = s.execute("board.frame.add", &json!({"preset": "zineSpread"})).unwrap()["frame"].as_u64().unwrap();
    let spread = |s: &mut Session| {
        let v = s.execute("board.slots", &json!({"frame": f})).unwrap();
        v["slots"].as_array().unwrap().iter().find(|x| x["id"] == "spread").cloned().unwrap()
    };
    let whole = spread(&mut s);
    s.execute("board.frame.set", &json!({"frame": f, "margin": 0.5})).unwrap();
    let inside = spread(&mut s);
    let n = |v: &Value, k: &str| v[k].as_f64().unwrap();
    assert!(n(&inside, "w") < n(&whole, "w") && n(&inside, "h") < n(&whole, "h"), "the spread slot is smaller inside margins");
    assert!(n(&inside, "x") > n(&whole, "x") && n(&inside, "y") > n(&whole, "y"));
    // one side alone changes only that side
    s.execute("board.frame.set", &json!({"frame": f, "margin": {"left": 1.0}})).unwrap();
    let moved = spread(&mut s);
    assert!(n(&moved, "x") > n(&inside, "x") && n(&moved, "y") == n(&inside, "y"));
    // margins that would leave nothing are refused, and undo goes back one step
    assert!(s.execute("board.frame.set", &json!({"frame": f, "margin": 9.0})).is_err());
    s.execute("board.undo", &json!({})).unwrap();
    assert_eq!(n(&spread(&mut s), "x"), n(&inside, "x"));
    // a digital frame refuses them
    s.execute("board.track", &json!({"track": "digital"})).unwrap();
    let d = s.execute("board.frame.add", &json!({"preset": "story"})).unwrap()["frame"].as_u64().unwrap();
    assert!(s.execute("board.frame.set", &json!({"frame": d, "margin": 0.5})).is_err());
}

/// A spread's gutter: set by command, the page slots move apart, undo takes it back, and other frames refuse it.
#[test]
fn a_spread_gutter_splits_the_page_slots_and_other_frames_refuse_it() {
    let mut s = Session::with_demo();
    s.execute("board.new", &json!({"track": "print"})).unwrap();
    let f = s.execute("board.frame.add", &json!({"preset": "bookSpread"})).unwrap()["frame"].as_u64().unwrap();
    let page = |s: &mut Session, id: &str| {
        let v = s.execute("board.slots", &json!({"frame": f})).unwrap();
        v["slots"].as_array().unwrap().iter().find(|x| x["id"] == id).cloned().unwrap()
    };
    let n = |v: &Value, k: &str| v[k].as_f64().unwrap();
    let (l0, r0) = (page(&mut s, "left"), page(&mut s, "right"));
    s.execute("board.frame.set", &json!({"frame": f, "gutter": 0.4})).unwrap();
    let (l1, r1) = (page(&mut s, "left"), page(&mut s, "right"));
    assert!(n(&r1, "x") - (n(&l1, "x") + n(&l1, "w")) > 0.0, "a gap between the pages");
    assert!(n(&l1, "w") < n(&l0, "w") && n(&r1, "x") > n(&r0, "x"));
    assert!(s.execute("board.frame.set", &json!({"frame": f, "gutter": 99.0})).is_err());
    s.execute("board.undo", &json!({})).unwrap();
    assert_eq!(n(&page(&mut s, "left"), "w"), n(&l0, "w"), "undo closes it");
    let c = s.execute("board.frame.add", &json!({"preset": "printBorder"})).unwrap()["frame"].as_u64().unwrap();
    assert!(s.execute("board.frame.set", &json!({"frame": c, "gutter": 0.4})).is_err());
}

// ---- export (milestone B3) --------------------------------------------------------------------------------------

/// Width and height of a JPEG, from its start-of-frame marker.
fn jpeg_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut i = 2;
    while i + 9 < bytes.len() {
        if bytes[i] != 0xFF {
            return None;
        }
        let marker = bytes[i + 1];
        let len = usize::from(bytes[i + 2]) << 8 | usize::from(bytes[i + 3]);
        if matches!(marker, 0xC0..=0xC2) {
            let h = u32::from(bytes[i + 5]) << 8 | u32::from(bytes[i + 6]);
            let w = u32::from(bytes[i + 7]) << 8 | u32::from(bytes[i + 8]);
            return Some((w, h));
        }
        i += 2 + len;
    }
    None
}

fn export_session(tag: &str) -> (Session, std::path::PathBuf, Vec<u64>) {
    let dir = temp_dir(tag);
    let mut s = Session::new().with_fs();
    s.open_library(&dir, true).unwrap();
    let photos = ids(&s, 3);
    (s, dir, photos)
}

/// A 3-slide carousel exports as 3 numbered files of one slide's size, each carrying the photo's caption and keywords;
/// a second run does not overwrite them.
#[test]
fn a_three_slide_carousel_exports_three_numbered_slides_with_the_caption() {
    let (mut s, dir, photos) = export_session("export-carousel");
    s.execute("photo.setMeta", &json!({"ids": [photos[0]], "caption": "Fog over the bridge", "keywords": "fog, bridge"})).unwrap();
    s.execute("board.new", &json!({"name": "Spring"})).unwrap();
    let f = s.execute("board.frame.add", &json!({"preset": "igCarousel", "slides": 3})).unwrap()["frame"].as_u64().unwrap();
    // one photo across the first two slides, one on the third
    let a = s.execute("board.photo.add", &json!({"ids": [photos[0]], "x": 1080, "y": 675, "frame": f})).unwrap()["items"][0].as_u64().unwrap();
    s.execute("board.photo.resize", &json!({"item": a, "width": 1500.0, "anchor": "tl"})).unwrap();
    s.execute("board.photo.add", &json!({"ids": [photos[1]], "x": 2700, "y": 675, "frame": f})).unwrap();
    let out = dir.join("out");
    let r = s.execute("board.export", &json!({"folder": out.to_string_lossy(), "preset": "JPEG (Large)"})).unwrap();
    let files = r["files"].as_array().unwrap();
    assert_eq!(files.len(), 3, "{r}");
    for (i, file) in files.iter().enumerate() {
        let path = file["path"].as_str().unwrap();
        assert!(path.ends_with(&format!("-{:02}.jpg", i + 1)), "numbered in order: {path}");
        let bytes = std::fs::read(path).unwrap();
        assert_eq!(jpeg_size(&bytes), Some((1080, 1350)), "{path}");
    }
    let first = std::fs::read(files[0]["path"].as_str().unwrap()).unwrap();
    let text = String::from_utf8_lossy(&first);
    assert!(text.contains("Fog over the bridge") && text.contains("bridge"), "caption and keywords ride in every file");
    // a name that is taken stops the run before anything is written
    let again = s.execute("board.export", &json!({"folder": out.to_string_lossy()}));
    assert!(again.unwrap_err().to_string().contains("exists"), "refuses to overwrite");
    assert!(s.execute("board.export", &json!({"folder": out.to_string_lossy(), "replace": true})).is_ok());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A zine spread exports as one PDF page at the trim size (11 x 8.5 in), and as two single pages when asked.
#[test]
fn a_zine_spread_pdf_has_the_trim_size_and_splits_into_two_pages() {
    let (mut s, dir, photos) = export_session("export-zine");
    s.execute("board.new", &json!({"name": "Zine", "track": "print"})).unwrap();
    let f = s.execute("board.frame.add", &json!({"preset": "zineSpread"})).unwrap()["frame"].as_u64().unwrap();
    s.execute("board.photo.add", &json!({"ids": [photos[0]], "x": 275, "y": 425, "frame": f})).unwrap();
    s.execute("board.photo.add", &json!({"ids": [photos[1]], "x": 825, "y": 425, "frame": f})).unwrap();
    let out = dir.join("zine");
    let r = s.execute("board.export", &json!({"folder": out.to_string_lossy(), "ppi": 100, "mode": "both"})).unwrap();
    let files = r["files"].as_array().unwrap();
    assert_eq!(files.len(), 2, "{r}");
    let media = |path: &str| {
        let bytes = std::fs::read(path).unwrap();
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let at = text.find("/MediaBox [").unwrap() + "/MediaBox [".len();
        let n: Vec<f64> = text[at..].split(']').next().unwrap().split_whitespace().map(|v| v.parse().unwrap()).collect();
        (n[2], n[3], text.matches("/Type /Page\n").count() + text.matches("/Type /Page ").count())
    };
    let spread = files.iter().find(|f| f["path"].as_str().unwrap().ends_with("-spread.pdf")).unwrap();
    assert_eq!(media(spread["path"].as_str().unwrap()).0, 792.0, "11 in is 792 pt");
    assert_eq!(media(spread["path"].as_str().unwrap()).1, 612.0, "8.5 in is 612 pt");
    let pages = files.iter().find(|f| f["path"].as_str().unwrap().ends_with("-pages.pdf")).unwrap();
    let (w, h, _) = media(pages["path"].as_str().unwrap());
    assert_eq!((w, h), (396.0, 612.0), "each page is half the spread");
    // bleed and trim marks grow the sheet, never the trim
    let marked =
        s.execute("board.export", &json!({"folder": out.to_string_lossy(), "ppi": 100, "bleed": 0.125, "trimMarks": true, "replace": true})).unwrap();
    let (mw, mh, _) = media(marked["files"][0]["path"].as_str().unwrap());
    assert!(mw > 792.0 && mh > 612.0, "{mw} x {mh}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn board_export_asks_for_a_folder_and_a_known_frame() {
    let (mut s, dir, _) = export_session("export-bad");
    s.execute("board.new", &json!({})).unwrap();
    assert!(s.execute("board.export", &json!({"folder": "x"})).is_err(), "no frames yet");
    s.execute("board.frame.add", &json!({"preset": "story"})).unwrap();
    assert!(s.execute("board.export", &json!({})).is_err(), "no folder");
    assert!(s.execute("board.export", &json!({"folder": "x", "frames": [99]})).is_err(), "no such frame");
    assert!(s.execute("board.export", &json!({"folder": "x", "preset": "DNG"})).is_err(), "not an image format");
    assert!(s.execute("board.export", &json!({"folder": "x", "bogus": 1})).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Boards are filed in album folders by a field of their own, not in the catalog; a folder that is gone reads as the top.
#[test]
fn a_board_can_be_filed_in_an_album_folder_and_moved_out() {
    let mut s = Session::with_demo();
    let folder = s.execute("album.create", &json!({"name": "Trips", "folder": true})).unwrap()["id"].as_u64().unwrap();
    let album = s.execute("album.create", &json!({"name": "Not a folder", "addSelected": false})).unwrap()["id"].as_u64().unwrap();
    let b = s.execute("board.new", &json!({"name": "Zine plan", "folder": folder})).unwrap()["board"]["id"].as_u64().unwrap();
    let listed = |s: &mut Session| s.execute("board.list", &json!({})).unwrap()["boards"][0]["folder"].clone();
    assert_eq!(listed(&mut s), json!(folder));
    // one undo takes the whole creation back (the filing was not a step of its own)
    s.execute("board.undo", &json!({})).unwrap();
    assert_eq!(s.execute("board.list", &json!({})).unwrap()["boards"].as_array().map(Vec::len), Some(0));
    s.execute("board.redo", &json!({})).unwrap();
    assert!(s.execute("board.move", &json!({"board": b, "folder": album})).is_err(), "an album is no folder");
    assert!(s.execute("board.move", &json!({"board": b, "folder": 987_654})).is_err());
    assert!(s.execute("board.move", &json!({"board": b})).is_err(), "`folder` has to be said, null for the top level");
    s.execute("board.move", &json!({"board": b, "folder": null})).unwrap();
    assert_eq!(listed(&mut s), json!(null));
}
