//! Export borders: a coloured frame (with an optional keyline) around the rendered photo, or the
//! photo fitted inside a fixed 4:5 canvas.
//!
//! Two tracks share one description ([`Border`]):
//!
//! * **Digital**: widths are pixels. [`Placement::Even`] adds the same border on every side;
//!   [`Placement::Fit45`] makes a fixed canvas `canvas_width` wide and 5/4 as tall and fits the
//!   photo inside it (whatever its shape), centred, so a 1080 × 1350 post has the border colour
//!   in the leftover space.
//! * **Print**: widths are inches, turned into pixels with the export's `ppi`.
//!   [`Placement::Even`] is an even margin; [`Placement::Gallery`] makes the bottom margin 1.5 times
//!   the others.
//!
//! The keyline is a thin line of its own colour, either hugging the photo
//! ([`KeylineSide::Inner`]) or at the outer edge of the canvas ([`KeylineSide::Outer`]). It is
//! added to the border width, never taken out of it.
//!
//! All sizes come from [`Border::photo_size`] and [`Border::layout`], integer maths on whole
//! pixels, so the export dialog's preview, the rendered file and the size reported for it agree to
//! the pixel.

use lightcraft_pipeline::{DeepImage, DeepSamples};
use lightcraft_raster::Rgba8;
use serde::{Deserialize, Serialize};

use super::OutputSpace;
use super::encoding::srgb8_in;

/// Which kind of output a recipe makes; it sets the unit of a [`Border`] and the placements that
/// make sense.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Track {
    /// For screens: border widths in pixels.
    #[default]
    Digital,
    /// For paper: margins in inches at the export's `ppi`.
    Print,
}

impl Track {
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "digital" => Some(Self::Digital),
            "print" => Some(Self::Print),
            _ => None,
        }
    }
}

/// Where the photo sits on the canvas.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Placement {
    /// The same border on every side (digital) or an even margin (print).
    #[default]
    Even,
    /// Digital only: a fixed 4:5 canvas with the photo fitted inside it.
    Fit45,
    /// Print only: the bottom margin is 1.5 times the others.
    Gallery,
}

impl Placement {
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "even" => Some(Self::Even),
            "fit45" | "fit4:5" => Some(Self::Fit45),
            "gallery" => Some(Self::Gallery),
            _ => None,
        }
    }

    /// Whether `track` offers this placement.
    pub fn fits(self, track: Track) -> bool {
        match self {
            Self::Even => true,
            Self::Fit45 => track == Track::Digital,
            Self::Gallery => track == Track::Print,
        }
    }
}

/// Which side of the border the keyline is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum KeylineSide {
    /// Next to the photo, inside the border.
    #[default]
    Inner,
    /// On the outer edge of the canvas.
    Outer,
}

impl KeylineSide {
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "inner" => Some(Self::Inner),
            "outer" => Some(Self::Outer),
            _ => None,
        }
    }
}

/// Border settings of an export. `width` and `keyline` are pixels on the digital track and inches
/// on the print track.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Border {
    pub placement: Placement,
    /// Border width (minimum space around the photo for [`Placement::Fit45`]).
    pub width: f32,
    /// sRGB colour of the border.
    pub color: [u8; 3],
    /// Keyline width; 0 = none.
    pub keyline: f32,
    /// sRGB colour of the keyline.
    pub keyline_color: [u8; 3],
    pub keyline_side: KeylineSide,
    /// [`Placement::Fit45`]: the canvas width in pixels (its height is 5/4 of it).
    pub canvas_width: u32,
}

impl Default for Border {
    fn default() -> Self {
        Self {
            placement: Placement::Even,
            width: 0.0,
            color: [255, 255, 255],
            keyline: 0.0,
            keyline_color: [0, 0, 0],
            keyline_side: KeylineSide::Inner,
            canvas_width: 1080,
        }
    }
}

/// The widest border, keyline or canvas the export accepts (pixels).
pub const MAX_BORDER_PX: f32 = 8_000.0;
/// The widest print margin or keyline (inches).
pub const MAX_BORDER_IN: f32 = 20.0;
/// The range of [`Border::canvas_width`].
pub const CANVAS_WIDTH_RANGE: (u32, u32) = (64, 8_000);

/// Where everything of a bordered image is, in pixels of the finished file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    /// The finished file.
    pub canvas: (usize, usize),
    /// Top-left corner of the photo.
    pub origin: (usize, usize),
    /// The photo.
    pub photo: (usize, usize),
    /// Keyline width.
    pub keyline: usize,
    pub side: KeylineSide,
}

/// What a pixel of the canvas is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    Border,
    Keyline,
    /// The photo's pixel at (x, y) of the photo.
    Photo(usize, usize),
}

impl Layout {
    fn role(&self, x: usize, y: usize) -> Role {
        let (ox, oy) = self.origin;
        let (pw, ph) = self.photo;
        if (ox..ox + pw).contains(&x) && (oy..oy + ph).contains(&y) {
            return Role::Photo(x - ox, y - oy);
        }
        let k = self.keyline;
        if k > 0 {
            let on_keyline = match self.side {
                KeylineSide::Inner => (ox.saturating_sub(k)..ox + pw + k).contains(&x) && (oy.saturating_sub(k)..oy + ph + k).contains(&y),
                KeylineSide::Outer => x < k || y < k || x + k >= self.canvas.0 || y + k >= self.canvas.1,
            };
            if on_keyline {
                return Role::Keyline;
            }
        }
        Role::Border
    }
}

fn px(v: f32, unit: f32) -> usize {
    (f64::from(v.max(0.0)) * f64::from(unit)).round() as usize
}

impl Border {
    /// Whether this border changes the picture at all.
    pub fn is_active(&self) -> bool {
        self.placement == Placement::Fit45 || self.width > 0.0 || self.keyline > 0.0
    }

    /// Pixels per unit of `width` and `keyline` on `track`.
    fn unit(track: Track, ppi: u16) -> f32 {
        match track {
            Track::Digital => 1.0,
            Track::Print => f32::from(ppi.max(1)),
        }
    }

    /// `(left, top, right, bottom)` space between the canvas edge and the photo, keyline included.
    fn margins(&self, track: Track, ppi: u16) -> [usize; 4] {
        let unit = Self::unit(track, ppi);
        let (b, k) = (px(self.width, unit), px(self.keyline, unit));
        let bottom = if self.placement == Placement::Gallery { (b as f64 * 1.5).round() as usize } else { b };
        [b + k, b + k, b + k, bottom + k]
    }

    /// The canvas of [`Placement::Fit45`].
    fn fixed_canvas(&self) -> (usize, usize) {
        let w = self.canvas_width.clamp(CANVAS_WIDTH_RANGE.0, CANVAS_WIDTH_RANGE.1) as usize;
        (w, (w * 5).div_ceil(4))
    }

    /// The size the photo is rendered at, given the size `(w, h)` the export's resize settings
    /// ask for. [`Placement::Fit45`] fits the photo inside the canvas (smaller or larger than
    /// asked); the others keep it.
    pub fn photo_size(&self, track: Track, ppi: u16, (w, h): (usize, usize)) -> (usize, usize) {
        let (w, h) = (w.max(1), h.max(1));
        if self.placement != Placement::Fit45 {
            return (w, h);
        }
        let [l, t, r, b] = self.margins(track, ppi);
        let (cw, ch) = self.fixed_canvas();
        let (bw, bh) = (cw.saturating_sub(l + r).max(1), ch.saturating_sub(t + b).max(1));
        let k = (bw as f64 / w as f64).min(bh as f64 / h as f64);
        (((w as f64 * k).round() as usize).clamp(1, bw), ((h as f64 * k).round() as usize).clamp(1, bh))
    }

    /// Where a photo of `photo` pixels goes.
    pub fn layout(&self, track: Track, ppi: u16, photo: (usize, usize)) -> Layout {
        let [l, t, r, b] = self.margins(track, ppi);
        let unit = Self::unit(track, ppi);
        let keyline = px(self.keyline, unit);
        let (canvas, origin) = if self.placement == Placement::Fit45 {
            let (fw, fh) = self.fixed_canvas();
            let canvas = (fw.max(photo.0 + l + r), fh.max(photo.1 + t + b));
            // centred in the space the margins leave
            let (ax, ay) = (canvas.0 - l - r - photo.0, canvas.1 - t - b - photo.1);
            (canvas, (l + ax / 2, t + ay / 2))
        } else {
            ((photo.0 + l + r, photo.1 + t + b), (l, t))
        };
        Layout { canvas, origin, photo, keyline, side: self.keyline_side }
    }

    /// The size of the finished file for a photo rendered at `photo`.
    pub fn canvas_size(&self, track: Track, ppi: u16, photo: (usize, usize)) -> (usize, usize) {
        self.layout(track, ppi, photo).canvas
    }

    /// `(w, h)` of the output for a photo whose resize settings give `size`: the resize's size
    /// fitted ([`Self::photo_size`]) and framed.
    pub fn output_size(&self, track: Track, ppi: u16, size: (usize, usize)) -> (usize, usize) {
        self.canvas_size(track, ppi, self.photo_size(track, ppi, size))
    }

    /// `img` framed. `space` is the space `img` is in: the colours are given in sRGB.
    pub fn apply(&self, track: Track, ppi: u16, img: &Rgba8, space: OutputSpace) -> Rgba8 {
        let lay = self.layout(track, ppi, (img.width, img.height));
        let (border, key) = (srgb8_in(space, self.color), srgb8_in(space, self.keyline_color));
        let (border, key) = ([border[0], border[1], border[2], 255], [key[0], key[1], key[2], 255]);
        let mut out = Rgba8::filled(lay.canvas.0, lay.canvas.1, border);
        for y in 0..lay.canvas.1 {
            let row = out.row_mut(y);
            for (x, p) in row.iter_mut().enumerate() {
                *p = match lay.role(x, y) {
                    Role::Border => border,
                    Role::Keyline => key,
                    Role::Photo(px, py) => img.get(px, py),
                };
            }
        }
        out
    }

    /// [`Self::apply`] for a high-bit-depth render.
    pub fn apply_deep(&self, track: Track, ppi: u16, img: &DeepImage) -> DeepImage {
        let lay = self.layout(track, ppi, (img.width, img.height));
        let (cw, ch) = lay.canvas;
        let trc = img.space.trc();
        let samples = match &img.samples {
            DeepSamples::U16(v) => {
                let c = |rgb: [u8; 3]| srgb8_in(img.space, rgb).map(|s| u16::from(s) * 257);
                let (border, key) = (c(self.color), c(self.keyline_color));
                let mut out = vec![0u16; cw * ch * 3];
                for y in 0..ch {
                    for x in 0..cw {
                        let i = (y * cw + x) * 3;
                        let px = match lay.role(x, y) {
                            Role::Border => border,
                            Role::Keyline => key,
                            Role::Photo(px, py) => {
                                let j = (py * img.width + px) * 3;
                                [v[j], v[j + 1], v[j + 2]]
                            }
                        };
                        out[i..i + 3].copy_from_slice(&px);
                    }
                }
                DeepSamples::U16(out)
            }
            DeepSamples::F32(v) => {
                let c = |rgb: [u8; 3]| srgb8_in(img.space, rgb).map(|s| trc.decode(f32::from(s) / 255.0));
                let (border, key) = (c(self.color), c(self.keyline_color));
                let mut out = vec![0f32; cw * ch * 3];
                for y in 0..ch {
                    for x in 0..cw {
                        let i = (y * cw + x) * 3;
                        let px = match lay.role(x, y) {
                            Role::Border => border,
                            Role::Keyline => key,
                            Role::Photo(px, py) => {
                                let j = (py * img.width + px) * 3;
                                [v[j], v[j + 1], v[j + 2]]
                            }
                        };
                        out[i..i + 3].copy_from_slice(&px);
                    }
                }
                DeepSamples::F32(out)
            }
        };
        DeepImage { width: cw, height: ch, space: img.space, samples }
    }

    /// Check the values of a border the caller typed. `track` is the recipe's track.
    pub fn check(&self, track: Track) -> Result<(), String> {
        let (max, unit, name_of_track) = match track {
            Track::Digital => (MAX_BORDER_PX, "pixels", "digital"),
            Track::Print => (MAX_BORDER_IN, "inches", "print"),
        };
        for (name, v) in [("width", self.width), ("keyline", self.keyline)] {
            if !v.is_finite() || !(0.0..=max).contains(&v) {
                return Err(format!("`border.{name}` must be a number 0..{max} ({unit} on the {name_of_track} track)"));
            }
        }
        if !self.placement.fits(track) {
            let (placement, other) = match self.placement {
                Placement::Fit45 => ("fit45", "digital"),
                _ => ("gallery", "print"),
            };
            return Err(format!("`border.placement` {placement} is for the {other} track"));
        }
        if !(CANVAS_WIDTH_RANGE.0..=CANVAS_WIDTH_RANGE.1).contains(&self.canvas_width) {
            return Err(format!("`border.canvasWidth` must be a whole number {}..{} (pixels)", CANVAS_WIDTH_RANGE.0, CANVAS_WIDTH_RANGE.1));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(w: usize, h: usize, c: [u8; 4]) -> Rgba8 {
        Rgba8::filled(w, h, c)
    }

    fn digital(width: f32) -> Border {
        Border { width, color: [200, 10, 10], ..Default::default() }
    }

    #[test]
    fn an_even_digital_border_surrounds_the_photo_on_every_side() {
        let b = Border { keyline: 2.0, keyline_color: [0, 0, 255], ..digital(10.0) };
        let out = b.apply(Track::Digital, 240, &flat(40, 30, [9, 9, 9, 255]), OutputSpace::Srgb);
        assert_eq!((out.width, out.height), (40 + 24, 30 + 24));
        // from the edge in: border colour, then the keyline, then the photo
        assert_eq!(out.get(0, 0), [200, 10, 10, 255]);
        assert_eq!(out.get(9, 30), [200, 10, 10, 255]);
        assert_eq!(out.get(10, 30), [0, 0, 255, 255]);
        assert_eq!(out.get(11, 30), [0, 0, 255, 255]);
        assert_eq!(out.get(12, 30), [9, 9, 9, 255]);
        assert_eq!(out.get(12 + 39, 12), [9, 9, 9, 255]);
        assert_eq!(out.get(12 + 40, 30), [0, 0, 255, 255]);
        assert_eq!(out.get(out.width - 1, out.height - 1), [200, 10, 10, 255]);
    }

    #[test]
    fn an_outer_keyline_is_on_the_canvas_edge() {
        let b = Border { keyline: 3.0, keyline_color: [1, 2, 3], keyline_side: KeylineSide::Outer, ..digital(5.0) };
        let out = b.apply(Track::Digital, 240, &flat(20, 20, [9, 9, 9, 255]), OutputSpace::Srgb);
        assert_eq!(out.width, 20 + 16);
        assert_eq!(out.get(0, 10), [1, 2, 3, 255]);
        assert_eq!(out.get(2, 10), [1, 2, 3, 255]);
        assert_eq!(out.get(3, 10), [200, 10, 10, 255]);
        assert_eq!(out.get(7, 10), [200, 10, 10, 255]);
        assert_eq!(out.get(8, 10), [9, 9, 9, 255]);
    }

    #[test]
    fn fit_inside_4_5_fills_the_canvas_whatever_the_photo_shape() {
        let b = Border { placement: Placement::Fit45, ..digital(0.0) };
        assert_eq!(b.photo_size(Track::Digital, 240, (3000, 2000)), (1080, 720), "landscape: the width fills");
        assert_eq!(b.photo_size(Track::Digital, 240, (2000, 3000)), (900, 1350), "portrait taller than 4:5: the height fills");
        assert_eq!(b.photo_size(Track::Digital, 240, (1000, 1000)), (1080, 1080));
        for size in [(3000, 2000), (2000, 3000), (1000, 1000), (1080, 1350)] {
            let out = b.output_size(Track::Digital, 240, size);
            assert_eq!(out, (1080, 1350), "{size:?}: always the 4:5 canvas");
        }
        let lay = b.layout(Track::Digital, 240, (1080, 720));
        assert_eq!(lay.origin, (0, 315), "a landscape photo sits in the middle, border colour above and below");
        let out = b.apply(Track::Digital, 240, &flat(1080, 720, [9, 9, 9, 255]), OutputSpace::Srgb);
        assert_eq!(out.get(500, 314), [200, 10, 10, 255]);
        assert_eq!(out.get(500, 315), [9, 9, 9, 255]);
        assert_eq!(out.get(500, 315 + 719), [9, 9, 9, 255]);
        assert_eq!(out.get(500, 315 + 720), [200, 10, 10, 255]);
    }

    #[test]
    fn a_fit_border_keeps_its_width_around_the_photo() {
        let b = Border { placement: Placement::Fit45, ..digital(40.0) };
        let photo = b.photo_size(Track::Digital, 240, (2000, 3000));
        assert!(photo.0 <= 1080 - 80 && photo.1 <= 1350 - 80, "{photo:?} leaves 40 px each side");
        let lay = b.layout(Track::Digital, 240, photo);
        assert!(lay.origin.0 >= 40 && lay.origin.1 >= 40);
        assert!(lay.origin.0 + photo.0 + 40 <= lay.canvas.0 && lay.origin.1 + photo.1 + 40 <= lay.canvas.1);
    }

    #[test]
    fn print_margins_are_inches_at_the_export_ppi_and_gallery_is_heavier_at_the_bottom() {
        let even = Border { width: 0.5, ..Default::default() };
        assert_eq!(even.canvas_size(Track::Print, 300, (1200, 900)), (1200 + 300, 900 + 300));
        let gallery = Border { placement: Placement::Gallery, ..even.clone() };
        assert_eq!(gallery.canvas_size(Track::Print, 300, (1200, 900)), (1200 + 300, 900 + 150 + 225));
        let lay = gallery.layout(Track::Print, 300, (1200, 900));
        assert_eq!(lay.origin, (150, 150));
        let shown = gallery.apply(Track::Print, 300, &flat(1200, 900, [0, 0, 0, 255]), OutputSpace::Srgb);
        assert_eq!(shown.get(600, 150 + 900 + 224), [255, 255, 255, 255]);
        assert_eq!(shown.get(600, 150 + 899), [0, 0, 0, 255]);
    }

    #[test]
    fn a_sixteen_bit_frame_matches_the_eight_bit_one() {
        let b = Border { keyline: 1.0, keyline_color: [10, 20, 30], ..digital(3.0) };
        let deep = DeepImage { width: 4, height: 4, space: OutputSpace::Srgb, samples: DeepSamples::U16(vec![65535; 4 * 4 * 3]) };
        let out = b.apply_deep(Track::Digital, 240, &deep);
        assert_eq!((out.width, out.height), (12, 12));
        let DeepSamples::U16(v) = &out.samples else { panic!("depth changed") };
        assert_eq!(&v[0..3], &[200 * 257, 10 * 257, 10 * 257]);
        let i = (3 * 12 + 6) * 3;
        assert_eq!(&v[i..i + 3], &[10 * 257, 20 * 257, 30 * 257], "keyline row");
        let i = (4 * 12 + 6) * 3;
        assert_eq!(&v[i..i + 3], &[65535; 3], "photo");
    }

    #[test]
    fn check_refuses_values_the_track_cannot_use() {
        assert!(digital(10.0).check(Track::Digital).is_ok());
        assert!(digital(f32::NAN).check(Track::Digital).is_err());
        assert!(Border { placement: Placement::Gallery, ..digital(1.0) }.check(Track::Digital).is_err());
        assert!(Border { placement: Placement::Fit45, ..digital(1.0) }.check(Track::Print).is_err());
        assert!(digital(21.0).check(Track::Print).is_err(), "21 inches is not a margin");
    }
}
