//! Slots (milestone B2): named rectangles on a frame that a photo can be sized to.
//!
//! A slot is derived from the frame's preset and size, never stored, so it follows the frame when the frame is resized.
//! Filling a slot fits the photo inside it (its proportions and crop kept, centred). If another photo already fills
//! that slot the two swap. Filling never locks anything: a filled photo is an ordinary placed photo, free to move on
//! the next drag.
//!
//! | Frame | Slots |
//! |---|---|
//! | IG carousel | `across` (every slide, when there are two or more), `slide1` … `slideN` |
//! | IG border post | `photo`: the photo area, inside a border of [`BORDER_FRACTION`] of the shorter side |
//! | Print with border | `inside`: inside a border of [`PRINT_BORDER_INCHES`]; `corner`: a small photo in its bottom right |
//! | Zine and book spread | `spread`, `left`, `right` (the pages stop at the edges of the gutter, when it has one) |
//! | Story, Web, Custom | `full` |

use super::{FRAME_GAP, Frame, Layer, MIN_SIDE, PRINT_UNITS_PER_INCH, Placed, Preset, fit_inside, in_range};

/// The border of an IG border post, as a fraction of the frame's shorter side (54 of 1080 px).
pub const BORDER_FRACTION: f64 = 0.05;
/// The border of a print with a border, inches.
pub const PRINT_BORDER_INCHES: f64 = 0.5;
/// The longest side of a print's small corner photo, inches.
pub const CORNER_INCHES: f64 = 2.5;
/// A photo fills a slot when this much of the slot lies under its box.
const FILLS: f64 = 0.5;

/// A named rectangle of a frame, in board units.
#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub id: String,
    pub label: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Slot {
    fn new(id: &str, label: impl Into<String>, (x, y, w, h): (f64, f64, f64, f64)) -> Slot {
        Slot { id: id.to_string(), label: label.into(), x, y, w, h }
    }

    pub fn centre(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h
    }

    /// The box a photo of `ratio` (width over height of its box) takes in this slot: as large as fits, centred.
    pub fn fit(&self, ratio: f64) -> (f64, f64, f64, f64) {
        let (w, h) = fit_inside(ratio, self.w, self.h);
        (self.x + (self.w - w) / 2.0, self.y + (self.h - h) / 2.0, w, h)
    }
}

/// The slots of a frame, in the order the inspector lists them.
pub fn slots(f: &Frame) -> Vec<Slot> {
    // inside the frame's margins (the whole frame when it has none)
    let (lx, ly, lw, lh) = f.live();
    let whole = (lx, ly, lw, lh);
    let inset = |d: f64| {
        let d = d.min(lw.min(lh) / 4.0);
        (lx + d, ly + d, lw - 2.0 * d, lh - 2.0 * d)
    };
    match f.preset {
        Preset::IgCarousel => {
            let n = f.slides.max(1);
            let each = f.w / f64::from(n);
            let mut out = Vec::new();
            if n >= 2 {
                let label = if n == 2 { "Across both slides".to_string() } else { format!("Across all {n} slides") };
                out.push(Slot::new("across", label, whole));
            }
            for i in 0..n {
                out.push(Slot::new(&format!("slide{}", i + 1), format!("Slide {}", i + 1), (f.x + each * f64::from(i), f.y, each, f.h)));
            }
            out
        }
        Preset::IgBorderPost => vec![Slot::new("photo", "Photo area", inset(f.w.min(f.h) * BORDER_FRACTION))],
        Preset::PrintBorder => {
            let inside = inset(PRINT_UNITS_PER_INCH * PRINT_BORDER_INCHES);
            let side = (PRINT_UNITS_PER_INCH * CORNER_INCHES).min(inside.2.min(inside.3) / 2.0);
            let corner = (inside.0 + inside.2 - side, inside.1 + inside.3 - side, side, side);
            vec![Slot::new("inside", "Inside border", inside), Slot::new("corner", "Corner small", corner)]
        }
        Preset::ZineSpread | Preset::BookSpread => {
            // each page is half of what is left once the gutter is taken out of the middle
            let page = (lw - f.gutter) / 2.0;
            vec![
                Slot::new("spread", "Full spread", whole),
                Slot::new("left", "Left page", (lx, ly, page, lh)),
                Slot::new("right", "Right page", (lx + page + f.gutter, ly, page, lh)),
            ]
        }
        Preset::Story | Preset::Web | Preset::Custom => vec![Slot::new("full", "Full frame", whole)],
    }
}

/// The slot a point means: the one holding it whose centre is nearest, else the nearest slot of the frame.
pub fn slot_near(f: &Frame, x: f64, y: f64) -> Option<Slot> {
    let all = slots(f);
    let dist = |s: &Slot| {
        let (cx, cy) = s.centre();
        (cx - x).hypot(cy - y)
    };
    let pick = |inside: bool| all.iter().filter(|s| s.contains(x, y) == inside).min_by(|a, b| dist(a).total_cmp(&dist(b))).cloned();
    pick(true).or_else(|| pick(false))
}

/// Whether `p` fills `s`: at least [`FILLS`] of the slot is under the photo and the photo's centre is in the slot.
fn fills(s: &Slot, p: &Placed) -> bool {
    let (cx, cy) = p.centre();
    let w = (p.x + p.w).min(s.x + s.w) - p.x.max(s.x);
    let h = (p.y + p.h).min(s.y + s.h) - p.y.max(s.y);
    s.contains(cx, cy) && w > 0.0 && h > 0.0 && w * h >= FILLS * s.w * s.h
}

/// What [`Layer::fill_slot`] did.
#[derive(Clone, Debug, PartialEq)]
pub struct Filled {
    pub slot: String,
    /// The photo that was there and swapped out.
    pub swapped: Option<u32>,
}

impl Layer {
    /// The frontmost photo other than `except` that fills `slot`.
    pub fn filling(&self, slot: &Slot, except: u32) -> Option<u32> {
        self.photos.iter().rev().find(|p| p.id != except && fills(slot, p)).map(|p| p.id)
    }

    /// Sizes photo `item` to slot `slot` of `frame` (fitted inside it, centred, proportions and crop kept). A photo that
    /// already fills the slot swaps out: it takes the box `item` had when `swap_into` is true (a photo moved from
    /// elsewhere on the board), else it is parked below the frame at its own size (`item` was just dropped from the
    /// library). Nothing changes when anything fails.
    pub fn fill_slot(&mut self, item: u32, frame: u32, slot: &str, swap_into: bool) -> Result<Filled, String> {
        let f = self.frame(frame).cloned().ok_or_else(|| format!("no frame {frame} on this track"))?;
        let all = slots(&f);
        let s = all.iter().find(|s| s.id.eq_ignore_ascii_case(slot)).cloned().ok_or_else(|| {
            let names: Vec<&str> = all.iter().map(|s| s.id.as_str()).collect();
            format!("this frame has no slot `{slot}` (its slots: {})", names.join(", "))
        })?;
        let incoming = self.photo(item).cloned().ok_or_else(|| format!("no photo {item} on this track"))?;
        let swapped = self.filling(&s, item);
        let (x, y, w, h) = s.fit(incoming.box_ratio());
        let moved = Placed { x, y, w, h, ..incoming.clone() };
        let out = match swapped.and_then(|id| self.photo(id).cloned()) {
            Some(old) => {
                let (ox, oy, ow, oh) = if swap_into {
                    let (bw, bh) = fit_inside(old.box_ratio(), incoming.w, incoming.h);
                    (incoming.x + (incoming.w - bw) / 2.0, incoming.y + (incoming.h - bh) / 2.0, bw, bh)
                } else {
                    (f.x, f.y + f.h + FRAME_GAP, old.w, old.h)
                };
                Some(Placed { x: ox, y: oy, w: ow.max(MIN_SIDE), h: oh.max(MIN_SIDE), ..old })
            }
            None => None,
        };
        if !(moved.valid() && out.as_ref().is_none_or(|o| in_range(o.x, o.y, o.w, o.h))) {
            return Err("that slot is out of range".into());
        }
        for p in &mut self.photos {
            if p.id == item {
                *p = moved.clone();
            } else if let Some(o) = out.as_ref().filter(|o| o.id == p.id) {
                *p = o.clone();
            }
        }
        Ok(Filled { slot: s.id, swapped: out.map(|o| o.id) })
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Landing, Track};
    use super::*;

    fn layer(preset: Preset, slides: u32) -> (Layer, u32) {
        let mut l = Layer::default();
        let f = l.add_frame(Track::Digital, preset, None, Some((0.0, 0.0)), slides, None).unwrap();
        (l, f)
    }

    fn photo(l: &mut Layer, aspect: f64, frame: Option<u32>, x: f64, y: f64) -> u32 {
        l.add_photo(Track::Digital, Landing { photo: 1, aspect, x, y, frame }).unwrap()
    }

    #[test]
    fn a_carousel_has_one_slot_per_slide_and_one_across_them() {
        let (l, f) = layer(Preset::IgCarousel, 3);
        let s = slots(l.frame(f).unwrap());
        let ids: Vec<&str> = s.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["across", "slide1", "slide2", "slide3"]);
        assert_eq!((s[0].w, s[2].x, s[2].w), (3240.0, 1080.0, 1080.0));
        let (l1, f1) = layer(Preset::IgCarousel, 1);
        assert_eq!(slots(l1.frame(f1).unwrap()).len(), 1, "no across slot for one slide");
        let (l2, f2) = layer(Preset::IgCarousel, 2);
        assert_eq!(slots(l2.frame(f2).unwrap())[0].label, "Across both slides");
    }

    #[test]
    fn every_slot_lies_inside_its_frame() {
        for preset in Preset::ALL {
            let mut l = Layer::default();
            let track = if preset.on_track(Track::Digital) { Track::Digital } else { Track::Print };
            let f = l.add_frame(track, preset, None, Some((100.0, 50.0)), 4, None).unwrap();
            let f = l.frame(f).unwrap();
            for s in slots(f) {
                assert!(s.x >= f.x && s.y >= f.y && s.x + s.w <= f.x + f.w + 1e-9 && s.y + s.h <= f.y + f.h + 1e-9, "{preset:?} {}", s.id);
                assert!(s.w > 0.0 && s.h > 0.0);
            }
        }
    }

    fn print_spread() -> (Layer, u32) {
        let mut l = Layer::default();
        let f = l.add_frame(Track::Print, Preset::ZineSpread, None, Some((0.0, 0.0)), 1, None).unwrap();
        (l, f)
    }

    #[test]
    fn a_gutter_opens_a_gap_down_the_middle_of_a_spread_and_nothing_else_moves() {
        let (mut l, f) = print_spread();
        let pages = |l: &Layer| {
            let s = slots(l.frame(f).unwrap());
            (s[1].clone(), s[2].clone(), s[0].clone())
        };
        let (l0, r0, whole0) = pages(&l);
        assert!((l0.x + l0.w - r0.x).abs() < 1e-9, "no gutter: the pages meet");
        l.set_gutter(Track::Print, f, 0.5).unwrap();
        let (left, right, whole) = pages(&l);
        assert!(right.x - (left.x + left.w) > 0.0, "a gap between the pages");
        assert!(left.w < l0.w && (left.w - right.w).abs() < 1e-9, "both pages narrower, and the same");
        let fold = whole.x + whole.w / 2.0;
        assert!((fold - (left.x + left.w + right.x) / 2.0).abs() < 1e-9, "the gap is centred on the fold");
        assert_eq!((whole.x, whole.w), (whole0.x, whole0.w), "the full-spread slot is unchanged");
        assert!(left.x >= whole.x && right.x + right.w <= whole.x + whole.w + 1e-9);
        // the snap lines follow: both edges of the gap are lines, and the old page edge is gone
        let ls = super::super::snap::lines(&l, None);
        assert!(ls.xs.contains(&(left.x + left.w)) && ls.xs.contains(&right.x));
    }

    #[test]
    fn a_gutter_is_only_for_spreads_and_never_swallows_the_pages() {
        let (mut l, f) = print_spread();
        assert!(l.set_gutter(Track::Print, f, 50.0).is_err(), "wider than the spread");
        assert!(l.set_gutter(Track::Print, f, -1.0).is_err());
        assert!(l.set_gutter(Track::Print, f, f64::NAN).is_err());
        assert_eq!(l.frame(f).unwrap().gutter, 0.0, "a refused gutter changes nothing");
        let (mut d, g) = layer(Preset::IgBorderPost, 1);
        assert!(d.set_gutter(Track::Digital, g, 1.0).is_err());
    }

    #[test]
    fn a_fill_fits_the_photo_inside_the_slot_and_centres_it() {
        let (mut l, f) = layer(Preset::IgBorderPost, 1);
        let p = photo(&mut l, 1.5, None, 5000.0, 5000.0);
        let out = l.fill_slot(p, f, "photo", true).unwrap();
        assert_eq!(out, Filled { slot: "photo".into(), swapped: None });
        let slot = slots(l.frame(f).unwrap()).remove(0);
        let b = l.photo(p).unwrap();
        assert!(b.x >= slot.x - 1e-9 && b.x + b.w <= slot.x + slot.w + 1e-9 && b.y >= slot.y - 1e-9 && b.y + b.h <= slot.y + slot.h + 1e-9);
        assert!((b.w / b.h - 1.5).abs() < 1e-9, "proportions kept");
        assert!((b.centre().0 - slot.centre().0).abs() < 1e-9 && (b.centre().1 - slot.centre().1).abs() < 1e-9);
        assert!((b.w - slot.w).abs() < 1e-9 || (b.h - slot.h).abs() < 1e-9, "as large as fits");
    }

    #[test]
    fn a_second_photo_takes_the_place_of_the_one_that_filled_the_slot() {
        let (mut l, f) = layer(Preset::IgBorderPost, 1);
        let first = photo(&mut l, 0.8, None, 3000.0, 100.0);
        l.fill_slot(first, f, "photo", true).unwrap();
        let slot_box = {
            let b = l.photo(first).unwrap();
            (b.x, b.y, b.w, b.h)
        };
        let second = photo(&mut l, 0.8, None, 3000.0, 2000.0);
        let there = {
            let b = l.photo(second).unwrap();
            (b.x, b.y, b.w, b.h)
        };
        let out = l.fill_slot(second, f, "photo", true).unwrap();
        assert_eq!(out.swapped, Some(first));
        let b = l.photo(second).unwrap();
        assert_eq!((b.x, b.y, b.w, b.h), slot_box, "same proportions: exactly the first one's size and place");
        let o = l.photo(first).unwrap();
        assert!(o.x >= there.0 - 1e-9 && o.x + o.w <= there.0 + there.2 + 1e-9, "the first one went to where the second was");
    }

    #[test]
    fn a_photo_dropped_from_the_library_parks_the_one_it_swaps_out_below_the_frame() {
        let (mut l, f) = layer(Preset::IgBorderPost, 1);
        let first = photo(&mut l, 1.0, Some(f), 540.0, 675.0);
        l.fill_slot(first, f, "photo", false).unwrap();
        let second = photo(&mut l, 1.0, None, 3000.0, 3000.0);
        let out = l.fill_slot(second, f, "photo", false).unwrap();
        assert_eq!(out.swapped, Some(first));
        let fr = l.frame(f).unwrap();
        assert!(l.photo(first).unwrap().y >= fr.y + fr.h, "below the frame");
    }

    #[test]
    fn a_filled_photo_moves_on_the_next_drag() {
        let (mut l, f) = layer(Preset::IgBorderPost, 1);
        let p = photo(&mut l, 1.0, None, 3000.0, 3000.0);
        l.fill_slot(p, f, "photo", true).unwrap();
        l.move_photo(p, 17.0, 23.0).unwrap();
        assert_eq!((l.photo(p).unwrap().x, l.photo(p).unwrap().y), (17.0, 23.0));
    }

    #[test]
    fn a_wrong_slot_or_frame_changes_nothing() {
        let (mut l, f) = layer(Preset::IgBorderPost, 1);
        let p = photo(&mut l, 1.0, None, 3000.0, 3000.0);
        let before = l.clone();
        assert!(l.fill_slot(p, f, "slide9", true).unwrap_err().contains("photo"), "names the slots there are");
        assert!(l.fill_slot(p, 999, "photo", true).is_err());
        assert!(l.fill_slot(999, f, "photo", true).is_err());
        assert_eq!(l, before);
    }

    #[test]
    fn a_drop_means_the_slot_it_is_in_and_a_seam_means_across() {
        let (l, f) = layer(Preset::IgCarousel, 2);
        let fr = l.frame(f).unwrap();
        assert_eq!(slot_near(fr, 300.0, 600.0).map(|s| s.id), Some("slide1".into()));
        assert_eq!(slot_near(fr, 1900.0, 600.0).map(|s| s.id), Some("slide2".into()));
        assert_eq!(slot_near(fr, 1075.0, 600.0).map(|s| s.id), Some("across".into()), "at the seam");
        let (l, f) = layer(Preset::IgBorderPost, 1);
        assert_eq!(slot_near(l.frame(f).unwrap(), 2.0, 2.0).map(|s| s.id), Some("photo".into()), "in the border: nearest slot");
    }
}
