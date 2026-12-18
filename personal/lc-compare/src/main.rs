//! `lc-compare A B`: decode both images, bring them to the same size, convert to CIELAB (D65) and
//! print the mean and 95th-percentile CIEDE2000 between them as one JSON line.
//!
//! Both images are read with their embedded colour profile and compared in sRGB, so a Display P3 file
//! and an sRGB file of the same picture agree. Pixels with a channel at the sRGB gamut edge are still
//! counted: the numbers are for a quick "how far off is the render" check, not a calibration.

use lightcraft_codecs::{DecodeOptions, decode};
use lightcraft_color::{REC2020, SRGB, perceptual::srgb_to_cielab, transfer::linear_to_srgb};
use lightcraft_raster::Rgb32f;
use std::process::ExitCode;

/// Longest edge both images are shrunk to before comparing.
const FIT: u32 = 512;
/// Largest aspect-ratio difference accepted between the two images.
const MAX_ASPECT_DIFF: f64 = 0.02;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [a, b] = match args.as_slice() {
        [a, b] => [a.as_str(), b.as_str()],
        _ => {
            eprintln!("usage: lc-compare <image-a> <image-b>");
            return ExitCode::from(2);
        }
    };
    match run(a, b) {
        Ok(line) => {
            println!("{line}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("lc-compare: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(a: &str, b: &str) -> Result<String, String> {
    let ia = load(a)?;
    let ib = load(b)?;
    let (wa, ha) = (ia.width as f64, ia.height as f64);
    let (wb, hb) = (ib.width as f64, ib.height as f64);
    if ((wa / ha) / (wb / hb) - 1.0).abs() > MAX_ASPECT_DIFF {
        return Err(format!("aspect ratios differ: {}x{} vs {}x{}", ia.width, ia.height, ib.width, ib.height));
    }
    let mut de: Vec<f64> = Vec::with_capacity(ia.width * ia.height);
    for y in 0..ia.height {
        for x in 0..ia.width {
            let bx = ((x as f64 + 0.5) * wb / wa) as usize;
            let by = ((y as f64 + 0.5) * hb / ha) as usize;
            let pa = srgb_to_cielab(ia.get(x, y));
            let pb = srgb_to_cielab(ib.get(bx.min(ib.width - 1), by.min(ib.height - 1)));
            de.push(delta_e_2000(pa, pb));
        }
    }
    if de.is_empty() {
        return Err("empty image".into());
    }
    let mean = de.iter().sum::<f64>() / de.len() as f64;
    de.sort_by(|p, q| p.total_cmp(q));
    let p95 = de[((de.len() - 1) as f64 * 0.95) as usize];
    Ok(format!("{{\"width\":{},\"height\":{},\"mean_de2000\":{:.3},\"p95_de2000\":{:.3}}}", ia.width, ia.height, mean, p95))
}

/// Decode `path` and return sRGB-encoded pixels (0..1), at most `FIT` px on the long edge.
fn load(path: &str) -> Result<Rgb32f, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let d = decode(&bytes, DecodeOptions::fit(FIT, FIT)).map_err(|e| format!("{path}: {e}"))?;
    let mut img = d.to_working();
    let m = REC2020.to_space(&SRGB);
    img.data.iter_mut().for_each(|p| {
        let lin = m.apply_f32(*p);
        *p = lin.map(|v| linear_to_srgb(v.clamp(0.0, 1.0)));
    });
    Ok(img)
}

/// CIEDE2000 (Sharma, Wu, Dalal 2005), kL = kC = kH = 1.
fn delta_e_2000(p: [f32; 3], q: [f32; 3]) -> f64 {
    let [l1, a1, b1] = p.map(f64::from);
    let [l2, a2, b2] = q.map(f64::from);
    let c1 = a1.hypot(b1);
    let c2 = a2.hypot(b2);
    let cm7 = ((c1 + c2) / 2.0).powi(7);
    let g = 0.5 * (1.0 - (cm7 / (cm7 + 25f64.powi(7))).sqrt());
    let (a1p, a2p) = ((1.0 + g) * a1, (1.0 + g) * a2);
    let (c1p, c2p) = (a1p.hypot(b1), a2p.hypot(b2));
    let hue = |b: f64, a: f64| if a == 0.0 && b == 0.0 { 0.0 } else { b.atan2(a).to_degrees().rem_euclid(360.0) };
    let (h1p, h2p) = (hue(b1, a1p), hue(b2, a2p));
    let dl = l2 - l1;
    let dc = c2p - c1p;
    let dh = if c1p * c2p == 0.0 {
        0.0
    } else if (h2p - h1p).abs() <= 180.0 {
        h2p - h1p
    } else if h2p - h1p > 180.0 {
        h2p - h1p - 360.0
    } else {
        h2p - h1p + 360.0
    };
    let dhh = 2.0 * (c1p * c2p).sqrt() * (dh.to_radians() / 2.0).sin();
    let lbar = (l1 + l2) / 2.0;
    let cbar = (c1p + c2p) / 2.0;
    let hbar = if c1p * c2p == 0.0 {
        h1p + h2p
    } else if (h1p - h2p).abs() <= 180.0 {
        (h1p + h2p) / 2.0
    } else if h1p + h2p < 360.0 {
        (h1p + h2p + 360.0) / 2.0
    } else {
        (h1p + h2p - 360.0) / 2.0
    };
    let t = 1.0 - 0.17 * (hbar - 30.0).to_radians().cos() + 0.24 * (2.0 * hbar).to_radians().cos() + 0.32 * (3.0 * hbar + 6.0).to_radians().cos()
        - 0.20 * (4.0 * hbar - 63.0).to_radians().cos();
    let dtheta = 30.0 * (-((hbar - 275.0) / 25.0).powi(2)).exp();
    let cb7 = cbar.powi(7);
    let rc = 2.0 * (cb7 / (cb7 + 25f64.powi(7))).sqrt();
    let sl = 1.0 + 0.015 * (lbar - 50.0).powi(2) / (20.0 + (lbar - 50.0).powi(2)).sqrt();
    let sc = 1.0 + 0.045 * cbar;
    let sh = 1.0 + 0.015 * cbar * t;
    let rt = -(2.0 * dtheta).to_radians().sin() * rc;
    ((dl / sl).powi(2) + (dc / sc).powi(2) + (dhh / sh).powi(2) + rt * (dc / sc) * (dhh / sh)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_colours_have_zero_difference() {
        assert!(delta_e_2000([50.0, 10.0, -20.0], [50.0, 10.0, -20.0]) < 1e-9);
    }

    #[test]
    fn farther_colours_score_higher() {
        let base = [50.0, 0.0, 0.0];
        let near = delta_e_2000(base, [52.0, 1.0, 0.0]);
        let far = delta_e_2000(base, [70.0, 20.0, 10.0]);
        assert!(far > near && near > 0.0);
    }

    #[test]
    fn matches_published_reference_pair() {
        // Sharma et al. 2005, pair 1: dE00 = 2.0425
        let d = delta_e_2000([50.0, 2.6772, -79.7751], [50.0, 0.0, -82.7485]);
        assert!((d - 2.0425).abs() < 1e-3, "{d}");
    }

    #[test]
    fn shifting_one_image_raises_the_score() {
        let same = delta_e_2000(srgb_to_cielab([0.5, 0.5, 0.5]), srgb_to_cielab([0.5, 0.5, 0.5]));
        let shifted = delta_e_2000(srgb_to_cielab([0.5, 0.5, 0.5]), srgb_to_cielab([0.6, 0.5, 0.4]));
        assert!(shifted > same);
    }
}
