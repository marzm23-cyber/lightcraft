//! Magnetic snap (milestone B2): while a photo is dragged or resized, its edges and centre are pulled onto the lines of
//! the slot edges, frame edges and other photos near them.
//!
//! The maths is pure and works on the position the pointer asks for, not on where the photo was last drawn, so the pull
//! only reaches as far as `reach` and a photo is never held: pull the pointer further than `reach` from a line and the
//! photo is exactly where the pointer puts it. What is saved is always plain coordinates, so a snapped photo is as free
//! as any other on the next drag.

use super::Layer;
use super::slots::slots;

/// The vertical lines (`xs`) and horizontal lines (`ys`) a photo can snap to, board units.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lines {
    pub xs: Vec<f64>,
    pub ys: Vec<f64>,
}

impl Lines {
    fn rect(&mut self, (x, y, w, h): (f64, f64, f64, f64)) {
        self.xs.extend([x, x + w / 2.0, x + w]);
        self.ys.extend([y, y + h / 2.0, y + h]);
    }

    /// The line of `lines` nearest `v` within `reach`: its place and how far it is.
    fn nearest(lines: &[f64], v: f64, reach: f64) -> Option<(f64, f64)> {
        lines.iter().map(|l| (*l, (l - v).abs())).filter(|(_, d)| *d <= reach).min_by(|a, b| a.1.total_cmp(&b.1))
    }
}

/// Every line a photo of the layer can snap to: edges and centres of frames, of their slots, and of the photos other
/// than `skip` (the one being dragged).
pub fn lines(layer: &Layer, skip: Option<u32>) -> Lines {
    let mut out = Lines::default();
    for f in &layer.frames {
        out.rect((f.x, f.y, f.w, f.h));
        for s in slots(f) {
            out.rect((s.x, s.y, s.w, s.h));
        }
    }
    for p in layer.photos.iter().filter(|p| Some(p.id) != skip) {
        out.rect((p.x, p.y, p.w, p.h));
    }
    out
}

/// What a snap did: how far to move the box, and the lines it landed on (to draw as guides).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Snap {
    pub dx: f64,
    pub dy: f64,
    pub x_line: Option<f64>,
    pub y_line: Option<f64>,
}

/// A box `(x, y, w, h)` being moved: its left, middle and right edges find a vertical line within `reach`, its top,
/// middle and bottom a horizontal one; on each axis the nearest of the three wins.
pub fn snap_move(lines: &Lines, (x, y, w, h): (f64, f64, f64, f64), reach: f64) -> Snap {
    let axis = |ls: &[f64], from: f64, len: f64| {
        [from, from + len / 2.0, from + len]
            .into_iter()
            .filter_map(|v| Lines::nearest(ls, v, reach).map(|(line, d)| (line - v, line, d)))
            .min_by(|a, b| a.2.total_cmp(&b.2))
    };
    let sx = axis(&lines.xs, x, w);
    let sy = axis(&lines.ys, y, h);
    Snap { dx: sx.map_or(0.0, |s| s.0), dy: sy.map_or(0.0, |s| s.0), x_line: sx.map(|s| s.1), y_line: sy.map(|s| s.1) }
}

/// A point (the corner being dragged, or the pointer of a crop) pulled onto the nearest vertical and horizontal line
/// within `reach`.
pub fn snap_point(lines: &Lines, (x, y): (f64, f64), reach: f64) -> ((f64, f64), Option<f64>, Option<f64>) {
    let sx = Lines::nearest(&lines.xs, x, reach).map(|s| s.0);
    let sy = Lines::nearest(&lines.ys, y, reach).map(|s| s.0);
    ((sx.unwrap_or(x), sy.unwrap_or(y)), sx, sy)
}

/// A proportion-locked resize: the corner opposite the dragged one stays at `fixed`, the dragged corner is `w` wide and
/// `w / ratio` high from it in the directions `sx` and `sy` (each 1 or -1). The corner's two coordinates look for a
/// line within `reach`; the closer one decides, and the width that puts the corner on it is returned with the guide
/// lines it lies on. `None` when no line is near.
pub fn snap_resize(
    lines: &Lines,
    fixed: (f64, f64),
    (sx, sy): (f64, f64),
    ratio: f64,
    w: f64,
    reach: f64,
) -> Option<(f64, Option<f64>, Option<f64>)> {
    let (cx, cy) = (fixed.0 + sx * w, fixed.1 + sy * w / ratio);
    let by_x = Lines::nearest(&lines.xs, cx, reach).map(|(l, d)| ((l - fixed.0) * sx, l, d));
    let by_y = Lines::nearest(&lines.ys, cy, reach).map(|(l, d)| ((l - fixed.1) * sy * ratio, l, d));
    let (width, x_line, y_line) = match (by_x, by_y) {
        (Some(a), Some(b)) if a.2 <= b.2 => (a.0, Some(a.1), None),
        (Some(_), Some(b)) => (b.0, None, Some(b.1)),
        (Some(a), None) => (a.0, Some(a.1), None),
        (None, Some(b)) => (b.0, None, Some(b.1)),
        (None, None) => return None,
    };
    if !width.is_finite() || width <= 0.0 {
        return None;
    }
    // the other axis may also lie on a line by chance: show it too
    let (nx, ny) = (fixed.0 + sx * width, fixed.1 + sy * width / ratio);
    let on = |ls: &[f64], v: f64| ls.iter().any(|l| (l - v).abs() < 1e-6).then_some(v);
    Some((width, x_line.or_else(|| on(&lines.xs, nx)), y_line.or_else(|| on(&lines.ys, ny))))
}

#[cfg(test)]
mod tests {
    use super::super::{Landing, Preset, Track};
    use super::*;

    fn lines_of(xs: &[f64], ys: &[f64]) -> Lines {
        Lines { xs: xs.to_vec(), ys: ys.to_vec() }
    }

    #[test]
    fn a_box_near_a_line_is_pulled_onto_it_and_one_far_from_it_is_left_alone() {
        let l = lines_of(&[100.0], &[]);
        let near = snap_move(&l, (93.0, 0.0, 50.0, 50.0), 8.0);
        assert_eq!((near.dx, near.x_line), (7.0, Some(100.0)));
        let far = snap_move(&l, (60.0, 0.0, 20.0, 50.0), 8.0);
        assert_eq!((far.dx, far.x_line), (0.0, None), "20 away is out of reach: exactly where the pointer puts it");
    }

    #[test]
    fn the_centre_and_the_right_edge_snap_too_and_the_nearest_wins() {
        let l = lines_of(&[200.0, 160.0], &[]);
        // left edge 130 (70 from 200), centre 155 (5 from 160), right edge 180 (20 from 160)
        let s = snap_move(&l, (130.0, 0.0, 50.0, 10.0), 8.0);
        assert_eq!((s.dx, s.x_line), (5.0, Some(160.0)));
    }

    #[test]
    fn each_axis_snaps_on_its_own() {
        let l = lines_of(&[10.0], &[500.0]);
        let s = snap_move(&l, (12.0, 497.0, 40.0, 40.0), 8.0);
        assert_eq!((s.dx, s.dy), (-2.0, 3.0));
    }

    #[test]
    fn a_resize_lands_the_corner_on_a_line_and_keeps_the_proportions() {
        let l = lines_of(&[1080.0], &[]);
        // fixed corner at the origin, dragged corner to the lower right, 2:1 box asked 1075 wide
        let (w, x, y) = snap_resize(&l, (0.0, 0.0), (1.0, 1.0), 2.0, 1075.0, 8.0).unwrap();
        assert_eq!((w, x, y), (1080.0, Some(1080.0), None));
        assert!(snap_resize(&l, (0.0, 0.0), (1.0, 1.0), 2.0, 900.0, 8.0).is_none(), "out of reach");
    }

    #[test]
    fn a_resize_can_snap_by_the_height_edge() {
        let l = lines_of(&[], &[500.0]);
        // ratio 2: width 996 is 498 high; the line at 500 asks for width 1000
        let (w, _, y) = snap_resize(&l, (0.0, 0.0), (1.0, 1.0), 2.0, 996.0, 8.0).unwrap();
        assert_eq!((w, y), (1000.0, Some(500.0)));
        // dragging up and left (signs -1): fixed corner at (1000, 600)
        let (w, _, _) = snap_resize(&l, (1000.0, 600.0), (-1.0, -1.0), 2.0, 196.0, 8.0).unwrap();
        assert_eq!(w, 200.0, "(600 - 500) * 2");
    }

    #[test]
    fn a_point_snaps_per_axis() {
        let l = lines_of(&[50.0], &[70.0]);
        assert_eq!(snap_point(&l, (53.0, 100.0), 8.0), ((50.0, 100.0), Some(50.0), None));
    }

    #[test]
    fn the_lines_come_from_frames_slots_and_other_photos_but_not_the_dragged_one() {
        let mut layer = Layer::default();
        let f = layer.add_frame(Track::Digital, Preset::IgCarousel, None, Some((0.0, 0.0)), 2, None).unwrap();
        let a = layer.add_photo(Track::Digital, Landing { photo: 1, aspect: 1.0, x: 5000.0, y: 5000.0, frame: None }).unwrap();
        let b = layer.add_photo(Track::Digital, Landing { photo: 2, aspect: 1.0, x: 9000.0, y: 9000.0, frame: None }).unwrap();
        let _ = f;
        let with = lines(&layer, Some(a));
        assert!(with.xs.contains(&1080.0), "the seam between the slides");
        assert!(with.xs.contains(&0.0) && with.xs.contains(&2160.0), "frame edges");
        let pb = layer.photo(b).unwrap();
        assert!(with.xs.contains(&pb.x) && with.ys.contains(&(pb.y + pb.h)), "another photo's edges");
        let pa = layer.photo(a).unwrap();
        assert!(!with.xs.contains(&pa.x), "not the photo being dragged");
    }
}
