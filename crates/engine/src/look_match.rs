//! Match to hero: the tone arithmetic behind `develop.matchLook`.
//!
//! A hero photo's look is carried to other photos in two steps: its develop settings are copied (except crop and
//! local adjustments, see `cmd::look_match`), then each photo's Exposure and Contrast are searched so that the
//! tone of its own render matches the hero's. Tone is three numbers read from the render's luminance histogram:
//! the dark end (10th percentile), the middle (median) and the bright end (90th percentile), each on 0..1. The
//! middle is moved with Exposure and the spread between the ends with Contrast. This file holds only that
//! arithmetic, so it can be tested against a stand-in renderer.

use std::sync::Arc;

use lightcraft_catalog::PhotoId;
use lightcraft_develop::DevelopSettings;
use lightcraft_raster::Histogram;

/// Exposure slider range (EV) and Contrast slider range, as `light.exposure` and `light.contrast`.
pub const EXPOSURE: (f64, f64) = (-5.0, 5.0);
pub const CONTRAST: (f64, f64) = (-100.0, 100.0);

/// How close a photo's tone must come to the hero's to count as matched: a distance on the 0..1 luminance scale.
pub const DEFAULT_TOLERANCE: f64 = 0.03;

/// The tone of one render, on 0..1 (sRGB luminance).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tone {
    /// 10th percentile: where the shadows sit.
    pub low: f64,
    /// Median: the overall brightness.
    pub mid: f64,
    /// 90th percentile: where the highlights sit.
    pub high: f64,
}

impl Tone {
    /// The tone of a render's luminance histogram; `None` when it counted nothing.
    pub fn of(h: &Histogram) -> Option<Tone> {
        let total: u64 = h.luma.iter().map(|&n| u64::from(n)).sum();
        if total == 0 {
            return None;
        }
        let at = |q: f64| -> f64 {
            let want = (total as f64 * q).ceil().max(1.0) as u64;
            let mut seen = 0u64;
            for (bin, &n) in h.luma.iter().enumerate() {
                seen += u64::from(n);
                if seen >= want {
                    return bin as f64 / 255.0;
                }
            }
            1.0
        };
        Some(Tone { low: at(0.10), mid: at(0.50), high: at(0.90) })
    }

    /// The distance between the ends: what Contrast moves.
    pub fn spread(&self) -> f64 {
        self.high - self.low
    }
}

/// What the search ended with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub exposure: f64,
    pub contrast: f64,
    /// The tone the render has with these two values.
    pub tone: Tone,
    /// The hero's middle minus this one's, and the hero's spread minus this one's.
    pub mid_error: f64,
    pub spread_error: f64,
    /// Both errors are inside the tolerance.
    pub within: bool,
}

/// Finds `x` in `range` where `f(x)` reaches `target`, for a `f` that does not fall as `x` rises. Starts at `x0`
/// with a guess of the slope, then moves by the secant, falling back to the middle of the bracket the readings so
/// far enclose. Gives the `x` read closest to the target (the end of the range when the target is out of reach).
fn solve(mut f: impl FnMut(f64) -> f64, x0: f64, range: (f64, f64), target: f64, tol: f64, slope: f64) -> f64 {
    let (mut lo, mut hi) = (None::<(f64, f64)>, None::<(f64, f64)>);
    let mut last: Option<(f64, f64)> = None;
    let mut best = (x0, f64::INFINITY);
    let mut x = x0.clamp(range.0, range.1);
    for _ in 0..10 {
        let y = f(x);
        let err = (y - target).abs();
        if err < best.1 {
            best = (x, err);
        }
        if err <= tol * 0.25 {
            break;
        }
        if y < target {
            lo = Some((x, y));
        } else {
            hi = Some((x, y));
        }
        let slope = match last {
            Some((px, py)) if (x - px).abs() > 1e-9 && ((y - py) / (x - px)) > slope * 0.05 => (y - py) / (x - px),
            _ => slope,
        };
        last = Some((x, y));
        let mut next = x + (target - y) / slope;
        if let (Some((l, _)), Some((h, _))) = (lo, hi)
            && (next <= l.min(h) || next >= l.max(h))
        {
            next = (l + h) / 2.0;
        }
        let next = next.clamp(range.0, range.1);
        if (next - x).abs() < 1e-6 {
            break;
        }
        x = next;
    }
    best.0
}

/// Searches Exposure and Contrast for a photo whose render has tone `target`. `render(exposure, contrast)` gives
/// the tone of the photo rendered with those two values (and everything else as it will be). The search starts from
/// `start` and tries the middle first (Exposure), then the spread (Contrast), then the middle again, as each moves the
/// other a little.
pub fn fit(mut render: impl FnMut(f64, f64) -> Option<Tone>, target: Tone, start: (f64, f64), tolerance: f64) -> Option<Fit> {
    let (mut exposure, mut contrast) = (start.0.clamp(EXPOSURE.0, EXPOSURE.1), start.1.clamp(CONTRAST.0, CONTRAST.1));
    for _ in 0..2 {
        let c = contrast;
        exposure = solve(|e| render(e, c).map_or(0.0, |t| t.mid), exposure, EXPOSURE, target.mid, tolerance, 0.12);
        let e = exposure;
        contrast = solve(|k| render(e, k).map_or(0.0, |t| t.spread()), contrast, CONTRAST, target.spread(), tolerance, 0.006);
    }
    let c = contrast;
    exposure = solve(|e| render(e, c).map_or(0.0, |t| t.mid), exposure, EXPOSURE, target.mid, tolerance, 0.12);
    let tone = render(exposure, contrast)?;
    let (mid_error, spread_error) = (target.mid - tone.mid, target.spread() - tone.spread());
    Some(Fit { exposure, contrast, tone, mid_error, spread_error, within: mid_error.abs() <= tolerance && spread_error.abs() <= tolerance })
}

/// One photo of the last match: what it had, and what it was given.
#[derive(Clone, Debug)]
pub struct Row {
    pub id: PhotoId,
    pub before: Arc<DevelopSettings>,
    pub after: Arc<DevelopSettings>,
    pub fit: Fit,
}

/// The last Match to Hero: what the review grid shows and what a per-photo undo puts back.
#[derive(Clone, Debug, Default)]
pub struct LookMatch {
    pub hero: Option<PhotoId>,
    pub target: Option<Tone>,
    pub tolerance: f64,
    pub rows: Vec<Row>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in for a render: the tone moves up with Exposure and opens with Contrast, from a photo's own base.
    fn stand_in(base: Tone) -> impl FnMut(f64, f64) -> Option<Tone> {
        move |e, c| {
            let lift = 0.09 * e;
            let open = 1.0 + c / 50.0;
            let mid = (base.mid + lift).clamp(0.0, 1.0);
            Some(Tone { low: (mid - (base.mid - base.low) * open).clamp(0.0, 1.0), mid, high: (mid + (base.high - base.mid) * open).clamp(0.0, 1.0) })
        }
    }

    #[test]
    fn a_darker_flatter_photo_is_lifted_and_opened_to_the_hero() {
        let hero = Tone { low: 0.10, mid: 0.45, high: 0.85 };
        let dark_flat = Tone { low: 0.12, mid: 0.25, high: 0.45 };
        let f = fit(stand_in(dark_flat), hero, (0.0, 0.0), DEFAULT_TOLERANCE).expect("renders");
        assert!(f.within, "{f:?}");
        assert!(f.exposure > 0.5, "brighter: {f:?}");
        assert!(f.contrast > 0.0, "more contrast: {f:?}");
    }

    #[test]
    fn a_brighter_photo_goes_down_and_one_already_there_stays() {
        let hero = Tone { low: 0.10, mid: 0.45, high: 0.85 };
        let bright = Tone { low: 0.30, mid: 0.65, high: 0.95 };
        let f = fit(stand_in(bright), hero, (0.0, 0.0), DEFAULT_TOLERANCE).expect("renders");
        assert!(f.within && f.exposure < 0.0, "{f:?}");
        let same = fit(stand_in(hero), hero, (0.0, 0.0), DEFAULT_TOLERANCE).expect("renders");
        assert!(same.within && same.exposure.abs() < 0.2 && same.contrast.abs() < 10.0, "{same:?}");
    }

    #[test]
    fn a_target_out_of_reach_is_reported_not_hidden() {
        let hero = Tone { low: 0.0, mid: 0.95, high: 1.0 };
        let dark = Tone { low: 0.0, mid: 0.02, high: 0.04 };
        // a render that cannot rise above 0.3 whatever Exposure says
        let capped = |e: f64, c: f64| stand_in(dark)(e, c).map(|t| Tone { low: t.low.min(0.3), mid: t.mid.min(0.3), high: t.high.min(0.3) });
        let f = fit(capped, hero, (0.0, 0.0), DEFAULT_TOLERANCE).expect("renders");
        assert!(!f.within && f.mid_error > DEFAULT_TOLERANCE, "{f:?}");
    }

    #[test]
    fn tone_reads_percentiles_from_the_luma_histogram() {
        let mut h = Histogram::of_hdr(&[], 1.0);
        h.hdr = None;
        h.luma = vec![0; 256];
        h.luma[51] = 15;
        h.luma[127] = 70;
        h.luma[204] = 15;
        let t = Tone::of(&h).expect("counted");
        assert!(t.low < t.mid && t.mid < t.high, "{t:?}");
        assert!(Tone::of(&Histogram::of_hdr(&[], 1.0)).is_none(), "an empty histogram has no tone");
    }
}
