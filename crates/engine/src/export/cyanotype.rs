//! Cyanotype negatives (milestone C1): an export that turns the finished picture into a film negative
//! for contact printing, and a step wedge to calibrate the process.
//!
//! The negative is made in four steps. The picture is reduced to grey (Rec. 709 weights on the
//! encoded values), inverted, run through an editable correction curve and, when `mirror` is on,
//! flipped left to right so it can lie emulsion to emulsion on the paper. It is written as a 16-bit
//! greyscale TIFF with no colour profile; print it with colour management off. A border (see
//! [`super::Border`]) is drawn before this runs, so a white margin becomes dense film that keeps
//! the paper unexposed.
//!
//! The curve maps the inverted value (`0` = a white highlight in the photo, `1` = a black shadow) to
//! the value written to the film (`1` = clear film, the most light). The default curve is only a
//! starting guess: every paper, chemistry and lamp is different, so print [`wedge`], read the
//! 21 steps and let [`Cyanotype::calibrated`] build a curve that makes the print as even as the wedge.

use serde::{Deserialize, Serialize};

/// The number of steps of the calibration wedge.
pub const WEDGE_STEPS: usize = 21;

/// The most control points a curve may have.
pub const MAX_POINTS: usize = 64;

/// A mild start: it opens the shadows a little (clear film prints dark very fast) and keeps the
/// highlights dense. Replace it with a calibrated curve.
pub fn default_curve() -> Vec<[f32; 2]> {
    vec![[0.0, 0.0], [0.25, 0.19], [0.5, 0.44], [0.75, 0.74], [1.0, 1.0]]
}

/// Cyanotype negative settings of an export.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Cyanotype {
    /// The name of the process this curve was made for, as a label (for example "Cyanotype").
    pub process: String,
    /// Flip left to right, for printing with the emulsion side against the paper.
    pub mirror: bool,
    /// Control points `[x, y]` of the correction curve, `x` rising from 0 to 1, `y` never falling.
    pub curve: Vec<[f32; 2]>,
}

impl Default for Cyanotype {
    fn default() -> Self {
        Self { process: "Cyanotype".into(), mirror: false, curve: default_curve() }
    }
}

impl Cyanotype {
    /// Why this setting can't be used, if it can't.
    pub fn check(&self) -> Result<(), String> {
        check_curve(&self.curve).map_err(|e| format!("cyanotype.curve: {e}"))?;
        if self.process.len() > 80 || self.process.chars().any(char::is_control) {
            return Err("cyanotype.process must be a short name".into());
        }
        Ok(())
    }

    /// The film value for each of the 65536 inverted input values.
    fn lut(&self) -> Vec<u16> {
        (0..=u16::MAX).map(|i| to_u16(curve_at(&self.curve, f32::from(i) / 65535.0))).collect()
    }

    /// The negative of a grey picture (`gray`, `width * height` values, 0 = black): inverted, put
    /// through the curve and mirrored when asked.
    pub fn negative(&self, width: usize, height: usize, gray: &[u16]) -> Vec<u16> {
        let lut = self.lut();
        let mut out: Vec<u16> = gray.iter().map(|g| lut[usize::from(u16::MAX - g)]).collect();
        if self.mirror && width > 0 {
            for row in out.chunks_mut(width).take(height) {
                row.reverse();
            }
        }
        out
    }

    /// A 21-step wedge of `width × height` pixels through the same curve and mirror. Step 1 is the
    /// white end of the photo's range (the least light, the lightest print) and step 21 the black end.
    pub fn wedge(&self, width: usize, height: usize) -> Vec<u16> {
        let width = width.max(1);
        let row: Vec<u16> = (0..width)
            .map(|x| {
                let step = (x * WEDGE_STEPS / width).min(WEDGE_STEPS - 1);
                u16::MAX - to_u16(step as f32 / (WEDGE_STEPS - 1) as f32)
            })
            .collect();
        let mut out = Vec::with_capacity(width * height);
        for _ in 0..height {
            out.extend_from_slice(&row);
        }
        self.negative(width, height, &out)
    }

    /// A curve that makes the print as even as the wedge. `measured` holds the darkness of each of the
    /// 21 printed steps, step 1 first (any scale, a larger number is a darker print: a reading from a
    /// scan, a meter or an eye on a 0 to 10 scale). The measurements were made with the wedge printed through
    /// `self.curve`; the result replaces it.
    pub fn calibrated(&self, measured: &[f32]) -> Result<Self, String> {
        if measured.len() != WEDGE_STEPS {
            return Err(format!("give {WEDGE_STEPS} readings, one per step; got {}", measured.len()));
        }
        if measured.iter().any(|m| !m.is_finite()) {
            return Err("every reading must be a number".into());
        }
        // darkness per step, 0 for the lightest reading to 1 for the darkest; never falling
        let (lo, hi) = measured.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), m| (lo.min(*m), hi.max(*m)));
        if hi - lo < 0.05 * hi.abs().max(1.0) {
            return Err("the readings hardly differ: the print shows no tonal range to correct".into());
        }
        let mut dark: Vec<f32> = measured.iter().map(|m| (m - lo) / (hi - lo)).collect();
        for i in 1..dark.len() {
            dark[i] = dark[i].max(dark[i - 1]);
        }
        // the light each step got: the old curve at the step's inverted value (step 1 is value 0)
        let given: Vec<f32> = (0..WEDGE_STEPS).map(|i| curve_at(&self.curve, i as f32 / (WEDGE_STEPS - 1) as f32)).collect();
        // invert: the light that gives darkness `t`, for each of the 21 darkness targets
        let curve: Vec<[f32; 2]> = (0..WEDGE_STEPS)
            .map(|k| {
                let t = k as f32 / (WEDGE_STEPS - 1) as f32;
                [t, light_for(&dark, &given, t)]
            })
            .collect();
        let out = Self { curve, ..self.clone() };
        out.check()?;
        Ok(out)
    }
}

/// The light (`given`) at which the print reaches darkness `t`, between the measured steps.
fn light_for(dark: &[f32], given: &[f32], t: f32) -> f32 {
    let Some(last) = dark.len().checked_sub(1) else { return t };
    if t <= dark[0] {
        return given[0];
    }
    for j in 0..last {
        let (d0, d1) = (dark[j], dark[j + 1]);
        if t <= d1 {
            let span = d1 - d0;
            let f = if span > 1e-6 { (t - d0) / span } else { 1.0 };
            return given[j] + (given[j + 1] - given[j]) * f;
        }
    }
    given[last]
}

fn to_u16(v: f32) -> u16 {
    (v.clamp(0.0, 1.0) * 65535.0).round() as u16
}

/// A curve's value at `x`, between its points (straight lines), flat outside them.
pub fn curve_at(points: &[[f32; 2]], x: f32) -> f32 {
    let (Some(first), Some(last)) = (points.first(), points.last()) else { return x };
    if x <= first[0] {
        return first[1];
    }
    if x >= last[0] {
        return last[1];
    }
    for w in points.windows(2) {
        let ([x0, y0], [x1, y1]) = (w[0], w[1]);
        if x <= x1 {
            let span = x1 - x0;
            return if span > 0.0 { y0 + (y1 - y0) * (x - x0) / span } else { y1 };
        }
    }
    last[1]
}

/// Whether `points` make a usable curve: 2 to [`MAX_POINTS`] points inside the unit square, `x`
/// rising from 0 to 1, `y` never falling.
pub fn check_curve(points: &[[f32; 2]]) -> Result<(), String> {
    if points.len() < 2 || points.len() > MAX_POINTS {
        return Err(format!("needs 2 to {MAX_POINTS} points, got {}", points.len()));
    }
    if points.iter().flatten().any(|v| !v.is_finite() || !(0.0..=1.0).contains(v)) {
        return Err("every x and y must be between 0 and 1".into());
    }
    if points[0][0] != 0.0 || points[points.len() - 1][0] != 1.0 {
        return Err("the first point must have x 0 and the last x 1".into());
    }
    if points.windows(2).any(|w| w[1][0] <= w[0][0]) {
        return Err("x must rise from point to point".into());
    }
    if points.windows(2).any(|w| w[1][1] < w[0][1]) {
        return Err("y must not fall: a darker photo never gets more light".into());
    }
    Ok(())
}

/// Grey values of an interleaved 16-bit RGB picture (Rec. 709 weights on the encoded values).
pub fn gray_from_rgb16(rgb: &[u16]) -> Vec<u16> {
    rgb.as_chunks::<3>()
        .0
        .iter()
        .map(|p| to_u16((0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2])) / 65535.0))
        .collect()
}

/// Grey values of an 8-bit RGBA picture.
pub fn gray_from_rgba8(px: &[[u8; 4]]) -> Vec<u16> {
    px.iter().map(|p| to_u16((0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2])) / 255.0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up process: the print gets dark faster than the light given.
    fn print_darkness(light: f32) -> f32 {
        light.clamp(0.0, 1.0).powf(0.55)
    }

    #[test]
    fn a_negative_is_inverted_and_mirrored() {
        let flat = Cyanotype { curve: vec![[0.0, 0.0], [1.0, 1.0]], ..Default::default() };
        // a 3 × 1 picture: black, grey, white
        let gray = [0u16, 32768, 65535];
        let plain = flat.negative(3, 1, &gray);
        assert!(plain[0] > plain[1] && plain[1] > plain[2], "the darker the photo, the clearer the film: {plain:?}");
        assert_eq!((plain[0], plain[2]), (65535, 0));
        let flipped = Cyanotype { mirror: true, ..flat }.negative(3, 1, &gray);
        assert_eq!(flipped, [plain[2], plain[1], plain[0]]);
    }

    #[test]
    fn the_wedge_has_21_even_steps_that_follow_the_curve() {
        let c = Cyanotype::default();
        let (w, h) = (2100, 3);
        let px = c.wedge(w, h);
        assert_eq!(px.len(), w * h);
        let steps: Vec<u16> = (0..WEDGE_STEPS).map(|i| px[i * 100 + 50]).collect();
        assert!(steps.windows(2).all(|p| p[1] >= p[0]), "step 1 is the lightest print, so the densest film: it rises with the step: {steps:?}");
        assert!(steps[0] < 100 && steps[20] > 65000);
        // every pixel of a step is the same
        assert!((0..WEDGE_STEPS).all(|i| px[i * 100..(i + 1) * 100].iter().all(|v| *v == steps[i])));
    }

    #[test]
    fn a_calibrated_curve_evens_out_the_print() {
        let c = Cyanotype::default();
        // print the wedge, "measure" it with the made-up process
        let measured: Vec<f32> = (0..WEDGE_STEPS).map(|i| print_darkness(curve_at(&c.curve, i as f32 / 20.0))).collect();
        let before = (0..=20).map(|i| (print_darkness(curve_at(&c.curve, i as f32 / 20.0)) - i as f32 / 20.0).abs()).fold(0.0f32, f32::max);
        let fixed = c.calibrated(&measured).unwrap();
        let after = (0..=20).map(|i| (print_darkness(curve_at(&fixed.curve, i as f32 / 20.0)) - i as f32 / 20.0).abs()).fold(0.0f32, f32::max);
        assert!(before > 0.1, "the made-up process is uneven to begin with: {before}");
        assert!(after < before / 3.0, "calibration evens it out: {before} -> {after}");
        assert!(check_curve(&fixed.curve).is_ok());
        assert_eq!((fixed.mirror, &fixed.process), (c.mirror, &c.process), "only the curve changes");
    }

    #[test]
    fn readings_that_cannot_be_used_are_refused() {
        let c = Cyanotype::default();
        assert!(c.calibrated(&[1.0; 5]).is_err(), "the wrong count");
        assert!(c.calibrated(&[0.5; WEDGE_STEPS]).is_err(), "no tonal range");
        let mut nan = [0.0f32; WEDGE_STEPS];
        nan[3] = f32::NAN;
        assert!(c.calibrated(&nan).is_err());
    }

    #[test]
    fn curves_that_cannot_be_used_are_refused() {
        assert!(check_curve(&[[0.0, 0.0], [1.0, 1.0]]).is_ok());
        for bad in [
            vec![[0.0, 0.0]],
            vec![[0.1, 0.0], [1.0, 1.0]],
            vec![[0.0, 0.0], [0.9, 1.0]],
            vec![[0.0, 0.0], [0.5, 0.8], [0.5, 0.9], [1.0, 1.0]],
            vec![[0.0, 0.0], [0.5, 0.8], [1.0, 0.7]],
            vec![[0.0, 0.0], [1.0, 1.5]],
            vec![[0.0, 0.0], [f32::NAN, 0.5], [1.0, 1.0]],
        ] {
            assert!(check_curve(&bad).is_err(), "{bad:?}");
        }
    }
}
