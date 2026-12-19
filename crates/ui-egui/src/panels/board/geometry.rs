//! The Board view's maths, apart from the drawing: where board space is on screen (pan and zoom to the cursor, fit
//! all), which handle a press is on, and what a drag of a corner makes of a photo's box. Pure, so the tests need no
//! window.

use egui::{Pos2, Rect, Vec2, vec2};
use lightcraft_engine::board::{Anchor, MIN_SIDE};

/// The smallest and largest zoom: screen points per board unit.
pub const MIN_ZOOM: f32 = 0.01;
pub const MAX_ZOOM: f32 = 8.0;
/// How much of the canvas a fit leaves free around what it shows.
const FIT_MARGIN: f32 = 0.9;

/// Where board space is on the screen: board unit `(0, 0)` is `pan` away from the canvas's top left, and a unit is
/// `zoom` points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub pan: Vec2,
    pub zoom: f32,
}

impl Default for View {
    fn default() -> Self {
        View { pan: Vec2::ZERO, zoom: 0.25 }
    }
}

impl View {
    pub fn to_screen(&self, canvas: Rect, x: f64, y: f64) -> Pos2 {
        canvas.min + self.pan + vec2(x as f32, y as f32) * self.zoom
    }

    pub fn to_board(&self, canvas: Rect, p: Pos2) -> (f64, f64) {
        let v = (p - canvas.min - self.pan) / self.zoom;
        (f64::from(v.x), f64::from(v.y))
    }

    /// A board rectangle `(x, y, w, h)` on the screen.
    pub fn rect(&self, canvas: Rect, (x, y, w, h): (f64, f64, f64, f64)) -> Rect {
        Rect::from_min_size(self.to_screen(canvas, x, y), vec2(w as f32, h as f32) * self.zoom)
    }

    /// Zooms by `factor` keeping the board point under `at` where it is on the screen.
    pub fn zoom_at(&mut self, canvas: Rect, at: Pos2, factor: f32) {
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        let zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        let k = zoom / self.zoom;
        let rel = at - canvas.min;
        self.pan = rel - (rel - self.pan) * k;
        self.zoom = zoom;
    }

    /// Shows `bounds` (`x, y, w, h` in board units) whole, in the middle of the canvas.
    pub fn fit(&mut self, canvas: Rect, (x, y, w, h): (f64, f64, f64, f64)) {
        let (w, h) = ((w as f32).max(1.0), (h as f32).max(1.0));
        let zoom = ((canvas.width() / w).min(canvas.height() / h) * FIT_MARGIN).clamp(MIN_ZOOM, MAX_ZOOM);
        let centre = vec2((x as f32 + w / 2.0) * zoom, (y as f32 + h / 2.0) * zoom);
        self.zoom = zoom;
        self.pan = canvas.size() / 2.0 - centre;
    }
}

/// A corner of a photo's box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Corner {
    pub const ALL: [Corner; 4] = [Corner::TopLeft, Corner::TopRight, Corner::BottomLeft, Corner::BottomRight];

    /// Where the corner is on a screen rectangle.
    pub fn of(self, r: Rect) -> Pos2 {
        match self {
            Corner::TopLeft => r.left_top(),
            Corner::TopRight => r.right_top(),
            Corner::BottomLeft => r.left_bottom(),
            Corner::BottomRight => r.right_bottom(),
        }
    }

    /// The corner across from this one: the one that stays put while this one is dragged.
    pub fn opposite(self) -> Corner {
        match self {
            Corner::TopLeft => Corner::BottomRight,
            Corner::TopRight => Corner::BottomLeft,
            Corner::BottomLeft => Corner::TopRight,
            Corner::BottomRight => Corner::TopLeft,
        }
    }

    pub fn anchor(self) -> Anchor {
        match self {
            Corner::TopLeft => Anchor::TopLeft,
            Corner::TopRight => Anchor::TopRight,
            Corner::BottomLeft => Anchor::BottomLeft,
            Corner::BottomRight => Anchor::BottomRight,
        }
    }
}

/// The corner of `r` whose handle (a square `reach` points to each side) holds `p`; the nearest when two overlap.
pub fn corner_at(r: Rect, p: Pos2, reach: f32) -> Option<Corner> {
    Corner::ALL
        .into_iter()
        .map(|c| (c, c.of(r).distance(p)))
        .filter(|(c, _)| {
            let q = c.of(r);
            (q.x - p.x).abs() <= reach && (q.y - p.y).abs() <= reach
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(c, _)| c)
}

/// The corner of the box `(x, y, w, h)` that stays put while `dragged` is dragged: the one across from it.
pub fn fixed_point((x, y, w, h): (f64, f64, f64, f64), dragged: Corner) -> (f64, f64) {
    match dragged.opposite() {
        Corner::TopLeft => (x, y),
        Corner::TopRight => (x + w, y),
        Corner::BottomLeft => (x, y + h),
        Corner::BottomRight => (x + w, y + h),
    }
}

/// Which way the dragged `corner` lies from the fixed one on each axis: `1` for right or below, `-1` for left or above.
pub fn signs(corner: Corner) -> (f64, f64) {
    match corner {
        Corner::TopLeft => (-1.0, -1.0),
        Corner::TopRight => (1.0, -1.0),
        Corner::BottomLeft => (-1.0, 1.0),
        Corner::BottomRight => (1.0, 1.0),
    }
}

/// The width a photo takes when `corner` of its box `(x, y, w, h)` is dragged to the board point `to`, the proportions
/// (`ratio`: width over height) kept: whichever of the pointer's two distances from the fixed corner asks for the larger
/// box rules, so the box follows the pointer on a diagonal and grows when it is pulled out on either axis.
pub fn locked_width((x, y, w, h): (f64, f64, f64, f64), corner: Corner, to: (f64, f64), ratio: f64) -> f64 {
    let (ax, ay) = match corner.opposite() {
        Corner::TopLeft => (x, y),
        Corner::TopRight => (x + w, y),
        Corner::BottomLeft => (x, y + h),
        Corner::BottomRight => (x + w, y + h),
    };
    // the pointer only counts on the far side of the fixed corner: past it, the box is as small as it goes
    let (dx, dy) = match corner {
        Corner::TopLeft => (ax - to.0, ay - to.1),
        Corner::TopRight => (to.0 - ax, ay - to.1),
        Corner::BottomLeft => (ax - to.0, to.1 - ay),
        Corner::BottomRight => (to.0 - ax, to.1 - ay),
    };
    dx.max(dy * ratio).max(MIN_SIDE)
}

/// The box `(x, y, w, h)` between the fixed corner of `start` and the board point `to`: what a Shift-drag of `corner`
/// asks to crop to.
pub fn free_box((x, y, w, h): (f64, f64, f64, f64), corner: Corner, to: (f64, f64)) -> (f64, f64, f64, f64) {
    let (ax, ay) = match corner.opposite() {
        Corner::TopLeft => (x, y),
        Corner::TopRight => (x + w, y),
        Corner::BottomLeft => (x, y + h),
        Corner::BottomRight => (x + w, y + h),
    };
    let (l, r) = (ax.min(to.0), ax.max(to.0));
    let (t, b) = (ay.min(to.1), ay.max(to.1));
    (l, t, (r - l).max(MIN_SIDE), (b - t).max(MIN_SIDE))
}

/// Where the top left of a dragged photo is: its place at the press, moved as far as the pointer went from `from` to `to`.
pub fn moved_by(origin: (f64, f64), from: (f64, f64), to: (f64, f64)) -> (f64, f64) {
    (origin.0 + to.0 - from.0, origin.1 + to.1 - from.1)
}

/// A rectangle of `size` points around `at`, for a handle.
pub fn handle_rect(at: Pos2, size: f32) -> Rect {
    Rect::from_center_size(at, vec2(size, size))
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    fn canvas() -> Rect {
        Rect::from_min_size(pos2(100.0, 50.0), vec2(800.0, 600.0))
    }

    #[test]
    fn zooming_keeps_the_point_under_the_pointer_still() {
        let mut v = View::default();
        let at = pos2(420.0, 300.0);
        let before = v.to_board(canvas(), at);
        for factor in [1.5, 0.8, 3.0, 0.1] {
            v.zoom_at(canvas(), at, factor);
            let now = v.to_board(canvas(), at);
            assert!((now.0 - before.0).abs() < 1e-2 && (now.1 - before.1).abs() < 1e-2, "{now:?} vs {before:?}");
        }
        v.zoom_at(canvas(), at, 1e9);
        assert_eq!(v.zoom, MAX_ZOOM);
        v.zoom_at(canvas(), at, 1e-9);
        assert_eq!(v.zoom, MIN_ZOOM);
    }

    #[test]
    fn a_fit_shows_everything_inside_the_canvas() {
        let mut v = View::default();
        let b = (-500.0, 200.0, 6000.0, 1350.0);
        v.fit(canvas(), b);
        let r = v.rect(canvas(), b);
        assert!(canvas().contains_rect(r), "{r:?} inside {:?}", canvas());
        assert!((r.center() - canvas().center()).length() < 1.0, "in the middle");
    }

    #[test]
    fn screen_and_board_round_trip() {
        let v = View { pan: vec2(-30.0, 12.0), zoom: 0.37 };
        let p = v.to_screen(canvas(), 1234.0, -987.0);
        let b = v.to_board(canvas(), p);
        assert!((b.0 - 1234.0).abs() < 0.01 && (b.1 + 987.0).abs() < 0.01);
    }

    #[test]
    fn a_corner_is_found_only_near_it() {
        let r = Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 60.0));
        assert_eq!(corner_at(r, pos2(98.0, 58.0), 6.0), Some(Corner::BottomRight));
        assert_eq!(corner_at(r, pos2(3.0, 2.0), 6.0), Some(Corner::TopLeft));
        assert_eq!(corner_at(r, pos2(50.0, 30.0), 6.0), None);
    }

    #[test]
    fn dragging_a_corner_out_grows_the_box_and_keeps_the_far_corner() {
        let start = (100.0, 100.0, 200.0, 100.0);
        let ratio = 2.0;
        let w = locked_width(start, Corner::BottomRight, (500.0, 400.0), ratio);
        assert!(w > 200.0, "pulled out");
        // pulled in past the fixed corner it is as small as it goes, never negative or flipped
        assert_eq!(locked_width(start, Corner::BottomRight, (0.0, 0.0), ratio), MIN_SIDE);
        // top left: the fixed corner is the bottom right
        assert!(locked_width(start, Corner::TopLeft, (0.0, 0.0), ratio) > 200.0);
        assert_eq!(locked_width(start, Corner::TopLeft, (900.0, 900.0), ratio), MIN_SIDE);
    }

    #[test]
    fn the_fixed_point_and_the_signs_agree_on_which_corner_is_dragged() {
        let r = (100.0, 100.0, 200.0, 100.0);
        for c in Corner::ALL {
            let (fx, fy) = fixed_point(r, c);
            let (sx, sy) = signs(c);
            let moving = (fx + sx * r.2, fy + sy * r.3);
            let at = c.of(Rect::from_min_size(pos2(100.0, 100.0), vec2(200.0, 100.0)));
            assert_eq!(moving, (f64::from(at.x), f64::from(at.y)), "{c:?}");
        }
    }

    #[test]
    fn a_shift_drag_makes_the_box_between_the_fixed_corner_and_the_pointer() {
        let start = (100.0, 100.0, 200.0, 100.0);
        let b = free_box(start, Corner::BottomRight, (250.0, 140.0));
        assert_eq!(b, (100.0, 100.0, 150.0, 40.0));
        let flipped = free_box(start, Corner::BottomRight, (50.0, 60.0));
        assert!(flipped.2 >= MIN_SIDE && flipped.3 >= MIN_SIDE && flipped.0 <= 100.0);
    }
}
