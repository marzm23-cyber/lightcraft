//! A picture to the CLIP image tower's input: the shorter side resized to the model's size (bicubic, with the
//! low-pass a reduction needs), the centre cut to a square, then each channel normalised with CLIP's mean and
//! standard deviation. Written from the published preprocessing of OpenAI's CLIP (resize, centre crop, normalise).

/// CLIP's per-channel mean (R, G, B).
pub const MEAN: [f32; 3] = [0.481_454_66, 0.457_827_5, 0.408_210_73];
/// CLIP's per-channel standard deviation.
pub const STD: [f32; 3] = [0.268_629_54, 0.261_302_58, 0.275_777_11];

/// Pictures longer than this on either side are refused (a corrupt size can't ask for a huge buffer).
const MAX_SIDE: usize = 32_768;

/// Catmull-Rom-style bicubic kernel (a = -0.5), the one CLIP's resize uses.
fn bicubic(x: f32) -> f32 {
    const A: f32 = -0.5;
    let x = x.abs();
    if x < 1.0 {
        ((A + 2.0) * x - (A + 3.0)) * x * x + 1.0
    } else if x < 2.0 {
        (((x - 5.0) * x + 8.0) * x - 4.0) * A
    } else {
        0.0
    }
}

/// For each output index in `from..to` of a resize from `input` to `output` samples: the first input sample it reads
/// and its weights (they sum to 1). A reduction widens the kernel by the reduction factor, so it averages.
fn taps(input: usize, output: usize, from: usize, to: usize) -> Vec<(usize, Vec<f32>)> {
    let scale = input as f32 / output as f32;
    let widen = scale.max(1.0);
    let support = 2.0 * widen;
    (from..to)
        .map(|i| {
            let centre = (i as f32 + 0.5) * scale;
            let lo = ((centre - support + 0.5).floor().max(0.0)) as usize;
            let hi = (((centre + support + 0.5).floor()).max(0.0) as usize).min(input);
            let lo = lo.min(hi.saturating_sub(1));
            let mut w: Vec<f32> = (lo..hi).map(|x| bicubic((x as f32 - centre + 0.5) / widen)).collect();
            let sum: f32 = w.iter().sum();
            if sum.abs() > f32::EPSILON {
                for v in &mut w {
                    *v /= sum;
                }
            } else if let Some(first) = w.first_mut() {
                *first = 1.0;
            }
            (lo, w)
        })
        .collect()
}

/// `rgb`: `width × height` pixels of interleaved sRGB-encoded red, green and blue in `0..=1`. The result is
/// `3 × size × size` values, channel-major, ready for [`crate::tags::ClipModel::embed_image`]. `None` for a picture
/// with no pixels, a size that doesn't match the data, or a side that is absurd.
pub fn prepare(rgb: &[f32], width: usize, height: usize, size: usize) -> Option<Vec<f32>> {
    if width == 0 || height == 0 || size == 0 || width > MAX_SIDE || height > MAX_SIDE || rgb.len() != width.checked_mul(height)?.checked_mul(3)? {
        return None;
    }
    // the shorter side becomes `size`; the longer keeps the proportion and is cut to `size` at the centre
    let (rw, rh) = if width <= height {
        (size, ((height as f64 * size as f64 / width as f64) as usize).max(size))
    } else {
        (((width as f64 * size as f64 / height as f64) as usize).max(size), size)
    };
    let (left, top) = ((rw - size) / 2, (rh - size) / 2);
    let cols = taps(width, rw, left, left + size);
    let rows = taps(height, rh, top, top + size);
    // across first, for every input row, only the columns that stay
    let mut across = vec![0f32; height * size * 3];
    for y in 0..height {
        let line = rgb.get(y * width * 3..(y + 1) * width * 3)?;
        for (x, (first, w)) in cols.iter().enumerate() {
            let mut acc = [0f32; 3];
            for (k, wk) in w.iter().enumerate() {
                let px = line.get((first + k) * 3..(first + k) * 3 + 3)?;
                for c in 0..3 {
                    acc[c] += wk * px[c];
                }
            }
            across.get_mut((y * size + x) * 3..(y * size + x) * 3 + 3)?.copy_from_slice(&acc);
        }
    }
    // then down
    let mut out = vec![0f32; 3 * size * size];
    for (y, (first, w)) in rows.iter().enumerate() {
        for x in 0..size {
            let mut acc = [0f32; 3];
            for (k, wk) in w.iter().enumerate() {
                let px = across.get(((first + k) * size + x) * 3..((first + k) * size + x) * 3 + 3)?;
                for c in 0..3 {
                    acc[c] += wk * px[c];
                }
            }
            for c in 0..3 {
                // (the 8-bit pictures CLIP was trained on were clipped after resizing)
                let v = acc[c].clamp(0.0, 1.0);
                *out.get_mut(c * size * size + y * size + x)? = (v - MEAN[c]) / STD[c];
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(w: usize, h: usize, v: [f32; 3]) -> Vec<f32> {
        (0..w * h).flat_map(|_| v).collect()
    }

    #[test]
    fn a_flat_picture_stays_flat_at_any_size_and_shape() {
        for (w, h) in [(300, 200), (200, 300), (224, 224), (50, 40), (1000, 1000)] {
            let out = prepare(&flat(w, h, [0.5, 0.25, 0.75]), w, h, 32).unwrap();
            assert_eq!(out.len(), 3 * 32 * 32);
            for (c, expect) in [0.5f32, 0.25, 0.75].iter().enumerate() {
                let want = (expect - MEAN[c]) / STD[c];
                let plane = &out[c * 1024..(c + 1) * 1024];
                assert!(plane.iter().all(|v| (v - want).abs() < 1e-3), "{w}x{h} channel {c}");
            }
        }
    }

    #[test]
    fn the_centre_is_kept_and_the_edges_of_the_long_side_are_cut() {
        // 90 x 30, red on the left third, green in the middle, blue on the right: a square of the middle remains
        let (w, h) = (90, 30);
        let mut px = Vec::new();
        for _y in 0..h {
            for x in 0..w {
                px.extend_from_slice(if x < 30 {
                    &[1.0, 0.0, 0.0]
                } else if x < 60 {
                    &[0.0, 1.0, 0.0]
                } else {
                    &[0.0, 0.0, 1.0]
                });
            }
        }
        let out = prepare(&px, w, h, 30).unwrap();
        let green = |i: usize| out[30 * 30 + i] * STD[1] + MEAN[1];
        assert!(green(15 * 30 + 15) > 0.99, "centre is green");
        let red = |i: usize| out[i] * STD[0] + MEAN[0];
        assert!(red(15 * 30 + 15) < 0.01 && red(15 * 30 + 1) < 0.1, "no red inside the cut square");
    }

    #[test]
    fn up_is_up_and_left_is_left() {
        // brighter to the right and lower down
        let (w, h) = (64, 64);
        let px: Vec<f32> = (0..h).flat_map(|y| (0..w).flat_map(move |x| [x as f32 / 63.0, y as f32 / 63.0, 0.0])).collect();
        let out = prepare(&px, w, h, 16).unwrap();
        let red = |x: usize, y: usize| out[y * 16 + x];
        let green = |x: usize, y: usize| out[256 + y * 16 + x];
        assert!(red(15, 8) > red(0, 8) && green(8, 15) > green(8, 0));
        assert!((red(8, 0) - red(8, 15)).abs() < 0.1, "red doesn't change downwards");
    }

    #[test]
    fn nonsense_is_refused_not_trusted() {
        assert!(prepare(&[], 0, 0, 32).is_none());
        assert!(prepare(&[0.0; 5], 2, 2, 32).is_none(), "data doesn't fit the size");
        assert!(prepare(&[0.0; 12], 2, 2, 0).is_none());
        assert!(prepare(&[0.0; 12], usize::MAX, 2, 32).is_none());
    }
}
