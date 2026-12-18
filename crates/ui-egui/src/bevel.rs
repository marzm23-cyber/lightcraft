//! The Classic theme's depth: a one-pixel light edge on the top and left and a dark edge on the
//! bottom and right make a surface look raised; swapped, sunken. No blur, no gradient.

use egui::{Color32, Painter, Rect, Stroke, pos2};

/// Whether a surface stands out of the panel or sits into it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    Raised,
    Sunken,
}

/// The two edge colours of a bevel: the lit one (top, left) and the shaded one (bottom, right).
pub fn edges(depth: Depth) -> (Color32, Color32) {
    let (light, dark) = (Color32::WHITE, Color32::from_rgb(0x80, 0x80, 0x80));
    match depth {
        Depth::Raised => (light, dark),
        Depth::Sunken => (dark, light),
    }
}

/// Draw the bevel just inside `rect`, with a black outline round it when `outline` is set.
pub fn paint(painter: &Painter, rect: Rect, depth: Depth, outline: bool) {
    let rect = if outline {
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, Color32::BLACK), egui::StrokeKind::Inside);
        rect.shrink(1.0)
    } else {
        rect
    };
    let (lit, shaded) = edges(depth);
    let (l, t, r, b) = (rect.left(), rect.top(), rect.right(), rect.bottom());
    painter.line_segment([pos2(l, b - 0.5), pos2(l, t)], Stroke::new(1.0, lit));
    painter.line_segment([pos2(l, t + 0.5), pos2(r, t + 0.5)], Stroke::new(1.0, lit));
    painter.line_segment([pos2(r - 0.5, t), pos2(r - 0.5, b)], Stroke::new(1.0, shaded));
    painter.line_segment([pos2(l, b - 0.5), pos2(r, b - 0.5)], Stroke::new(1.0, shaded));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::button::contrast;

    /// A raised and a sunken surface are mirror images, and the lit edge is clearly lighter than
    /// the shaded one, so depth reads without colour alone being the only cue.
    #[test]
    fn sunken_swaps_the_edges_and_the_edges_differ() {
        let (lit, shaded) = edges(Depth::Raised);
        assert_eq!(edges(Depth::Sunken), (shaded, lit));
        assert!(contrast(lit, shaded) >= 3.0);
    }
}
