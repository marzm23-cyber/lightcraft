use super::*;
use crate::board::{Frame, Preset, Track};

const PAPER: [u16; 3] = [65535, 65535, 65535];

/// A horizontal ramp: column x of `w` has the value `x * 100`.
fn ramp(w: usize, h: usize) -> Image16 {
    let mut rgb = Vec::new();
    for _ in 0..h {
        for x in 0..w {
            rgb.extend_from_slice(&[(x * 20) as u16; 3]);
        }
    }
    Image16 { w, h, rgb }
}

fn at(img: &Image16, x: usize, y: usize) -> u16 {
    img.rgb[(y * img.w + x) * 3]
}

fn carousel(slides: u32) -> Canvas {
    canvas_for(Track::Digital, (0.0, 0.0, SLIDE_W * f64::from(slides), 1350.0), 72.0, 0.0, false)
}

#[test]
fn a_photo_across_two_slides_is_cut_at_the_seam_with_no_gap_or_overlap() {
    let canvas = carousel(2);
    let mut page = blank(&canvas, PAPER).unwrap();
    // a photo from x = 540 to x = 1620 straddles the seam at 1080
    let dest = canvas.rect(540.0, 100.0, 1080.0, 600.0);
    let piece = Piece { image: ramp(1080, 600), dest, crop: [0.0, 0.0, 1.0, 1.0] };
    draw(&mut page, &piece, canvas.live()).unwrap();
    let cut = slices(&page, 2).unwrap();
    assert_eq!(cut.len(), 2);
    assert!(cut.iter().all(|s| s.w == 1080 && s.h == 1350), "every slide is 1080 x 1350");
    // the two slides put side by side are the canvas again: nothing lost, nothing doubled
    for y in [0usize, 150, 400] {
        for x in 0..1080 {
            assert_eq!(at(&cut[0], x, y), at(&page, x, y));
            assert_eq!(at(&cut[1], x, y), at(&page, x + 1080, y));
        }
    }
    // the picture's own ramp continues across the seam by one step
    let (left, right) = (at(&cut[0], 1079, 300), at(&cut[1], 0, 300));
    assert_eq!(right - left, 20, "the neighbouring columns of the photo are neighbours at the seam");
    // and the photo is on both slides
    assert_ne!(at(&cut[0], 1079, 300), PAPER[0]);
    assert_ne!(at(&cut[1], 0, 300), PAPER[0]);
}

#[test]
fn a_canvas_that_does_not_divide_into_slides_is_an_error() {
    let img = ramp(10, 2);
    assert!(slices(&img, 3).is_err());
    assert!(slices(&img, 0).is_err());
    assert_eq!(slices(&img, 5).unwrap().len(), 5);
}

#[test]
fn neighbouring_boxes_never_leave_a_gap_or_overlap_by_rounding() {
    let canvas = canvas_for(Track::Print, (0.0, 0.0, 1100.0, 850.0), 300.0, 0.0, false);
    // two pages meeting at an odd position
    let a = canvas.rect(0.0, 0.0, 333.3, 850.0);
    let b = canvas.rect(333.3, 0.0, 766.7, 850.0);
    assert_eq!(a.x + a.w, b.x);
    assert_eq!(b.x + b.w, canvas.size().0);
}

#[test]
fn a_photo_hanging_over_the_canvas_is_cut_at_the_trim_and_bleed() {
    // 4 x 3 in at 100 ppi with a 0.125 in bleed and marks
    let canvas = canvas_for(Track::Print, (0.0, 0.0, 400.0, 300.0), 100.0, 0.125, true);
    let mut page = blank(&canvas, PAPER).unwrap();
    // a photo that covers the whole frame and hangs 2 in over every side
    let dest = canvas.rect(-200.0, -200.0, 800.0, 700.0);
    draw(&mut page, &Piece { image: ramp(80, 70), dest, crop: [0.0, 0.0, 1.0, 1.0] }, canvas.live()).unwrap();
    let live = canvas.live();
    assert_eq!((canvas.size().0, canvas.size().1), (live.w + 2 * canvas.slug, live.h + 2 * canvas.slug));
    // inside the bleed edge: photo; in the slug: still paper
    let (x, y) = ((live.x + 1) as usize, (live.y + 1) as usize);
    assert_ne!(at(&page, x, y), PAPER[0]);
    assert_eq!(at(&page, (live.x - 1) as usize, y), PAPER[0], "the slug stays paper");
    assert_eq!(at(&page, x, (live.y + live.h) as usize), PAPER[0]);
    // the trim is inside the live area by exactly the bleed
    assert_eq!(live.w, canvas.trim_px().0 + 2 * canvas.bleed);
}

#[test]
fn trim_marks_sit_outside_the_bleed_and_never_touch_the_trim() {
    let canvas = canvas_for(Track::Print, (0.0, 0.0, 400.0, 300.0), 150.0, 0.125, true);
    let mut page = blank(&canvas, PAPER).unwrap();
    let ink = [0u16; 3];
    trim_marks(&mut page, &canvas, 150.0, ink);
    let m = canvas.slug + canvas.bleed;
    let (tw, th) = canvas.trim_px();
    // somewhere left of the top-left corner on the corner's row there is ink, in the slug
    let row = m as usize;
    let inked: Vec<usize> = (0..page.w).filter(|&x| page.rgb[(row * page.w + x) * 3] == 0).collect();
    assert!(!inked.is_empty());
    let inside = |x: usize| (x as i64) >= canvas.slug && (x as i64) < canvas.slug + tw + 2 * canvas.bleed;
    assert!(inked.iter().all(|&x| !inside(x)), "marks stay out of the bleed: {inked:?}");
    // and the trim area itself is untouched
    for y in (m..m + th).step_by(37) {
        for x in (m..m + tw).step_by(41) {
            assert_eq!(at(&page, x as usize, y as usize), PAPER[0]);
        }
    }
}

#[test]
fn a_spread_is_two_pages_that_meet_in_the_middle() {
    let frame = Frame { id: 1, preset: Preset::ZineSpread, name: "Zine".into(), x: 50.0, y: 20.0, w: 1100.0, h: 850.0, slides: 1, margin: [0.0; 4] };
    let [l, r] = pages_of(&frame);
    assert_eq!(l.0 + l.2, r.0);
    assert_eq!(l.2 + r.2, frame.w);
    assert!(is_spread(&frame) && has_own_border(&Frame { preset: Preset::IgBorderPost, ..frame.clone() }));
}

#[test]
fn print_margins_stay_paper_while_a_side_without_one_still_bleeds() {
    let frame =
        Frame { id: 1, preset: Preset::PrintBorder, name: "P".into(), x: 0.0, y: 0.0, w: 400.0, h: 300.0, slides: 1, margin: [20.0, 0.0, 0.0, 30.0] };
    let plain = canvas_for(Track::Print, (0.0, 0.0, 400.0, 300.0), 100.0, 0.125, true);
    let canvas = plain.inside_margins(&frame);
    let (from, to) = (plain.live(), canvas.live());
    assert!(to.x > from.x && to.y > from.y, "the margined sides move in");
    assert_eq!((to.x + to.w, to.y + to.h), (from.x + from.w, from.y + from.h), "the sides without a margin still reach the bleed");
    // a photo bigger than the page leaves the margin as paper
    let mut page = blank(&canvas, PAPER).unwrap();
    let dest = IRect { x: 0, y: 0, w: page.w as i64, h: page.h as i64 };
    draw(&mut page, &Piece { image: ramp(80, 70), dest, crop: [0.0, 0.0, 1.0, 1.0] }, canvas.live()).unwrap();
    let (mx, my) = (to.x as usize, to.y as usize);
    assert_eq!(at(&page, mx - 1, my + 5), PAPER[0], "paper in the left margin");
    assert_eq!(at(&page, mx + 5, my - 1), PAPER[0], "paper in the top margin");
    assert_ne!(at(&page, mx + 5, my + 5), PAPER[0], "photo inside the margins");
    assert_ne!(at(&page, page.w - 1 - canvas.slug as usize, my + 5), PAPER[0], "photo runs to the bleed where there is no margin");
}

#[test]
fn a_spread_page_has_no_margin_along_the_gutter() {
    let frame = Frame {
        id: 1,
        preset: Preset::ZineSpread,
        name: "Z".into(),
        x: 0.0,
        y: 0.0,
        w: 800.0,
        h: 300.0,
        slides: 1,
        margin: [10.0, 30.0, 10.0, 30.0],
    };
    let [left, right] = pages_of(&frame);
    let l = canvas_for(Track::Print, left, 100.0, 0.0, false).inside_margins(&frame);
    let r = canvas_for(Track::Print, right, 100.0, 0.0, false).inside_margins(&frame);
    assert!(l.inset[3] > 0 && l.inset[1] == 0, "left page: outer edge only");
    assert!(r.inset[1] > 0 && r.inset[3] == 0, "right page: outer edge only");
}
