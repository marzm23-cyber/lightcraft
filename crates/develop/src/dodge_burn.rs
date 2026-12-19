//! Dodge and burn by brightness: a local adjustment that lightens or darkens one band of the photo's own
//! brightness, from deep shadow to highlight.
//!
//! A band is a [`MaskShape::LuminanceRange`] component; nothing here looks at what is in the photo (no subject,
//! sky or background detection). With `brush` on, a Brush component is intersected with the band, so a stroke
//! only changes the pixels of that band under the brush. Neighbouring bands cross-fade around their shared
//! boundary, so at any brightness the bands' weights add up to one.
//!
//! Brightness is measured in stops (EV) from mid-grey (18 % scene-linear). The bands cut the range a photo really
//! holds, [`BOTTOM_EV`] to [`TOP_EV`] (white is about +2.5 EV), into equal steps; the deepest band also takes
//! everything darker and the brightest everything brighter. They are carried by the Luminance Range mask, whose
//! scale maps −8 EV to +4 EV onto 0..1.

use serde::{Deserialize, Serialize};

use crate::settings::{LocalAdjustments, Mask, MaskComponent, MaskOp, MaskShape};

/// Fewest and most bands the brightness scale is cut into.
pub const MIN_BANDS: usize = 5;
pub const MAX_BANDS: usize = 11;
pub const DEFAULT_BANDS: usize = 7;
/// Largest dodge or burn, in stops.
pub const MAX_AMOUNT_EV: f64 = 3.0;
/// The range the bands cut into equal steps, in stops from mid-grey.
pub const BOTTOM_EV: f64 = -7.0;
pub const TOP_EV: f64 = 2.5;
/// The Luminance Range mask's own scale: −8 EV is 0 and +4 EV is 1.
const SCALE_BOTTOM_EV: f64 = -8.0;
const SCALE_SPAN_EV: f64 = 12.0;
/// The cross-fade between neighbouring bands, as a fraction of a band's width: 0 is a hard edge.
pub const DEFAULT_SOFTNESS: f64 = 0.5;
/// The narrowest cross-fade kept, so a "hard" edge is still one pixel-step wide, not a divide by zero.
const MIN_FADE: f64 = 0.002;

/// One band of a photo's brightness, `index` counted from 0 at the deepest shadow.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Band {
    pub index: usize,
    pub count: usize,
}

impl Band {
    /// A band of `count` (kept within [`MIN_BANDS`]..=[`MAX_BANDS`]); `index` is kept inside the count.
    pub fn new(count: usize, index: usize) -> Band {
        let count = count.clamp(MIN_BANDS, MAX_BANDS);
        Band { index: index.min(count - 1), count }
    }

    /// Where the band starts and ends, in stops from mid-grey. The deepest band reaches on below its start and the
    /// brightest on above its end.
    pub fn span_ev(self) -> (f64, f64) {
        let step = (TOP_EV - BOTTOM_EV) / self.count as f64;
        (BOTTOM_EV + self.index as f64 * step, BOTTOM_EV + (self.index + 1) as f64 * step)
    }

    /// A plain-English name for where the band sits.
    pub fn name(self) -> &'static str {
        let (a, b) = self.span_ev();
        match (a + b) / 2.0 {
            c if c < -5.0 => "Deep shadows",
            c if c < -2.5 => "Shadows",
            c if c < 0.75 => "Midtones",
            c if c < 1.75 => "Highlights",
            _ => "Bright highlights",
        }
    }

    /// The mask shape selecting this band. `softness` 0..1 is the width of the cross-fade with each neighbour as a
    /// share of one band; the deepest band reaches all the way down and the brightest all the way up.
    pub fn shape(self, softness: f64) -> MaskShape {
        let fade = fade_width(self.count, softness);
        let (a, b) = self.span_ev();
        let (a, b) = (to_scale(a), to_scale(b));
        let first = self.index == 0;
        let last = self.index + 1 == self.count;
        // The fade is centred on the boundary: band i falls over [b - fade/2, b + fade/2] and band i + 1 rises over the
        // same stretch, so the two weights add up to one there.
        let (lo, lo_feather) = if first { (0.0, MIN_FADE) } else { (a + fade / 2.0, fade) };
        let (hi, hi_feather) = if last { (1.0, MIN_FADE) } else { (b - fade / 2.0, fade) };
        MaskShape::LuminanceRange { lo, hi, lo_feather, hi_feather }
    }
}

/// Stops from mid-grey on the Luminance Range mask's 0..1 scale.
fn to_scale(ev: f64) -> f64 {
    (ev - SCALE_BOTTOM_EV) / SCALE_SPAN_EV
}

/// The cross-fade with a neighbour on that scale: `softness` of one band's width.
fn fade_width(count: usize, softness: f64) -> f64 {
    let softness = if softness.is_finite() { softness.clamp(0.0, 1.0) } else { DEFAULT_SOFTNESS };
    (softness * (to_scale(TOP_EV) - to_scale(BOTTOM_EV)) / count as f64).max(MIN_FADE)
}

/// What a dodge and burn mask was made with, read back from the mask.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DodgeBurn {
    pub band: Band,
    pub softness: f64,
    /// Stops: above 0 dodges (lightens), below 0 burns (darkens).
    pub amount: f64,
    /// A Brush component limits it to where the user painted.
    pub brush: bool,
}

/// The name a mask's band component carries, so the band can be read back: `Band 3 of 7`.
fn component_name(b: Band) -> String {
    format!("Band {} of {}", b.index + 1, b.count)
}

fn parse_component_name(name: &str) -> Option<Band> {
    let rest = name.strip_prefix("Band ")?;
    let (i, n) = rest.split_once(" of ")?;
    let (i, n) = (i.parse::<usize>().ok()?, n.parse::<usize>().ok()?);
    ((MIN_BANDS..=MAX_BANDS).contains(&n) && (1..=n).contains(&i)).then(|| Band::new(n, i - 1))
}

/// The amount in stops, kept within ±[`MAX_AMOUNT_EV`] (a NaN is no change).
pub fn clamp_amount(amount: f64) -> f64 {
    if amount.is_finite() { amount.clamp(-MAX_AMOUNT_EV, MAX_AMOUNT_EV) } else { 0.0 }
}

/// The mask's name: `Burn · Highlights (6 of 7)`.
pub fn mask_name(band: Band, amount: f64) -> String {
    let what = if amount < 0.0 { "Burn" } else { "Dodge" };
    format!("{what} · {} ({} of {})", band.name(), band.index + 1, band.count)
}

/// A new dodge and burn mask `id`. With `brush`, it starts with an empty brush, intersected with the band.
pub fn new_mask(id: u32, band: Band, amount: f64, softness: f64, brush: bool) -> Mask {
    let amount = clamp_amount(amount);
    let mut components = vec![MaskComponent { name: Some(component_name(band)), op: MaskOp::Add, invert: false, shape: band.shape(softness) }];
    if brush {
        components.push(MaskComponent { name: None, op: MaskOp::Intersect, invert: false, shape: MaskShape::Brush { strokes: Vec::new() } });
    }
    Mask {
        id,
        name: mask_name(band, amount),
        components,
        adjust: LocalAdjustments { exposure: amount, ..LocalAdjustments::default() },
        ..Mask::default()
    }
}

/// Read a mask made by [`new_mask`] (or edited since: the band comes from its first component's name, the amount from
/// its exposure). `None` for any other mask.
pub fn read(mask: &Mask) -> Option<DodgeBurn> {
    let first = mask.components.first()?;
    let band = parse_component_name(first.name.as_deref()?)?;
    let MaskShape::LuminanceRange { lo_feather, hi_feather, .. } = &first.shape else { return None };
    // an edge band has one real fade: the deepest band's is on its upper side, every other band's on its lower side
    let fade = if band.index == 0 { *hi_feather } else { *lo_feather };
    let one_band = (to_scale(TOP_EV) - to_scale(BOTTOM_EV)) / band.count as f64;
    let softness = (fade / one_band).clamp(0.0, 1.0);
    let brush = mask.components.iter().skip(1).any(|c| matches!(c.shape, MaskShape::Brush { .. }));
    Some(DodgeBurn { band, softness, amount: mask.adjust.exposure, brush })
}

/// Point an existing dodge and burn mask at another band, softness or amount (its brush strokes and every other
/// adjustment it has stay). `false` when the mask is not a dodge and burn one.
pub fn retarget(mask: &mut Mask, band: Band, amount: f64, softness: f64) -> bool {
    if read(mask).is_none() {
        return false;
    }
    let amount = clamp_amount(amount);
    let first = &mut mask.components[0];
    first.name = Some(component_name(band));
    first.shape = band.shape(softness);
    mask.adjust.exposure = amount;
    mask.name = mask_name(band, amount);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The weight a band gives a pixel at `y` on the brightness scale (the formula the renderer uses).
    fn weight(shape: &MaskShape, y: f32) -> f32 {
        let smooth = |e0: f32, e1: f32, x: f32| {
            let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let MaskShape::LuminanceRange { lo, hi, lo_feather, hi_feather } = *shape else { return f32::NAN };
        let (lo, hi, lf, hf) = (lo as f32, hi as f32, (lo_feather as f32).max(1e-3), (hi_feather as f32).max(1e-3));
        smooth(lo - lf, lo, y) * (1.0 - smooth(hi, hi + hf, y))
    }

    #[test]
    fn bands_share_every_brightness_between_them() {
        for count in [MIN_BANDS, DEFAULT_BANDS, MAX_BANDS] {
            for softness in [0.0, 0.5, 1.0] {
                for k in 0..=200 {
                    let y = k as f32 / 200.0;
                    let total: f32 = (0..count).map(|i| weight(&Band::new(count, i).shape(softness), y)).sum();
                    assert!((total - 1.0).abs() < 0.02, "{count} bands, softness {softness}, y {y}: weights add up to {total}");
                }
            }
        }
    }

    #[test]
    fn a_band_leaves_far_away_brightness_alone() {
        let top = Band::new(DEFAULT_BANDS, DEFAULT_BANDS - 1).shape(0.5);
        let mid = Band::new(DEFAULT_BANDS, 3).shape(0.5);
        assert!(weight(&top, 0.98) > 0.99);
        assert!(weight(&top, 0.6) < 0.001, "the highlight band must not reach the midtones");
        assert!(weight(&mid, 0.48) > 0.99, "the middle band holds its own middle");
        assert!(weight(&mid, 0.05) < 0.001 && weight(&mid, 0.95) < 0.001);
    }

    #[test]
    fn softer_edges_reach_further_into_the_neighbour() {
        let reach = |softness: f64| {
            let s = Band::new(DEFAULT_BANDS, 3).shape(softness);
            let edge = to_scale(Band::new(DEFAULT_BANDS, 3).span_ev().1) as f32;
            weight(&s, edge + 0.02)
        };
        assert!(reach(1.0) > reach(0.2));
    }

    #[test]
    fn the_bands_cut_the_range_a_photo_holds() {
        // seven bands cut −7 EV to white (+2.5 EV) into equal steps, the sixth holding mid-grey
        let (first, last) = (Band::new(7, 0).span_ev(), Band::new(7, 6).span_ev());
        assert_eq!((first.0, last.1), (BOTTOM_EV, TOP_EV));
        for i in 0..6 {
            let (a, b) = (Band::new(7, i).span_ev(), Band::new(7, i + 1).span_ev());
            assert!((a.1 - b.0).abs() < 1e-9, "no gap between bands");
            assert!(b.1 - b.0 > 0.0);
        }
        let grey = Band::new(7, 5).span_ev();
        assert!(grey.0 < 0.0 && 0.0 < grey.1);
        assert_eq!(Band::new(7, 5).name(), "Midtones");
        assert_eq!(Band::new(7, 0).name(), "Deep shadows");
        assert_eq!(Band::new(7, 6).name(), "Bright highlights");
    }

    #[test]
    fn a_mask_reads_back_what_made_it() {
        let m = new_mask(4, Band::new(9, 6), -1.5, 0.3, true);
        let r = read(&m).unwrap();
        assert_eq!(r.band, Band::new(9, 6));
        assert!((r.softness - 0.3).abs() < 1e-9);
        assert_eq!(r.amount, -1.5);
        assert!(r.brush);
        assert!(m.name.starts_with("Burn"));
        let edge = new_mask(1, Band::new(5, 0), 1.0, 0.5, false);
        assert!((read(&edge).unwrap().softness - 0.5).abs() < 1e-9, "an edge band keeps its softness");
        let last = new_mask(1, Band::new(5, 4), 1.0, 0.5, false);
        assert!((read(&last).unwrap().softness - 0.5).abs() < 1e-9);
        assert!(read(&Mask::default()).is_none());
    }

    #[test]
    fn retargeting_keeps_the_brush_and_other_sliders() {
        let mut m = new_mask(2, Band::new(7, 5), -1.0, 0.5, true);
        m.adjust.contrast = 12.0;
        if let MaskShape::Brush { strokes } = &mut m.components[1].shape {
            strokes.push(Default::default());
        }
        assert!(retarget(&mut m, Band::new(7, 1), 0.5, 0.5));
        assert_eq!(read(&m).unwrap().band, Band::new(7, 1));
        assert_eq!(m.adjust.contrast, 12.0);
        assert!(matches!(&m.components[1].shape, MaskShape::Brush { strokes } if strokes.len() == 1));
        assert!(m.name.starts_with("Dodge"));
        assert!(!retarget(&mut Mask::default(), Band::new(7, 1), 0.5, 0.5));
    }

    #[test]
    fn hostile_numbers_stay_in_range() {
        assert_eq!(Band::new(1000, 1000), Band { index: MAX_BANDS - 1, count: MAX_BANDS });
        assert_eq!(Band::new(0, 0).count, MIN_BANDS);
        assert_eq!(clamp_amount(f64::NAN), 0.0);
        assert_eq!(clamp_amount(99.0), MAX_AMOUNT_EV);
        let lo_feather = match Band::new(7, 3).shape(f64::NAN) {
            MaskShape::LuminanceRange { lo_feather, .. } => lo_feather,
            _ => 0.0,
        };
        assert!(lo_feather > 0.0);
    }
}
