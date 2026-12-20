//! Board export (milestone B3): a board's frames as files. The pure part: composing a frame's photos onto a canvas,
//! cutting a carousel into slides, trim marks and bleed. The session part (rendering the photos, writing files) is
//! `board.export` in [`crate::cmd::board_export`].
//!
//! A frame is composed once, as one canvas, and a carousel is then cut from that canvas, so a photo across two slides
//! is split at the seam with no gap and no overlap by construction: the last column of one slide and the first column
//! of the next are neighbours in the same picture.
use crate::board::{Frame, Placed, Preset, Track};
use crate::print::compose::Image16;

/// Slide width of a carousel, pixels (the frame is `slides` of these).
pub const SLIDE_W: f64 = 1080.0;
/// Printers' slug beyond the bleed that trim marks sit in, inches.
pub const SLUG_IN: f64 = 0.25;
/// Gap between the bleed edge and the start of a trim mark, inches.
pub const MARK_GAP_IN: f64 = 0.03;
/// Longest bleed allowed, inches.
pub const MAX_BLEED_IN: f64 = 1.0;

/// A rectangle of whole pixels, `x` and `y` possibly negative (a photo may hang over the canvas).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IRect {
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
}

/// What is composed: a rectangle of the board (board units), how many pixels a unit is, and how much bleed and slug
/// surround it. The canvas is the rectangle plus `margin` pixels on every side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Canvas {
    /// The trim rectangle in board units: left, top, width, height.
    pub area: (f64, f64, f64, f64),
    /// Pixels per board unit.
    pub scale: f64,
    /// Bleed in pixels (photos are drawn out to here).
    pub bleed: i64,
    /// Extra pixels beyond the bleed that stay paper-coloured (room for trim marks).
    pub slug: i64,
    /// Pixels kept clear inside the trim on each side (top, right, bottom, left): the frame's print margins. Photos are
    /// cut off there, so the margin stays paper-coloured. A side with no margin still bleeds.
    pub inset: [i64; 4],
}

impl Canvas {
    /// The trim rectangle's size in pixels.
    pub fn trim_px(&self) -> (i64, i64) {
        (round_px(self.area.2 * self.scale), round_px(self.area.3 * self.scale))
    }

    fn margin(&self) -> i64 {
        self.bleed + self.slug
    }

    /// The whole canvas in pixels.
    pub fn size(&self) -> (i64, i64) {
        let (w, h) = self.trim_px();
        (w + 2 * self.margin(), h + 2 * self.margin())
    }

    /// Where a board rectangle falls on the canvas. The two edges are rounded separately, so neighbours never leave a
    /// gap or overlap by rounding.
    pub fn rect(&self, x: f64, y: f64, w: f64, h: f64) -> IRect {
        let m = self.margin();
        let edge = |v: f64, origin: f64| round_px((v - origin) * self.scale) + m;
        let (x0, y0) = (edge(x, self.area.0), edge(y, self.area.1));
        IRect { x: x0, y: y0, w: edge(x + w, self.area.0) - x0, h: edge(y + h, self.area.1) - y0 }
    }

    /// The part of the canvas photos may cover: the trim and its bleed, less the print margins.
    pub fn live(&self) -> IRect {
        let (w, h) = self.trim_px();
        let [t, r, b, l] = self.inset;
        // a side with a margin stops at the margin, inside the trim; a side without one runs out to the bleed
        let edge = |inset: i64| if inset > 0 { self.margin() + inset } else { self.slug };
        let (x0, y0) = (edge(l), edge(t));
        let (x1, y1) = (self.margin() + w + if r > 0 { -r } else { self.bleed }, self.margin() + h + if b > 0 { -b } else { self.bleed });
        IRect { x: x0, y: y0, w: (x1 - x0).max(0), h: (y1 - y0).max(0) }
    }

    /// The same canvas with `frame`'s print margins kept clear. A margin only counts on the sides of this canvas that lie
    /// on the frame's own edge, so a page of a spread has none along the gutter.
    pub fn inside_margins(mut self, frame: &Frame) -> Canvas {
        let (fx, fy, fw, fh) = frame.live();
        let (x, y, w, h) = self.area;
        let px = |units: f64| round_px(units.max(0.0) * self.scale);
        let [mt, mr, mb, ml] = frame.margin;
        let side = |margin: f64, gap: f64| if margin > 0.0 { px(gap) } else { 0 };
        self.inset = [side(mt, fy - y), side(mr, x + w - (fx + fw)), side(mb, y + h - (fy + fh)), side(ml, fx - x)];
        self
    }
}

fn round_px(v: f64) -> i64 {
    if v.is_finite() { v.round().clamp(-1.0e9, 1.0e9) as i64 } else { 0 }
}

/// One photo ready to draw: rendered whole at `whole` pixels, placed in `dest`, with `crop` (fractions: left, top,
/// right, bottom) showing.
pub struct Piece {
    pub image: Image16,
    pub dest: IRect,
    pub crop: [f64; 4],
}

/// The size to render a placed photo's whole picture at, so that the part that shows fills its box.
pub fn whole_size(p: &Placed, dest: IRect) -> (usize, usize) {
    let (cw, ch) = (p.crop[2] - p.crop[0], p.crop[3] - p.crop[1]);
    let w = (dest.w as f64 / cw.max(0.001)).round().max(1.0);
    let h = (dest.h as f64 / ch.max(0.001)).round().max(1.0);
    (w as usize, h as usize)
}

/// A blank canvas of `paper` colour.
pub fn blank(canvas: &Canvas, paper: [u16; 3]) -> Result<Image16, String> {
    let (w, h) = canvas.size();
    let (w, h) = (usize::try_from(w).map_err(|_| "the frame has no size")?, usize::try_from(h).map_err(|_| "the frame has no size")?);
    if w == 0 || h == 0 {
        return Err("the frame has no size".into());
    }
    Image16::filled(w, h, paper)
}

/// Draws `piece` on `page`, clipped to `clip`. The photo is scaled to the size its crop and box need and the part inside
/// the box is copied, so a photo hanging over the edge of the canvas is cut there.
pub fn draw(page: &mut Image16, piece: &Piece, clip: IRect) -> Result<(), String> {
    let d = piece.dest;
    if d.w <= 0 || d.h <= 0 {
        return Ok(());
    }
    let [l, t, r, b] = piece.crop;
    let fw = (d.w as f64 / (r - l).max(0.001)).round().max(1.0) as usize;
    let fh = (d.h as f64 / (b - t).max(0.001)).round().max(1.0) as usize;
    let whole = piece.image.resized(fw, fh)?;
    let (ox, oy) = ((l * fw as f64).round() as i64, (t * fh as f64).round() as i64);
    let (x0, y0) = (d.x.max(clip.x).max(0), d.y.max(clip.y).max(0));
    let (x1, y1) = ((d.x + d.w).min(clip.x + clip.w).min(page.w as i64), (d.y + d.h).min(clip.y + clip.h).min(page.h as i64));
    for y in y0..y1 {
        let sy = y - d.y + oy;
        for x in x0..x1 {
            let sx = x - d.x + ox;
            if sx < 0 || sy < 0 || sx >= whole.w as i64 || sy >= whole.h as i64 {
                continue;
            }
            let (si, di) = ((sy as usize * whole.w + sx as usize) * 3, (y as usize * page.w + x as usize) * 3);
            if let (Some(s), Some(dst)) = (whole.rgb.get(si..si + 3), page.rgb.get_mut(di..di + 3)) {
                dst.copy_from_slice(s);
            }
        }
    }
    Ok(())
}

/// Cuts `slides` equal slides out of a carousel canvas, left to right.
pub fn slices(img: &Image16, slides: u32) -> Result<Vec<Image16>, String> {
    let n = slides as usize;
    if n == 0 || !img.w.is_multiple_of(n) {
        return Err(format!("a canvas {} pixels wide does not divide into {slides} slides", img.w));
    }
    let w = img.w / n;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let mut s = Image16::filled(w, img.h, [0; 3])?;
        for y in 0..img.h {
            let from = img.rgb.get((y * img.w + i * w) * 3..(y * img.w + (i + 1) * w) * 3);
            let to = s.rgb.get_mut(y * w * 3..(y + 1) * w * 3);
            if let (Some(from), Some(to)) = (from, to) {
                to.copy_from_slice(from);
            }
        }
        out.push(s);
    }
    Ok(out)
}

/// Draws trim marks at the four corners of the trim rectangle, in the slug, `weight` pixels thick.
pub fn trim_marks(page: &mut Image16, canvas: &Canvas, ppi: f64, ink: [u16; 3]) {
    let (tw, th) = canvas.trim_px();
    let m = canvas.margin();
    let gap = round_px(MARK_GAP_IN * ppi);
    let len = (canvas.slug - gap).max(0);
    let weight = round_px(ppi / 150.0).max(1);
    let fill = |page: &mut Image16, x: i64, y: i64, w: i64, h: i64| {
        let (x, y) = (x.max(0) as usize, y.max(0) as usize);
        page.fill_rect(x, y, w.max(0) as usize, h.max(0) as usize, ink);
    };
    for (cx, dx) in [(m, -1i64), (m + tw, 1)] {
        for (cy, dy) in [(m, -1i64), (m + th, 1)] {
            // a mark along the horizontal edge, outside the bleed, and one along the vertical edge
            let start = |c: i64, d: i64| if d < 0 { c - canvas.bleed - gap - len } else { c + canvas.bleed + gap };
            fill(page, start(cx, dx), cy - weight / 2, len, weight);
            fill(page, cx - weight / 2, start(cy, dy), weight, len);
        }
    }
}

/// Whether a frame carries its own border, so a recipe's border is left off it.
pub fn has_own_border(frame: &Frame) -> bool {
    matches!(frame.preset, Preset::IgBorderPost | Preset::PrintBorder)
}

/// Whether a frame is two pages side by side.
pub fn is_spread(frame: &Frame) -> bool {
    matches!(frame.preset, Preset::ZineSpread | Preset::BookSpread)
}

/// The canvas for a trim rectangle of a frame on `track`: pixels per unit, with bleed and marks for print.
pub fn canvas_for(track: Track, area: (f64, f64, f64, f64), ppi: f64, bleed_in: f64, marks: bool) -> Canvas {
    match track {
        Track::Digital => Canvas { area, scale: 1.0, bleed: 0, slug: 0, inset: [0; 4] },
        Track::Print => Canvas {
            area,
            scale: ppi / track.units(),
            bleed: round_px(bleed_in * ppi),
            slug: if marks { round_px(SLUG_IN * ppi) } else { 0 },
            inset: [0; 4],
        },
    }
}

/// The two page rectangles of a spread, left then right (board units).
pub fn pages_of(frame: &Frame) -> [(f64, f64, f64, f64); 2] {
    let half = frame.w / 2.0;
    [(frame.x, frame.y, half, frame.h), (frame.x + half, frame.y, half, frame.h)]
}

#[cfg(test)]
mod tests;
