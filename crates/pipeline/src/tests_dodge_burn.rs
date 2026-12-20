//! Pixel tests of dodge and burn by brightness (`lightcraft_develop::dodge_burn`) on a gradient from deep shadow to
//! highlight: a band changes its own brightness and leaves the rest alone.

use lightcraft_develop::dodge_burn::{Band, new_mask};
use lightcraft_develop::{BrushStroke, DevelopSettings, MaskShape};
use lightcraft_geom::Point;
use lightcraft_raster::{Rgb32f, Rgba8};

use crate::{RenderRequest, SourceInfo, render};

const W: usize = 240;
const H: usize = 60;

/// Brightness rises left to right, evenly in stops across the Luminance Range scale (−8 EV to +4 EV from mid-grey).
fn ramp() -> Rgb32f {
    Rgb32f::from_fn(W, H, |x, _| [0.18 * (-8.0 + 12.0 * (x as f32 + 0.5) / W as f32).exp2(); 3])
}

fn shot(s: &DevelopSettings) -> Rgba8 {
    render(&ramp(), &SourceInfo::default(), s, &RenderRequest::fit(W, H)).image
}

fn grey(img: &Rgba8, x: usize) -> i32 {
    i32::from(img.data[(H / 2) * W + x][1])
}

/// The column where the ramp reaches `t` on the Luminance Range mask's 0..1 scale.
fn at(t: f32) -> usize {
    ((t * W as f32) as usize).min(W - 1)
}

fn with(mask: lightcraft_develop::Mask) -> DevelopSettings {
    let mut s = DevelopSettings::default();
    s.masks.push(mask);
    s
}

#[test]
fn burning_the_highlight_band_leaves_the_midtones_alone() {
    let plain = shot(&DevelopSettings::default());
    let burnt = shot(&with(new_mask(1, Band::new(7, 6), -2.0, 0.5, false)));
    for t in [0.05, 0.2, 0.4, 0.5, 0.6, 0.65] {
        assert!((grey(&burnt, at(t)) - grey(&plain, at(t))).abs() <= 1, "brightness {t} must not move");
    }
    for t in [0.93, 0.98] {
        assert!(grey(&burnt, at(t)) + 20 < grey(&plain, at(t)), "brightness {t} must get darker");
    }
}

#[test]
fn dodging_the_shadow_band_lightens_only_the_shadows() {
    let plain = shot(&DevelopSettings::default());
    let dodged = shot(&with(new_mask(1, Band::new(7, 1), 1.5, 0.5, false)));
    // the second band (−5.5 to −4 EV) is centred at a bit over a fifth of the way up the scale
    assert!(grey(&dodged, at(0.27)) > grey(&plain, at(0.27)) + 8);
    for t in [0.5, 0.7, 0.95] {
        assert!((grey(&dodged, at(t)) - grey(&plain, at(t))).abs() <= 1, "brightness {t} must not move");
    }
}

#[test]
fn a_different_band_count_picks_a_different_stretch_of_brightness() {
    let plain = shot(&DevelopSettings::default());
    // the middle band of 11 is under a stop wide: just either side of it nothing changes
    let burnt = shot(&with(new_mask(1, Band::new(11, 5), -1.5, 0.0, false)));
    assert!(grey(&burnt, at(0.48)) + 8 < grey(&plain, at(0.48)));
    assert!((grey(&burnt, at(0.3)) - grey(&plain, at(0.3))).abs() <= 1);
    assert!((grey(&burnt, at(0.7)) - grey(&plain, at(0.7))).abs() <= 1);
}

#[test]
fn with_the_brush_only_painted_pixels_in_the_band_change() {
    let mut m = new_mask(1, Band::new(7, 6), -2.0, 0.5, true);
    let plain = shot(&DevelopSettings::default());
    // nothing painted yet: nothing changes
    assert!(shot(&with(m.clone())).data == plain.data, "an empty brush selects nothing");
    // a stroke over the left two thirds of the picture
    if let MaskShape::Brush { strokes } = &mut m.components[1].shape {
        let points = (0..40).flat_map(|i| [0.1, 0.5, 0.9].map(move |y| Point::new(i as f64 / 60.0, y))).collect();
        strokes.push(BrushStroke { points, size: 0.2, feather: 0.0, flow: 100.0, density: 100.0, ..Default::default() });
    }
    let painted = shot(&with(m));
    // the highlight band lies right of the stroke, and what is painted is outside the band: nothing moves
    for t in [0.2, 0.5, 0.7, 0.95] {
        assert!((grey(&painted, at(t)) - grey(&plain, at(t))).abs() <= 1, "brightness {t}");
    }
    // paint the whole picture: the band now changes, the rest still does not
    let mut m = new_mask(1, Band::new(7, 6), -2.0, 0.5, true);
    if let MaskShape::Brush { strokes } = &mut m.components[1].shape {
        let points = (0..60).flat_map(|i| [0.1, 0.5, 0.9].map(move |y| Point::new(i as f64 / 59.0, y))).collect();
        strokes.push(BrushStroke { points, size: 0.4, feather: 0.0, flow: 100.0, density: 100.0, ..Default::default() });
    }
    let everywhere = shot(&with(m));
    assert!(grey(&everywhere, at(0.97)) + 20 < grey(&plain, at(0.97)));
    assert!((grey(&everywhere, at(0.5)) - grey(&plain, at(0.5))).abs() <= 1);
}
