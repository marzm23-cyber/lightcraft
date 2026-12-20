//! `board.export`: a board's frames as files (milestone B3). The compositing is [`crate::board_export`].
//!
//! `{board?, folder, frames?: [frame ids] (default every frame of the board's track), preset?, options?, ppi?, mode?,
//! bleed?, trimMarks?, replace?}`. A digital frame is one file (a carousel: one numbered file per slide) through an
//! export preset (the file format, quality, sharpening, border); a print frame is a PDF (`mode`: `spread`, `pages` or
//! `both`) or, with `format: "image"`, one image at `ppi`. The photos are rendered at the size they have on the frame.
use std::path::Path;

use lightcraft_catalog::PhotoId;
use lightcraft_pipeline::{DeepSamples, OutputDepth, OutputSpace};
use serde_json::{Value, json};

use super::{CommandSpec, bad, cmd};
use crate::board::{Frame, Layer, Placed, Track};
use crate::board_export::{self as be, Canvas, IRect, Piece};
use crate::export::{ExportFormat, ExportOptions, encode_with_metadata, export_metadata};
use crate::print::compose::{Image16, rec2020_from_srgb8};
use crate::print::{MAX_JOB_PIXELS, MAX_PAGE_PIXELS, PageRaster, PrintJob};
use crate::{Result, Session};

/// A file waiting to be written.
struct Out {
    path: String,
    bytes: Vec<u8>,
    frame: u32,
    kind: &'static str,
    slide: Option<u32>,
    size: (usize, usize),
}

/// What the call asks for, checked.
struct Plan {
    track: Track,
    board: String,
    folder: String,
    opts: ExportOptions,
    ppi: f64,
    mode: Mode,
    image: bool,
    bleed: f64,
    marks: bool,
    paper: [u8; 3],
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Spread,
    Pages,
    Both,
}

fn clean(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
    let s = s.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
    if s.is_empty() { "board".into() } else { s.chars().take(60).collect() }
}

fn plan(s: &Session, p: &Value, board: &crate::board::Board) -> Result<Plan> {
    const ID: &str = "board.export";
    let known = ["board", "folder", "frames", "preset", "options", "ppi", "mode", "format", "bleed", "trimMarks", "replace", "background"];
    if let Some(k) = p.as_object().and_then(|o| o.keys().find(|k| !known.contains(&k.as_str()))) {
        return Err(bad(ID, format!("unknown parameter `{k}` (one of {})", known.join(", "))));
    }
    let folder = p.get("folder").and_then(Value::as_str).map(str::trim).filter(|f| !f.is_empty()).ok_or_else(|| bad(ID, "missing `folder`"))?;
    let mut recipe = json!({"preset": p.get("preset").and_then(Value::as_str).unwrap_or("JPEG (Large)")});
    if let (Some(r), Some(o)) = (recipe.as_object_mut(), p.get("options").and_then(Value::as_object)) {
        r.extend(o.clone());
    }
    let mut opts = ExportOptions::from_json(&s.export_params(&recipe).map_err(|e| bad(ID, e))?);
    if matches!(opts.format, ExportFormat::Original | ExportFormat::Dng | ExportFormat::RenderedDng | ExportFormat::Psd) {
        return Err(bad(ID, "a board frame is exported as JPEG, PNG, TIFF, WebP, AVIF or JPEG XL: pick a preset with one of those"));
    }
    // the frames are composed in sRGB at their own size
    opts.color_space = OutputSpace::Srgb;
    opts.hdr = false;
    let ppi = p.get("ppi").and_then(Value::as_f64).unwrap_or(300.0);
    if !(crate::print::MIN_PPI as f64..=crate::print::MAX_PPI as f64).contains(&ppi) {
        return Err(bad(ID, "`ppi` is 72 to 720"));
    }
    let bleed = p.get("bleed").and_then(Value::as_f64).unwrap_or(0.0);
    if !(0.0..=be::MAX_BLEED_IN).contains(&bleed) {
        return Err(bad(ID, "`bleed` is 0 to 1 inch"));
    }
    let mode = match p.get("mode").and_then(Value::as_str).unwrap_or("spread") {
        "spread" => Mode::Spread,
        "pages" => Mode::Pages,
        "both" => Mode::Both,
        _ => return Err(bad(ID, "`mode` is spread, pages or both")),
    };
    let image = match p.get("format").and_then(Value::as_str).unwrap_or("pdf") {
        "pdf" => false,
        "image" => true,
        _ => return Err(bad(ID, "`format` is pdf or image (print frames)")),
    };
    let paper = match p.get("background") {
        None | Some(Value::Null) => [255; 3],
        Some(v) => serde_json::from_value(v.clone()).map_err(|_| bad(ID, "`background` is [r, g, b], each 0 to 255"))?,
    };
    let marks = p.get("trimMarks").and_then(Value::as_bool).unwrap_or(false);
    opts.ppi = if board.track == Track::Print { ppi.round() as u16 } else { opts.ppi };
    Ok(Plan { track: board.track, board: board.name.clone(), folder: folder.to_string(), opts, ppi, mode, image, bleed, marks, paper })
}

/// The frames asked for (`frames`, else all of the track), in board order.
fn chosen(layer: &Layer, p: &Value) -> Result<Vec<Frame>> {
    const ID: &str = "board.export";
    let Some(list) = p.get("frames").filter(|v| !v.is_null()) else { return Ok(layer.frames.clone()) };
    let ids: Vec<u32> = list
        .as_array()
        .ok_or_else(|| bad(ID, "`frames` is a list of frame ids"))?
        .iter()
        .map(|v| v.as_u64().and_then(|v| u32::try_from(v).ok()).ok_or_else(|| bad(ID, "`frames` is a list of frame ids")))
        .collect::<Result<_>>()?;
    ids.iter().map(|id| layer.frame(*id).cloned().ok_or_else(|| bad(ID, format!("no frame {id} on this track")))).collect()
}

/// The photos of a frame, back to front, with the part of the canvas each covers.
fn on_frame<'a>(layer: &'a Layer, frame: &Frame, canvas: &Canvas) -> Vec<(&'a Placed, IRect)> {
    layer.photos_on(frame.id).into_iter().filter_map(|id| layer.photo(id)).map(|p| (p, canvas.rect(p.x, p.y, p.w, p.h))).collect()
}

/// A catalog photo rendered whole at about `size`, as 16-bit Rec. 2020 (sharpened for the paper on a print track).
fn render(s: &mut Session, id: PhotoId, size: (usize, usize), print: bool) -> std::result::Result<Image16, String> {
    let job = s.export_job(id, size.0, size.1, OutputSpace::Rec2020, OutputDepth::U16)?;
    let mut deep = job.run().rendered?.deep.ok_or("the render has no 16-bit samples")?;
    if print {
        crate::print_color::PrintColorSettings::default().sharpen_photo(&mut deep);
    }
    let DeepSamples::U16(rgb) = deep.samples else { return Err("the render is not 16-bit".into()) };
    if deep.space != OutputSpace::Rec2020 || rgb.len() != deep.width.saturating_mul(deep.height).saturating_mul(3) {
        return Err("the render is not Rec. 2020 RGB".into());
    }
    Ok(Image16 { w: deep.width, h: deep.height, rgb })
}

/// One composed canvas and the photos on it.
struct Composed {
    page: Image16,
    /// The photos on the canvas and where each is drawn.
    photos: Vec<(PhotoId, IRect)>,
}

fn compose(s: &mut Session, layer: &Layer, frame: &Frame, canvas: &Canvas, plan: &Plan, warnings: &mut Vec<String>) -> Result<Composed> {
    const ID: &str = "board.export";
    let (cw, ch) = canvas.size();
    let px = (cw.max(0) as u64).saturating_mul(ch.max(0) as u64);
    if px == 0 || px > MAX_PAGE_PIXELS {
        return Err(bad(ID, format!("{}: {cw} x {ch} pixels is out of range; lower `ppi`", frame.name)));
    }
    let mut page = be::blank(canvas, rec2020_from_srgb8(plan.paper)).map_err(|e| bad(ID, e))?;
    let mut photos: Vec<(PhotoId, IRect)> = Vec::new();
    for (placed, dest) in on_frame(layer, frame, canvas) {
        let id = PhotoId(placed.photo);
        if s.catalog.photo(id).is_none() {
            warnings.push(format!("{}: photo {} is no longer in the library and was left out", frame.name, placed.photo));
            continue;
        }
        let size = be::whole_size(placed, dest);
        let image = render(s, id, size, plan.track == Track::Print).map_err(|e| bad(ID, format!("{}: photo {}: {e}", frame.name, placed.photo)))?;
        be::draw(&mut page, &Piece { image, dest, crop: placed.crop }, canvas.live()).map_err(|e| bad(ID, e))?;
        photos.push((id, dest));
    }
    if plan.marks && plan.track == Track::Print {
        be::trim_marks(&mut page, canvas, plan.ppi, rec2020_from_srgb8([0; 3]));
    }
    Ok(Composed { page, photos })
}

/// The area of `dest` that lies inside `live`, pixels.
fn visible(dest: IRect, live: IRect) -> i64 {
    let w = (dest.x + dest.w).min(live.x + live.w) - dest.x.max(live.x);
    let h = (dest.y + dest.h).min(live.y + live.h) - dest.y.max(live.y);
    w.max(0) * h.max(0)
}

/// The metadata of what shows in `area` of the canvas: the photo showing most there gives its caption and rights; the
/// keywords of every photo showing there are added. `None` when nothing shows there.
fn area_metadata(s: &Session, photos: &[(PhotoId, IRect)], area: IRect, opts: &ExportOptions) -> Option<lightcraft_meta::Metadata> {
    let mut shown: Vec<(i64, PhotoId)> = photos.iter().map(|(id, dest)| (visible(*dest, area), *id)).filter(|(v, _)| *v > 0).collect();
    shown.sort_by_key(|(v, _)| std::cmp::Reverse(*v));
    shown.dedup_by_key(|(_, id)| *id);
    let mut all = shown.iter().filter_map(|(_, id)| s.catalog.photo(*id).and_then(|p| export_metadata(p, &s.catalog, opts)));
    let mut meta = all.next()?;
    for other in all {
        for k in other.keywords {
            if !meta.keywords.contains(&k) {
                meta.keywords.push(k);
            }
        }
        for k in other.hierarchical_keywords {
            if !meta.hierarchical_keywords.contains(&k) {
                meta.hierarchical_keywords.push(k);
            }
        }
    }
    Some(meta)
}

fn to_rgba(img: &Image16, ppi: f32) -> Result<lightcraft_raster::Rgba8> {
    let page = PageRaster { width: img.w as u32, height: img.h as u32, ppi, rgb: img.rgb.clone() };
    crate::print::output::page_to_srgb8(&page).map_err(|e| bad("board.export", e))
}

fn path_of(plan: &Plan, frame: &Frame, suffix: &str, ext: &str) -> String {
    let name = format!("{}-{}{suffix}.{ext}", clean(&plan.board), clean(&frame.name));
    Path::new(&plan.folder).join(name).to_string_lossy().into_owned()
}

/// A digital frame, or a print frame as an image: one file, or one per carousel slide.
fn image_files(frame: &Frame, c: &Composed, plan: &Plan, metas: &[Option<lightcraft_meta::Metadata>]) -> Result<Vec<Out>> {
    let mut opts = plan.opts.clone();
    if be::has_own_border(frame) {
        opts.border = None;
    }
    opts.track = match plan.track {
        Track::Digital => crate::export::Track::Digital,
        Track::Print => crate::export::Track::Print,
    };
    let slides = if plan.track == Track::Digital && frame.slides > 1 {
        be::slices(&c.page, frame.slides).map_err(|e| bad("board.export", e))?
    } else {
        vec![c.page.clone()]
    };
    let numbered = slides.len() > 1;
    let ext = opts.format.extension();
    let mut out = Vec::new();
    for (i, slide) in slides.iter().enumerate() {
        let rgba = to_rgba(slide, plan.ppi as f32)?;
        let bytes = encode_with_metadata(&rgba, &opts, metas.get(i).and_then(Option::as_ref))
            .map_err(|e| bad("board.export", format!("{}: {e}", frame.name)))?;
        let suffix = if numbered { format!("-{:02}", i + 1) } else { String::new() };
        out.push(Out {
            path: path_of(plan, frame, &suffix, ext),
            bytes,
            frame: frame.id,
            kind: "image",
            slide: numbered.then_some(i as u32 + 1),
            size: (rgba.width, rgba.height),
        });
    }
    Ok(out)
}

fn pdf_out(frame: &Frame, plan: &Plan, suffix: &str, pages: &[Image16]) -> Result<Out> {
    let rasters: Vec<PageRaster> =
        pages.iter().map(|p| PageRaster { width: p.w as u32, height: p.h as u32, ppi: plan.ppi as f32, rgb: p.rgb.clone() }).collect();
    let job = PrintJob { ppi: plan.ppi as f32, ..Default::default() };
    let bytes = crate::print::output::write(&rasters, &job, &format!("{} - {}", plan.board, frame.name)).map_err(|e| bad("board.export", e))?;
    let size = pages.first().map_or((0, 0), |p| (p.w, p.h));
    Ok(Out { path: path_of(plan, frame, suffix, "pdf"), bytes, frame: frame.id, kind: "pdf", slide: None, size })
}

/// A print frame as PDFs.
fn print_files(s: &mut Session, layer: &Layer, frame: &Frame, plan: &Plan, warnings: &mut Vec<String>) -> Result<Vec<Out>> {
    let mut out = Vec::new();
    let wants_spread = plan.mode != Mode::Pages || !be::is_spread(frame);
    if plan.mode == Mode::Pages && !be::is_spread(frame) {
        warnings.push(format!("{}: is not a spread, so it is exported as one page", frame.name));
    }
    if wants_spread {
        let canvas = be::canvas_for(plan.track, (frame.x, frame.y, frame.w, frame.h), plan.ppi, plan.bleed, plan.marks).inside_margins(frame);
        let c = compose(s, layer, frame, &canvas, plan, warnings)?;
        out.push(pdf_out(frame, plan, if be::is_spread(frame) { "-spread" } else { "" }, std::slice::from_ref(&c.page))?);
    }
    if plan.mode != Mode::Spread && be::is_spread(frame) {
        let mut pages = Vec::new();
        for area in be::pages_of(frame) {
            let canvas = be::canvas_for(plan.track, area, plan.ppi, plan.bleed, plan.marks).inside_margins(frame);
            pages.push(compose(s, layer, frame, &canvas, plan, warnings)?.page);
        }
        out.push(pdf_out(frame, plan, "-pages", &pages)?);
    }
    Ok(out)
}

fn files_of(s: &mut Session, layer: &Layer, frame: &Frame, plan: &Plan, warnings: &mut Vec<String>) -> Result<Vec<Out>> {
    if plan.track == Track::Print && !plan.image {
        return print_files(s, layer, frame, plan, warnings);
    }
    let canvas = be::canvas_for(plan.track, (frame.x, frame.y, frame.w, frame.h), plan.ppi, 0.0, false).inside_margins(frame);
    let canvas = if plan.track == Track::Digital { slide_aligned(canvas, frame) } else { canvas };
    let c = compose(s, layer, frame, &canvas, plan, warnings)?;
    // each slide carries the metadata of the photos that show on it
    let slides = if plan.track == Track::Digital { frame.slides.max(1) } else { 1 } as i64;
    let (w, h) = (c.page.w as i64, c.page.h as i64);
    let metas: Vec<_> = (0..slides).map(|i| area_metadata(s, &c.photos, IRect { x: i * (w / slides), y: 0, w: w / slides, h }, &plan.opts)).collect();
    image_files(frame, &c, plan, &metas)
}

/// A carousel canvas is exactly `slides` slides of 1080 pixels, whatever the frame's width says.
fn slide_aligned(mut canvas: Canvas, frame: &Frame) -> Canvas {
    if frame.slides > 1 {
        canvas.area.2 = (frame.w / f64::from(frame.slides)).round().max(1.0) * f64::from(frame.slides);
    }
    canvas
}

fn export(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "board.export";
    let id = match p.get("board") {
        None | Some(Value::Null) => s.boards.current_id().ok_or_else(|| bad(ID, "no board is open (board.new or board.open)"))?,
        Some(v) => v.as_u64().filter(|id| s.boards.get(*id).is_some()).ok_or_else(|| bad(ID, "no such board (board.list)"))?,
    };
    let board = s.boards.get(id).cloned().ok_or_else(|| bad(ID, "no such board"))?;
    let plan = plan(s, p, &board)?;
    let layer = board.layer(plan.track).clone();
    let frames = chosen(&layer, p)?;
    if frames.is_empty() {
        return Err(bad(ID, "this track has no frames to export (board.frame.add)"));
    }
    s.check_write_target(&plan.folder).map_err(|e| bad(ID, e))?;
    let row = s.activity.start("export", "Exporting board frames", crate::activity::Cancel::No);
    let mut warnings = Vec::new();
    let mut outs: Vec<Out> = Vec::new();
    let mut pixels = 0u64;
    for (i, frame) in frames.iter().enumerate() {
        row.progress(i as u64, frames.len() as u64);
        row.detail(&frame.name);
        let made = files_of(s, &layer, frame, &plan, &mut warnings)?;
        pixels = pixels.saturating_add(made.iter().map(|o| (o.size.0 as u64) * (o.size.1 as u64)).sum());
        if pixels > MAX_JOB_PIXELS {
            return Err(bad(ID, "the frames are too large to export in one go; export fewer, or lower `ppi`"));
        }
        outs.extend(made);
    }
    write_all(s, &outs, p.get("replace").and_then(Value::as_bool).unwrap_or(false))?;
    let files: Vec<Value> = outs
        .iter()
        .map(|o| json!({"path": o.path, "frame": o.frame, "kind": o.kind, "slide": o.slide, "width": o.size.0, "height": o.size.1, "bytes": o.bytes.len()}))
        .collect();
    let mut notes =
        vec!["Frames are composed in sRGB at the frame's own size; the preset's size, colour space and HDR settings are not used.".to_string()];
    if plan.track == Track::Print && !plan.image {
        notes.push("PDF page size is the trim size plus bleed and slug; no TrimBox is written.".into());
    }
    Ok(json!({"folder": plan.folder, "files": files, "warnings": warnings, "notes": notes}))
}

/// Writes every file, or none: a name already taken stops the export before anything is written (unless `replace`).
fn write_all(s: &Session, outs: &[Out], replace: bool) -> Result<()> {
    const ID: &str = "board.export";
    for o in outs {
        s.check_write_target(&o.path).map_err(|e| bad(ID, e))?;
        if !replace && Path::new(&o.path).exists() {
            return Err(bad(ID, format!("{} exists; nothing was written (pass replace: true to overwrite)", o.path)));
        }
    }
    for o in outs {
        crate::export::write_file(&o.path, &o.bytes).map_err(|e| bad(ID, e))?;
    }
    Ok(())
}

pub fn specs() -> Vec<CommandSpec> {
    vec![cmd!(query "board.export", "Export Board Frames", [], None,
        "{board?, folder, frames?: [frame ids] (default: all of the board's track), preset? (export preset, default \"JPEG (Large)\"), options? (overrides), ppi? (print, default 300), mode?: spread|pages|both (print PDF), format?: pdf|image (print frames), bleed? (inches, print), trimMarks?, background?: [r,g,b], replace?} → {folder, files: [{path, frame, kind: image|pdf, slide?, width, height, bytes}], warnings, notes}; a carousel is one numbered file per slide, cut from one canvas so a photo across slides has no gap or overlap; the recipe's border is left off a frame that already carries one; caption, keywords and rights go into every file; nothing is written when a file name is taken",
        super::always, export)]
}
