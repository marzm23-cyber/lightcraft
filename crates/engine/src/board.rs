//! Boards (milestone B1): an infinite canvas to lay photos out for a post, a carousel, a print or a zine.
//!
//! A board has two tracks, Digital media and Print media, each with its own frames and its own placed photos. A frame is
//! a named rectangle in a preset size (an Instagram carousel of N slides, a border post, a story, a web size, a print
//! with a border, a zine or book spread, or a custom size); a placed photo is a rectangle with its aspect locked that
//! can sit on a frame or anywhere on the board. Nothing here ever locks a photo: every placed photo can be moved,
//! resized, cropped or restacked at any time, whatever is under it.
//!
//! **Units.** Board space is one number line per axis, origin at the top left, y down. A digital track counts pixels
//! (a 1080 × 1350 slide is 1080 × 1350 units). A print track counts [`PRINT_UNITS_PER_INCH`] units to the inch, so an
//! 8 × 10 in frame is 800 × 1000 units; commands that create a print frame take inches.
//!
//! **Where they live.** Boards are a library setting, not catalog records: kept in `boards.json` next to the catalog,
//! written atomically after every change, so the catalog's journal format is untouched (the same way as
//! `locations.json`, see [`crate::locations`]). The file is hostile input: one that does not parse is set aside as
//! `boards.json.corrupt-<time>`, and entries that are not valid (a NaN, a size under [`MIN_SIDE`], a repeated id, past a
//! limit) are left out with a warning.
//!
//! **Undo.** Every board change is an undo step on the board list's own stack ([`Boards::undo`]); the catalog's undo
//! (`edit.undo`) does not see them, and `board.undo` / `board.redo` are the commands.
//!
//! **Slots and snap (B2).** [`slots`] names rectangles on each frame a photo can be sized to (`board.photo.fill`);
//! [`snap`] holds the maths that pulls a dragged photo onto nearby edges and centres. Neither locks anything.
//!
//! Commands: `board.*` (`cmd/board.rs`).

use serde::{Deserialize, Serialize};

pub mod slots;
pub mod snap;

/// The file next to the catalog that holds the boards.
pub const FILE: &str = "boards.json";
/// The file format written; a newer one is read the same way (unknown fields are ignored).
const VERSION: u32 = 1;
/// At most this many boards per library (a file with more keeps the first ones).
pub const MAX_BOARDS: usize = 500;
/// At most this many frames per track of a board.
pub const MAX_FRAMES: usize = 200;
/// At most this many placed photos per track of a board.
pub const MAX_PHOTOS: usize = 2_000;
/// A name is 1…this many characters (after trimming).
pub const MAX_NAME_CHARS: usize = 120;
/// How many board changes `board.undo` goes back.
pub const MAX_UNDO: usize = 200;
/// Board units to the inch on a print track.
pub const PRINT_UNITS_PER_INCH: f64 = 100.0;
/// The smallest side of a frame or a placed photo, in board units.
pub const MIN_SIDE: f64 = 8.0;
/// The largest side of a frame or a placed photo, in board units.
pub const MAX_SIDE: f64 = 200_000.0;
/// No coordinate goes further from the origin than this, in board units.
pub const MAX_COORD: f64 = 1_000_000.0;
/// The most slides an Instagram carousel frame has.
pub const MAX_SLIDES: u32 = 20;
/// The room left between a frame added without a place and the frames before it, in board units.
pub const FRAME_GAP: f64 = 80.0;
/// The longer side of a photo dropped on open board, in board units, on a digital and on a print track (5 in).
const DROP_LONG_SIDE_DIGITAL: f64 = 600.0;
const DROP_LONG_SIDE_PRINT: f64 = 500.0;
/// A duplicate sits this far down and right of what it copies, in board units.
const DUPLICATE_OFFSET: f64 = 40.0;

/// The two sets of frames a board has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Track {
    /// Posts, carousels, stories and web sizes, in pixels.
    #[default]
    Digital,
    /// Prints, zines and books, in inches.
    Print,
}

impl Track {
    pub const ALL: [Track; 2] = [Track::Digital, Track::Print];

    pub fn id(self) -> &'static str {
        match self {
            Track::Digital => "digital",
            Track::Print => "print",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Track::Digital => "Digital media",
            Track::Print => "Print media",
        }
    }

    pub fn parse(text: &str) -> Option<Track> {
        Track::ALL.into_iter().find(|t| t.id().eq_ignore_ascii_case(text.trim()))
    }

    /// Board units per user-facing unit: 1 per pixel, [`PRINT_UNITS_PER_INCH`] per inch.
    pub fn units(self) -> f64 {
        match self {
            Track::Digital => 1.0,
            Track::Print => PRINT_UNITS_PER_INCH,
        }
    }

    /// The name of the user-facing unit.
    pub fn unit_name(self) -> &'static str {
        match self {
            Track::Digital => "px",
            Track::Print => "in",
        }
    }
}

/// What a frame is: its size and which track it belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Preset {
    /// N slides of 1080 × 1350, shown joined in one row.
    IgCarousel,
    /// One 1080 × 1350 post.
    IgBorderPost,
    /// 1080 × 1920.
    Story,
    /// 1920 × 1080.
    Web,
    /// A print with a border: its size is the paper's, in inches (default 8 × 10).
    PrintBorder,
    /// Two letter-half pages side by side, 11 × 8.5 in.
    ZineSpread,
    /// Two 7 × 9 in pages side by side, 14 × 9 in.
    BookSpread,
    /// Any size, in the track's unit.
    Custom,
}

impl Preset {
    pub const ALL: [Preset; 8] = [
        Preset::IgCarousel,
        Preset::IgBorderPost,
        Preset::Story,
        Preset::Web,
        Preset::PrintBorder,
        Preset::ZineSpread,
        Preset::BookSpread,
        Preset::Custom,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Preset::IgCarousel => "igCarousel",
            Preset::IgBorderPost => "igBorderPost",
            Preset::Story => "story",
            Preset::Web => "web",
            Preset::PrintBorder => "printBorder",
            Preset::ZineSpread => "zineSpread",
            Preset::BookSpread => "bookSpread",
            Preset::Custom => "custom",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Preset::IgCarousel => "IG carousel",
            Preset::IgBorderPost => "IG border post",
            Preset::Story => "Story",
            Preset::Web => "Web",
            Preset::PrintBorder => "Print with border",
            Preset::ZineSpread => "Zine spread",
            Preset::BookSpread => "Book spread",
            Preset::Custom => "Custom",
        }
    }

    pub fn parse(text: &str) -> Option<Preset> {
        Preset::ALL.into_iter().find(|p| p.id().eq_ignore_ascii_case(text.trim()))
    }

    /// The track a preset is offered on; `Custom` is on both.
    pub fn on_track(self, track: Track) -> bool {
        match self {
            Preset::IgCarousel | Preset::IgBorderPost | Preset::Story | Preset::Web => track == Track::Digital,
            Preset::PrintBorder | Preset::ZineSpread | Preset::BookSpread => track == Track::Print,
            Preset::Custom => true,
        }
    }

    /// The presets a track offers, in the order its toolbar lists them.
    pub fn for_track(track: Track) -> Vec<Preset> {
        Preset::ALL.into_iter().filter(|p| p.on_track(track)).collect()
    }

    /// Whether the person gives this preset's size (`Custom`, and the paper of a print with a border).
    pub fn has_free_size(self) -> bool {
        matches!(self, Preset::PrintBorder | Preset::Custom)
    }

    /// The size in the track's user-facing unit (px or in), `slides` wide for a carousel; `None` when the preset's size
    /// is free (see [`Preset::has_free_size`]).
    fn fixed_size(self, slides: u32) -> Option<(f64, f64)> {
        match self {
            Preset::IgCarousel => Some((1080.0 * f64::from(slides.clamp(1, MAX_SLIDES)), 1350.0)),
            Preset::IgBorderPost => Some((1080.0, 1350.0)),
            Preset::Story => Some((1080.0, 1920.0)),
            Preset::Web => Some((1920.0, 1080.0)),
            Preset::ZineSpread => Some((11.0, 8.5)),
            Preset::BookSpread => Some((14.0, 9.0)),
            Preset::PrintBorder | Preset::Custom => None,
        }
    }

    /// What a free-size preset starts at when none is given.
    fn default_free_size(self, track: Track) -> (f64, f64) {
        if self == Preset::PrintBorder || track == Track::Print { (8.0, 10.0) } else { (1080.0, 1080.0) }
    }
}

/// A named rectangle in a preset size.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Frame {
    pub id: u32,
    pub preset: Preset,
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// How many slides a carousel has; 1 for any other frame.
    #[serde(default = "one")]
    pub slides: u32,
    /// Margins of a print frame, in board units: top, right, bottom, left. The slots, and so the snap lines, sit inside
    /// them. All zero for any frame without margins (and always on a digital track).
    #[serde(default)]
    pub margin: [f64; 4],
    /// The gutter of a zine or book spread, in board units: the gap down the middle between the two pages, centred on the
    /// fold. The left and right slots, and so the snap lines, stop at its edges. Zero for any other frame.
    #[serde(default)]
    pub gutter: f64,
}

fn one() -> u32 {
    1
}

impl Frame {
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h
    }

    fn valid(&self) -> bool {
        in_range(self.x, self.y, self.w, self.h) && self.slides >= 1 && self.slides <= MAX_SLIDES
    }

    /// Whether the margins are numbers, not negative, and leave at least a fifth of each side.
    pub fn margin_fits(&self) -> bool {
        let [t, r, b, l] = self.margin;
        self.margin.iter().all(|m| m.is_finite() && *m >= 0.0)
            && l + r <= self.w * 0.8
            && t + b <= self.h * 0.8
            && self.gutter.is_finite()
            && self.gutter >= 0.0
            && self.gutter <= (self.w - l - r).max(0.0) / 2.0
    }

    /// The frame inside its margins: x, y, width, height.
    pub fn live(&self) -> (f64, f64, f64, f64) {
        let [t, r, b, l] = self.margin;
        (self.x + l, self.y + t, (self.w - l - r).max(0.0), (self.h - t - b).max(0.0))
    }
}

/// A photo placed on the board: where it is and which part of it shows. The box keeps the photo's own proportions
/// (`aspect`, width over height) and the part that shows ([`Placed::crop`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Placed {
    pub id: u32,
    /// The catalog photo.
    pub photo: u64,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// The photo's own width over height when it was placed.
    pub aspect: f64,
    /// The part of the photo that shows, as fractions of it: left, top, right, bottom.
    #[serde(default = "whole")]
    pub crop: [f64; 4],
}

fn whole() -> [f64; 4] {
    [0.0, 0.0, 1.0, 1.0]
}

fn in_range(x: f64, y: f64, w: f64, h: f64) -> bool {
    let ok = |v: f64| v.is_finite() && v.abs() <= MAX_COORD;
    let side = |v: f64| v.is_finite() && (MIN_SIDE..=MAX_SIDE).contains(&v);
    ok(x) && ok(y) && side(w) && side(h) && ok(x + w) && ok(y + h)
}

impl Placed {
    pub fn centre(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    /// The width and height of the part of the photo that shows, as fractions of the whole photo.
    fn shown(&self) -> (f64, f64) {
        (self.crop[2] - self.crop[0], self.crop[3] - self.crop[1])
    }

    /// Whether the whole photo shows.
    pub fn is_whole(&self) -> bool {
        self.crop == whole()
    }

    /// The box's width over its height: the photo's aspect, adjusted for what is cropped away.
    pub fn box_ratio(&self) -> f64 {
        let (cw, ch) = self.shown();
        self.aspect * cw / ch
    }

    fn valid(&self) -> bool {
        let [l, t, r, b] = self.crop;
        let crop_ok = [l, t, r, b].iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v)) && r - l > 0.001 && b - t > 0.001;
        in_range(self.x, self.y, self.w, self.h) && self.aspect.is_finite() && (0.01..=100.0).contains(&self.aspect) && crop_ok
    }
}

/// How a placed photo moves in the stack of the photos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    ToFront,
    ToBack,
    Forward,
    Backward,
}

impl Order {
    pub fn parse(text: &str) -> Option<Order> {
        match text.trim().to_ascii_lowercase().as_str() {
            "tofront" => Some(Order::ToFront),
            "toback" => Some(Order::ToBack),
            "forward" => Some(Order::Forward),
            "backward" => Some(Order::Backward),
            _ => None,
        }
    }
}

/// Which corner of a photo stays put while it is resized.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Anchor {
    pub fn parse(text: &str) -> Option<Anchor> {
        match text.trim().to_ascii_lowercase().as_str() {
            "tl" | "topleft" => Some(Anchor::TopLeft),
            "tr" | "topright" => Some(Anchor::TopRight),
            "bl" | "bottomleft" => Some(Anchor::BottomLeft),
            "br" | "bottomright" => Some(Anchor::BottomRight),
            _ => None,
        }
    }
}

/// One track's frames and photos. Photos later in the list are in front.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Layer {
    pub frames: Vec<Frame>,
    pub photos: Vec<Placed>,
    #[serde(default)]
    pub next_id: u32,
}

/// Where a photo is dropped on the board.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Landing {
    pub photo: u64,
    pub aspect: f64,
    /// Where the pointer is, in board units: the photo's centre.
    pub x: f64,
    pub y: f64,
    /// The frame it was dropped on, when it was dropped on one.
    pub frame: Option<u32>,
}

impl Layer {
    fn take_id(&mut self) -> u32 {
        // ids start at 1 and never repeat inside a track, even after deletes
        let used = self.frames.iter().map(|f| f.id).chain(self.photos.iter().map(|p| p.id)).max().unwrap_or(0);
        self.next_id = self.next_id.max(used).saturating_add(1);
        self.next_id
    }

    pub fn frame(&self, id: u32) -> Option<&Frame> {
        self.frames.iter().find(|f| f.id == id)
    }

    pub fn photo(&self, id: u32) -> Option<&Placed> {
        self.photos.iter().find(|p| p.id == id)
    }

    fn frame_mut(&mut self, id: u32) -> Result<&mut Frame, String> {
        self.frames.iter_mut().find(|f| f.id == id).ok_or_else(|| format!("no frame {id} on this track"))
    }

    fn photo_mut(&mut self, id: u32) -> Result<&mut Placed, String> {
        self.photos.iter_mut().find(|p| p.id == id).ok_or_else(|| format!("no photo {id} on this track"))
    }

    /// The frontmost frame under a point.
    pub fn frame_at(&self, x: f64, y: f64) -> Option<u32> {
        self.frames.iter().rev().find(|f| f.contains(x, y)).map(|f| f.id)
    }

    /// The frame a placed photo sits on: the frontmost one holding its centre.
    pub fn frame_of(&self, photo: u32) -> Option<u32> {
        let (x, y) = self.photo(photo)?.centre();
        self.frame_at(x, y)
    }

    /// The photos sitting on a frame (their centres inside it), back to front.
    pub fn photos_on(&self, frame: u32) -> Vec<u32> {
        let Some(f) = self.frame(frame) else { return Vec::new() };
        self.photos.iter().filter(|p| f.contains(p.centre().0, p.centre().1)).map(|p| p.id).collect()
    }

    /// The rectangle every frame and photo covers, `(x, y, w, h)`; `None` for an empty track.
    pub fn bounds(&self) -> Option<(f64, f64, f64, f64)> {
        let rects = self.frames.iter().map(|f| (f.x, f.y, f.w, f.h)).chain(self.photos.iter().map(|p| (p.x, p.y, p.w, p.h)));
        let (mut l, mut t, mut r, mut b) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        let mut any = false;
        for (x, y, w, h) in rects {
            any = true;
            (l, t, r, b) = (l.min(x), t.min(y), r.max(x + w), b.max(y + h));
        }
        any.then_some((l, t, r - l, b - t))
    }

    /// Adds a frame. `size` is in the track's unit (px or in) and is read only by a preset with a free size; without
    /// `at` the frame goes to the right of the frames already there.
    pub fn add_frame(
        &mut self,
        track: Track,
        preset: Preset,
        name: Option<&str>,
        at: Option<(f64, f64)>,
        slides: u32,
        size: Option<(f64, f64)>,
    ) -> Result<u32, String> {
        if !preset.on_track(track) {
            return Err(format!("{} is a frame of the other track; switch the board's track first", preset.label()));
        }
        if self.frames.len() >= MAX_FRAMES {
            return Err(format!("a track holds at most {MAX_FRAMES} frames"));
        }
        let (uw, uh) = match preset.fixed_size(slides) {
            Some(s) => s,
            None => size.unwrap_or_else(|| preset.default_free_size(track)),
        };
        let (w, h) = (uw * track.units(), uh * track.units());
        let (x, y) = at.unwrap_or_else(|| self.bounds().map(|(bx, by, bw, _)| (bx + bw + FRAME_GAP, by)).unwrap_or((0.0, 0.0)));
        let frame = Frame {
            id: 0,
            preset,
            name: clean_name(name.unwrap_or(preset.label()))?,
            x,
            y,
            w,
            h,
            slides: if preset == Preset::IgCarousel { slides.clamp(1, MAX_SLIDES) } else { 1 },
            margin: [0.0; 4],
            gutter: 0.0,
        };
        if !frame.valid() {
            return Err("that frame's size or place is out of range".into());
        }
        let id = self.take_id();
        self.frames.push(Frame { id, ..frame });
        Ok(id)
    }

    /// Moves a frame; the photos on it come with it when `with_photos`.
    pub fn move_frame(&mut self, id: u32, x: f64, y: f64, with_photos: bool) -> Result<(), String> {
        let f = self.frame(id).ok_or_else(|| format!("no frame {id} on this track"))?;
        let (dx, dy) = (x - f.x, y - f.y);
        if !in_range(x, y, f.w, f.h) {
            return Err("that place is out of range".into());
        }
        let carried = if with_photos { self.photos_on(id) } else { Vec::new() };
        for pid in &carried {
            let p = self.photo(*pid).ok_or("photo vanished")?;
            if !in_range(p.x + dx, p.y + dy, p.w, p.h) {
                return Err("that place would put a photo out of range".into());
            }
        }
        for p in self.photos.iter_mut().filter(|p| carried.contains(&p.id)) {
            p.x += dx;
            p.y += dy;
        }
        let f = self.frame_mut(id)?;
        f.x = x;
        f.y = y;
        Ok(())
    }

    /// Renames a frame, and changes the slides of a carousel or the size of a frame with a free size (`size` in the
    /// track's unit).
    pub fn set_frame(&mut self, track: Track, id: u32, name: Option<&str>, slides: Option<u32>, size: Option<(f64, f64)>) -> Result<(), String> {
        let mut next = self.frame(id).cloned().ok_or_else(|| format!("no frame {id} on this track"))?;
        if let Some(n) = name {
            next.name = clean_name(n)?;
        }
        if let Some(n) = slides {
            if next.preset != Preset::IgCarousel {
                return Err("only an IG carousel has slides".into());
            }
            next.slides = n.clamp(1, MAX_SLIDES);
            next.w = 1080.0 * f64::from(next.slides);
        }
        if let Some((w, h)) = size {
            if !next.preset.has_free_size() {
                return Err(format!("{} has a fixed size", next.preset.label()));
            }
            next.w = w * track.units();
            next.h = h * track.units();
        }
        if !next.valid() || !next.margin_fits() {
            return Err("that size is out of range".into());
        }
        *self.frame_mut(id)? = next;
        Ok(())
    }

    /// Sets the margins of a print frame (`top`, `right`, `bottom`, `left`, in the track's unit: inches). One undo step
    /// through [`Boards::edit`]. Digital frames have none.
    pub fn set_margin(&mut self, track: Track, id: u32, margin: [f64; 4]) -> Result<(), String> {
        if track != Track::Print {
            return Err("margins are for print frames".into());
        }
        let mut next = self.frame(id).cloned().ok_or_else(|| format!("no frame {id} on this track"))?;
        next.margin = margin.map(|m| m * track.units());
        if !next.margin_fits() {
            return Err("those margins leave too little of the frame (at most 80% of a side)".into());
        }
        *self.frame_mut(id)? = next;
        Ok(())
    }

    /// Sets the gutter of a zine or book spread, in the track's unit (inches). One undo step through [`Boards::edit`].
    pub fn set_gutter(&mut self, track: Track, id: u32, gutter: f64) -> Result<(), String> {
        let mut next = self.frame(id).cloned().ok_or_else(|| format!("no frame {id} on this track"))?;
        if !matches!(next.preset, Preset::ZineSpread | Preset::BookSpread) {
            return Err("a gutter is for zine and book spreads".into());
        }
        next.gutter = gutter * track.units();
        if !next.margin_fits() {
            return Err("that gutter is too wide (at most half the space inside the margins)".into());
        }
        *self.frame_mut(id)? = next;
        Ok(())
    }

    /// Takes a frame off the board; the photos on it stay where they are unless `with_photos`.
    pub fn delete_frame(&mut self, id: u32, with_photos: bool) -> Result<usize, String> {
        let on = if with_photos { self.photos_on(id) } else { Vec::new() };
        let before = self.frames.len();
        self.frames.retain(|f| f.id != id);
        if self.frames.len() == before {
            return Err(format!("no frame {id} on this track"));
        }
        self.photos.retain(|p| !on.contains(&p.id));
        Ok(on.len())
    }

    /// Copies a frame, and the photos on it, to the right of it. Returns the new frame and the new photos.
    pub fn duplicate_frame(&mut self, id: u32) -> Result<(u32, Vec<u32>), String> {
        let f = self.frame(id).cloned().ok_or_else(|| format!("no frame {id} on this track"))?;
        let on = self.photos_on(id);
        if self.frames.len() >= MAX_FRAMES || self.photos.len() + on.len() > MAX_PHOTOS {
            return Err("this track is full".into());
        }
        let dx = f.w + FRAME_GAP;
        let copies: Vec<Placed> = on.iter().filter_map(|pid| self.photo(*pid).cloned()).map(|p| Placed { x: p.x + dx, ..p }).collect();
        if !in_range(f.x + dx, f.y, f.w, f.h) || copies.iter().any(|p| !p.valid()) {
            return Err("the copy would be out of range".into());
        }
        let new = self.take_id();
        self.frames.push(Frame { id: new, x: f.x + dx, name: format!("{} copy", f.name.chars().take(MAX_NAME_CHARS - 5).collect::<String>()), ..f });
        let mut ids = Vec::new();
        for p in copies {
            let id = self.take_id();
            ids.push(id);
            self.photos.push(Placed { id, ..p });
        }
        Ok((new, ids))
    }

    /// Puts a photo on the board. On a frame it is the largest it can be inside that frame, centred where it was
    /// dropped as far as the frame allows; on open board it has a standard size.
    pub fn add_photo(&mut self, track: Track, d: Landing) -> Result<u32, String> {
        if self.photos.len() >= MAX_PHOTOS {
            return Err(format!("a track holds at most {MAX_PHOTOS} photos"));
        }
        if !(d.aspect.is_finite() && (0.01..=100.0).contains(&d.aspect)) {
            return Err("that photo has no usable size".into());
        }
        let frame = match d.frame {
            Some(id) => Some(self.frame(id).cloned().ok_or_else(|| format!("no frame {id} on this track"))?),
            None => None,
        };
        let (w, h) = match &frame {
            Some(f) => fit_inside(d.aspect, f.w, f.h),
            None => {
                let long = if track == Track::Print { DROP_LONG_SIDE_PRINT } else { DROP_LONG_SIDE_DIGITAL };
                if d.aspect >= 1.0 { (long, long / d.aspect) } else { (long * d.aspect, long) }
            }
        };
        let (mut x, mut y) = (d.x - w / 2.0, d.y - h / 2.0);
        if let Some(f) = &frame {
            x = x.clamp(f.x, (f.x + f.w - w).max(f.x));
            y = y.clamp(f.y, (f.y + f.h - h).max(f.y));
        }
        let placed = Placed { id: 0, photo: d.photo, x, y, w, h, aspect: d.aspect, crop: whole() };
        if !placed.valid() {
            return Err("that place is out of range".into());
        }
        let id = self.take_id();
        self.photos.push(Placed { id, ..placed });
        Ok(id)
    }

    /// Moves a photo so its top left is at `x, y`. Whatever is under it, and whatever it was snapped to, it moves.
    pub fn move_photo(&mut self, id: u32, x: f64, y: f64) -> Result<(), String> {
        let p = self.photo_mut(id)?;
        if !in_range(x, y, p.w, p.h) {
            return Err("that place is out of range".into());
        }
        (p.x, p.y) = (x, y);
        Ok(())
    }

    /// Sets a photo's width, keeping its proportions; the `anchor` corner stays where it is.
    pub fn resize_photo(&mut self, id: u32, w: f64, anchor: Anchor) -> Result<(), String> {
        let p = self.photo_mut(id)?;
        if !w.is_finite() {
            return Err("`width` must be a number".into());
        }
        let h = w / p.box_ratio();
        let x = match anchor {
            Anchor::TopLeft | Anchor::BottomLeft => p.x,
            Anchor::TopRight | Anchor::BottomRight => p.x + p.w - w,
        };
        let y = match anchor {
            Anchor::TopLeft | Anchor::TopRight => p.y,
            Anchor::BottomLeft | Anchor::BottomRight => p.y + p.h - h,
        };
        if !in_range(x, y, w, h) {
            return Err("that size is out of range".into());
        }
        (p.x, p.y, p.w, p.h) = (x, y, w, h);
        Ok(())
    }

    /// Crops a photo to the box `x, y, w, h`: what lies inside the box stays at the same scale, what lies outside is
    /// hidden. A box can grow back out to the photo's whole size, never past it (the part of the box beyond the photo
    /// is cut off).
    pub fn crop_photo(&mut self, id: u32, x: f64, y: f64, w: f64, h: f64) -> Result<(), String> {
        let p = self.photo_mut(id)?;
        let (cw, ch) = p.shown();
        // the whole photo's size on the board, and where its top left is
        let (full_w, full_h) = (p.w / cw, p.h / ch);
        let (ox, oy) = (p.x - p.crop[0] * full_w, p.y - p.crop[1] * full_h);
        let l = ((x - ox) / full_w).clamp(0.0, 1.0);
        let t = ((y - oy) / full_h).clamp(0.0, 1.0);
        let r = ((x + w - ox) / full_w).clamp(0.0, 1.0);
        let b = ((y + h - oy) / full_h).clamp(0.0, 1.0);
        let next = Placed { x: ox + l * full_w, y: oy + t * full_h, w: (r - l) * full_w, h: (b - t) * full_h, crop: [l, t, r, b], ..p.clone() };
        if !next.valid() {
            return Err("that crop is out of range or leaves nothing of the photo".into());
        }
        *p = next;
        Ok(())
    }

    /// Shows the whole photo again, at the scale it has now.
    pub fn reset_crop(&mut self, id: u32) -> Result<(), String> {
        let p = self.photo_mut(id)?;
        let (cw, ch) = p.shown();
        let (full_w, full_h) = (p.w / cw, p.h / ch);
        let next = Placed { x: p.x - p.crop[0] * full_w, y: p.y - p.crop[1] * full_h, w: full_w, h: full_h, crop: whole(), ..p.clone() };
        if !next.valid() {
            return Err("the whole photo would be out of range".into());
        }
        *p = next;
        Ok(())
    }

    /// Moves a photo in the stack.
    pub fn stack(&mut self, id: u32, order: Order) -> Result<(), String> {
        let at = self.photos.iter().position(|p| p.id == id).ok_or_else(|| format!("no photo {id} on this track"))?;
        let last = self.photos.len() - 1;
        let to = match order {
            Order::ToFront => last,
            Order::ToBack => 0,
            Order::Forward => (at + 1).min(last),
            Order::Backward => at.saturating_sub(1),
        };
        let p = self.photos.remove(at);
        self.photos.insert(to, p);
        Ok(())
    }

    /// Takes photos off the board; the ones that were there are counted.
    pub fn delete_photos(&mut self, ids: &[u32]) -> usize {
        let before = self.photos.len();
        self.photos.retain(|p| !ids.contains(&p.id));
        before - self.photos.len()
    }

    /// Copies a photo a little down and right of it, in front.
    pub fn duplicate_photo(&mut self, id: u32) -> Result<u32, String> {
        if self.photos.len() >= MAX_PHOTOS {
            return Err(format!("a track holds at most {MAX_PHOTOS} photos"));
        }
        let p = self.photo(id).cloned().ok_or_else(|| format!("no photo {id} on this track"))?;
        let copy = Placed { x: p.x + DUPLICATE_OFFSET, y: p.y + DUPLICATE_OFFSET, ..p };
        if !copy.valid() {
            return Err("the copy would be out of range".into());
        }
        let id = self.take_id();
        self.photos.push(Placed { id, ..copy });
        Ok(id)
    }

    /// Drops what is not valid and repairs ids; returns how many entries were left out.
    fn sanitize(&mut self) -> usize {
        let before = self.frames.len() + self.photos.len();
        let mut seen = std::collections::HashSet::new();
        self.frames.retain(|f| f.id != 0 && f.valid() && seen.insert(f.id));
        self.photos.retain(|p| p.id != 0 && p.valid() && seen.insert(p.id));
        self.frames.truncate(MAX_FRAMES);
        self.photos.truncate(MAX_PHOTOS);
        for f in &mut self.frames {
            f.name = clean_name(&f.name).unwrap_or_else(|_| f.preset.label().to_string());
            if !f.margin_fits() {
                f.margin = [0.0; 4];
                f.gutter = 0.0;
            }
        }
        let used = self.frames.iter().map(|f| f.id).chain(self.photos.iter().map(|p| p.id)).max().unwrap_or(0);
        self.next_id = self.next_id.max(used);
        before - (self.frames.len() + self.photos.len())
    }
}

/// The largest `w × h` of the photo's `aspect` that fits inside `fw × fh`.
pub fn fit_inside(aspect: f64, fw: f64, fh: f64) -> (f64, f64) {
    if fw / fh > aspect { (fh * aspect, fh) } else { (fw, fw / aspect) }
}

/// A trimmed name of 1 to [`MAX_NAME_CHARS`] characters without control characters.
pub fn clean_name(name: &str) -> Result<String, String> {
    let t = name.trim();
    if t.is_empty() {
        return Err("a name can't be empty".into());
    }
    if t.chars().any(char::is_control) {
        return Err("a name can't hold control characters".into());
    }
    Ok(t.chars().take(MAX_NAME_CHARS).collect())
}

/// A board: a name and one layer per track.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Board {
    pub id: u64,
    pub name: String,
    /// The track the board shows.
    #[serde(default)]
    pub track: Track,
    #[serde(default)]
    pub digital: Layer,
    #[serde(default)]
    pub print: Layer,
    /// The album folder the board is filed in (an album's id with `folder` set), or none for the top level. Kept here and
    /// not in the catalog: a folder that no longer exists reads as the top level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<u64>,
}

impl Board {
    pub fn layer(&self, track: Track) -> &Layer {
        match track {
            Track::Digital => &self.digital,
            Track::Print => &self.print,
        }
    }

    pub fn layer_mut(&mut self, track: Track) -> &mut Layer {
        match track {
            Track::Digital => &mut self.digital,
            Track::Print => &mut self.print,
        }
    }

    /// The layer of the track the board shows.
    pub fn active(&self) -> &Layer {
        self.layer(self.track)
    }
}

/// What `board.undo` puts back.
#[derive(Clone, Debug)]
enum Step {
    /// One board's content before a change to it.
    Edit(Board),
    /// The whole list before a board was made or deleted.
    All { boards: Vec<Board>, current: Option<u64> },
}

/// The library's boards, the one open, and the undo steps.
#[derive(Clone, Debug, Default)]
pub struct Boards {
    boards: Vec<Board>,
    current: Option<u64>,
    next_id: u64,
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// The file is out of date with the boards (a write failed): written again by the next change.
    pub dirty: bool,
}

/// `boards.json`.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct BoardsFile {
    pub version: u32,
    pub boards: Vec<Board>,
    pub current: Option<u64>,
    pub next_id: u64,
}

impl Boards {
    /// Reads a file; returns how many boards and entries were left out for not being valid.
    pub fn load(file: BoardsFile) -> (Boards, usize) {
        let mut dropped = file.boards.len().saturating_sub(MAX_BOARDS);
        let mut seen = std::collections::HashSet::new();
        let mut boards = Vec::new();
        for mut b in file.boards.into_iter().take(MAX_BOARDS) {
            match clean_name(&b.name) {
                Ok(n) if b.id != 0 && seen.insert(b.id) => b.name = n,
                _ => {
                    dropped += 1;
                    continue;
                }
            }
            dropped += b.digital.sanitize() + b.print.sanitize();
            boards.push(b);
        }
        let used = boards.iter().map(|b| b.id).max().unwrap_or(0);
        let current = file.current.filter(|c| boards.iter().any(|b| b.id == *c));
        (Boards { boards, current, next_id: file.next_id.max(used), ..Boards::default() }, dropped)
    }

    /// What is written to `boards.json`.
    pub fn to_file(&self) -> Vec<u8> {
        let file = BoardsFile { version: VERSION, boards: self.boards.clone(), current: self.current, next_id: self.next_id };
        serde_json::to_vec_pretty(&file).unwrap_or_default()
    }

    pub fn list(&self) -> &[Board] {
        &self.boards
    }

    pub fn get(&self, id: u64) -> Option<&Board> {
        self.boards.iter().find(|b| b.id == id)
    }

    /// The board that is open.
    pub fn current(&self) -> Option<&Board> {
        self.current.and_then(|id| self.get(id))
    }

    pub fn current_id(&self) -> Option<u64> {
        self.current
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    fn remember(&mut self, step: Step) {
        self.undo.push(step);
        if self.undo.len() > MAX_UNDO {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Makes a board, opens it, and returns its id. An undo step.
    pub fn create(&mut self, name: Option<&str>, track: Track) -> Result<u64, String> {
        if self.boards.len() >= MAX_BOARDS {
            return Err(format!("a library holds at most {MAX_BOARDS} boards"));
        }
        let name = match name {
            Some(n) => clean_name(n)?,
            None => self.free_name("Board"),
        };
        let step = Step::All { boards: self.boards.clone(), current: self.current };
        self.next_id = self.next_id.max(self.boards.iter().map(|b| b.id).max().unwrap_or(0)) + 1;
        let id = self.next_id;
        self.boards.push(Board { id, name, track, digital: Layer::default(), print: Layer::default(), parent: None });
        self.current = Some(id);
        self.remember(step);
        Ok(id)
    }

    /// Files a board just made in a folder, inside the undo step that made it.
    pub fn file_in_place(&mut self, id: u64, parent: Option<u64>) {
        if let Some(b) = self.boards.iter_mut().find(|b| b.id == id) {
            b.parent = parent;
        }
    }

    /// "Board 1", "Board 2"… the first one no board has.
    fn free_name(&self, base: &str) -> String {
        (1..)
            .map(|n| format!("{base} {n}"))
            .find(|name| !self.boards.iter().any(|b| b.name.eq_ignore_ascii_case(name)))
            .unwrap_or_else(|| base.to_string())
    }

    /// Opens a board (not an undo step: what is open is a view, not an edit).
    pub fn open(&mut self, id: u64) -> Result<(), String> {
        if self.get(id).is_none() {
            return Err(format!("no board {id}"));
        }
        self.current = Some(id);
        Ok(())
    }

    /// Deletes a board; the one next to it opens when it was the open one. An undo step.
    pub fn delete(&mut self, id: u64) -> Result<(), String> {
        let at = self.boards.iter().position(|b| b.id == id).ok_or_else(|| format!("no board {id}"))?;
        let step = Step::All { boards: self.boards.clone(), current: self.current };
        self.boards.remove(at);
        if self.current == Some(id) {
            self.current = self.boards.get(at.min(self.boards.len().saturating_sub(1))).map(|b| b.id);
        }
        self.remember(step);
        Ok(())
    }

    /// Changes one board with `edit`; nothing changes when `edit` fails. One undo step.
    pub fn edit<R>(&mut self, id: u64, edit: impl FnOnce(&mut Board) -> Result<R, String>) -> Result<R, String> {
        let at = self.boards.iter().position(|b| b.id == id).ok_or_else(|| format!("no board {id}"))?;
        let mut next = self.boards.get(at).cloned().ok_or_else(|| format!("no board {id}"))?;
        let before = next.clone();
        let out = edit(&mut next)?;
        if next != before {
            if let Some(slot) = self.boards.get_mut(at) {
                *slot = next;
            }
            self.remember(Step::Edit(before));
        }
        Ok(out)
    }

    /// Puts back what `step` holds; returns the step that undoes that.
    fn restore(&mut self, step: Step) -> Option<Step> {
        match step {
            Step::Edit(board) => {
                let slot = self.boards.iter_mut().find(|b| b.id == board.id)?;
                let now = std::mem::replace(slot, board);
                Some(Step::Edit(now))
            }
            Step::All { boards, current } => {
                let now = Step::All { boards: std::mem::replace(&mut self.boards, boards), current: self.current };
                self.current = current.filter(|c| self.boards.iter().any(|b| b.id == *c));
                Some(now)
            }
        }
    }

    /// Goes back one change. Returns whether there was one.
    pub fn undo(&mut self) -> bool {
        let Some(step) = self.undo.pop() else { return false };
        if let Some(inverse) = self.restore(step) {
            self.redo.push(inverse);
        }
        true
    }

    /// Goes forward again after [`Boards::undo`].
    pub fn redo(&mut self) -> bool {
        let Some(step) = self.redo.pop() else { return false };
        if let Some(inverse) = self.restore(step) {
            self.undo.push(inverse);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer_with_frame() -> (Layer, u32) {
        let mut l = Layer::default();
        let f = l.add_frame(Track::Digital, Preset::IgBorderPost, None, Some((0.0, 0.0)), 1, None).unwrap();
        (l, f)
    }

    fn drop_at(photo: u64, aspect: f64, x: f64, y: f64, frame: Option<u32>) -> Landing {
        Landing { photo, aspect, x, y, frame }
    }

    #[test]
    fn a_carousel_is_joined_slides_and_a_print_frame_counts_inches() {
        let mut l = Layer::default();
        let c = l.add_frame(Track::Digital, Preset::IgCarousel, None, None, 3, None).unwrap();
        assert_eq!(l.frame(c).map(|f| (f.w, f.h, f.slides)), Some((3240.0, 1350.0, 3)));
        let mut p = Layer::default();
        let f = p.add_frame(Track::Print, Preset::PrintBorder, None, None, 1, Some((5.0, 7.0))).unwrap();
        assert_eq!(p.frame(f).map(|f| (f.w, f.h)), Some((500.0, 700.0)));
        let z = p.add_frame(Track::Print, Preset::ZineSpread, None, None, 1, None).unwrap();
        assert!(p.frame(z).unwrap().w > p.frame(z).unwrap().h, "a spread is wider than tall");
        assert!(p.add_frame(Track::Print, Preset::Story, None, None, 1, None).is_err(), "a digital preset is not offered on a print track");
    }

    #[test]
    fn frames_added_without_a_place_do_not_overlap() {
        let mut l = Layer::default();
        let a = l.add_frame(Track::Digital, Preset::Story, None, None, 1, None).unwrap();
        let b = l.add_frame(Track::Digital, Preset::Web, None, None, 1, None).unwrap();
        let (fa, fb) = (l.frame(a).unwrap(), l.frame(b).unwrap());
        assert!(fb.x >= fa.x + fa.w, "the second frame starts after the first ends");
    }

    #[test]
    fn a_photo_dropped_on_a_frame_fits_inside_it_and_one_dropped_on_the_board_keeps_its_proportions() {
        let (mut l, f) = layer_with_frame();
        let on = l.add_photo(Track::Digital, drop_at(7, 1.5, 540.0, 675.0, Some(f))).unwrap();
        let p = l.photo(on).unwrap();
        let fr = l.frame(f).unwrap();
        assert!(p.x >= fr.x && p.y >= fr.y && p.x + p.w <= fr.x + fr.w + 1e-9 && p.y + p.h <= fr.y + fr.h + 1e-9, "inside the frame");
        assert!((p.w / p.h - 1.5).abs() < 1e-9);
        let free = l.add_photo(Track::Digital, drop_at(8, 0.5, 5000.0, 5000.0, None)).unwrap();
        let q = l.photo(free).unwrap();
        assert!((q.w / q.h - 0.5).abs() < 1e-9 && (q.x + q.w / 2.0 - 5000.0).abs() < 1e-9, "centred where it was dropped");
        assert_eq!(l.frame_of(on), Some(f));
        assert_eq!(l.frame_of(free), None);
    }

    #[test]
    fn resizing_keeps_the_proportions_and_the_anchor_corner() {
        let (mut l, _) = layer_with_frame();
        let id = l.add_photo(Track::Digital, drop_at(1, 2.0, 500.0, 500.0, None)).unwrap();
        let before = l.photo(id).unwrap().clone();
        l.resize_photo(id, before.w / 2.0, Anchor::BottomRight).unwrap();
        let after = l.photo(id).unwrap().clone();
        assert!((after.w / after.h - 2.0).abs() < 1e-9);
        assert!((after.x + after.w - (before.x + before.w)).abs() < 1e-9 && (after.y + after.h - (before.y + before.h)).abs() < 1e-9);
        assert!(l.resize_photo(id, 0.5, Anchor::TopLeft).is_err(), "too small");
        assert!(l.resize_photo(id, f64::NAN, Anchor::TopLeft).is_err());
        assert_eq!(l.photo(id).map(|p| p.w), Some(after.w), "a refused resize changes nothing");
    }

    #[test]
    fn a_crop_hides_part_of_the_photo_at_the_same_scale_and_can_be_undone_by_resetting() {
        let (mut l, _) = layer_with_frame();
        let id = l.add_photo(Track::Digital, drop_at(1, 1.0, 300.0, 300.0, None)).unwrap();
        let before = l.photo(id).unwrap().clone();
        // shave a quarter off the left and the top
        l.crop_photo(id, before.x + before.w / 4.0, before.y + before.h / 4.0, before.w * 0.75, before.h * 0.75).unwrap();
        let c = l.photo(id).unwrap().clone();
        assert!(c.w < before.w && c.h < before.h && !c.is_whole());
        assert!((c.crop[0] - 0.25).abs() < 1e-9 && (c.crop[1] - 0.25).abs() < 1e-9);
        // the visible pixels did not move: the box's right and bottom edges are where they were
        assert!((c.x + c.w - (before.x + before.w)).abs() < 1e-9);
        // a box bigger than the photo is cut off at the photo's edge
        l.crop_photo(id, before.x - 500.0, before.y - 500.0, before.w + 1000.0, before.h + 1000.0).unwrap();
        let grown = l.photo(id).unwrap();
        assert!(grown.is_whole() && (grown.w - before.w).abs() < 1e-9 && (grown.x - before.x).abs() < 1e-9);
        // and a resize after a crop keeps the cropped proportions
        l.crop_photo(id, before.x, before.y, before.w / 2.0, before.h).unwrap();
        let half = l.photo(id).unwrap().clone();
        l.resize_photo(id, half.w * 2.0, Anchor::TopLeft).unwrap();
        let r = l.photo(id).unwrap();
        assert!((r.w / r.h - half.w / half.h).abs() < 1e-9);
        l.reset_crop(id).unwrap();
        assert!(l.photo(id).unwrap().is_whole());
        assert!(l.crop_photo(id, 0.0, 0.0, 0.0, 0.0).is_err(), "a crop that leaves nothing is refused");
    }

    #[test]
    fn photos_move_wherever_they_are_asked_to_even_over_each_other() {
        let (mut l, f) = layer_with_frame();
        let a = l.add_photo(Track::Digital, drop_at(1, 1.0, 400.0, 400.0, Some(f))).unwrap();
        let b = l.add_photo(Track::Digital, drop_at(2, 1.0, 400.0, 400.0, Some(f))).unwrap();
        l.move_photo(a, 10.0, 10.0).unwrap();
        l.move_photo(b, 10.0, 10.0).unwrap();
        l.move_photo(a, 9_000.0, -4_000.0).unwrap();
        assert_eq!((l.photo(a).map(|p| (p.x, p.y)), l.photo(b).map(|p| (p.x, p.y))), (Some((9_000.0, -4_000.0)), Some((10.0, 10.0))));
        assert!(l.move_photo(a, f64::INFINITY, 0.0).is_err());
    }

    #[test]
    fn moving_a_frame_carries_its_photos_and_deleting_it_leaves_them() {
        let (mut l, f) = layer_with_frame();
        let on = l.add_photo(Track::Digital, drop_at(1, 1.0, 400.0, 400.0, Some(f))).unwrap();
        let off = l.add_photo(Track::Digital, drop_at(2, 1.0, 5000.0, 5000.0, None)).unwrap();
        let (ox, oy) = l.photo(on).map(|p| (p.x, p.y)).unwrap();
        l.move_frame(f, 2000.0, 100.0, true).unwrap();
        let p = l.photo(on).unwrap();
        assert_eq!((p.x - ox, p.y - oy), (2000.0, 100.0));
        assert_eq!(l.photo(off).map(|p| p.x), Some(5000.0 - l.photo(off).unwrap().w / 2.0));
        assert_eq!(l.delete_frame(f, false).unwrap(), 0);
        assert!(l.photo(on).is_some() && l.photo(off).is_some());
        assert!(l.frame(f).is_none());
    }

    #[test]
    fn duplicating_a_frame_copies_its_photos_beside_it() {
        let (mut l, f) = layer_with_frame();
        let on = l.add_photo(Track::Digital, drop_at(5, 1.0, 400.0, 400.0, Some(f))).unwrap();
        let (nf, photos) = l.duplicate_frame(f).unwrap();
        assert_ne!(nf, f);
        assert_eq!(photos.len(), 1);
        let (a, b) = (l.photo(on).unwrap(), l.photo(photos[0]).unwrap());
        assert_eq!(a.photo, b.photo);
        assert!(b.x > a.x + a.w - 1.0, "the copy sits to the right");
        assert_eq!(l.frame_of(photos[0]), Some(nf));
    }

    #[test]
    fn stacking_moves_a_photo_in_front_or_behind() {
        let mut l = Layer::default();
        let ids: Vec<u32> = (0..3).map(|i| l.add_photo(Track::Digital, drop_at(i, 1.0, 100.0, 100.0, None)).unwrap()).collect();
        l.stack(ids[0], Order::ToFront).unwrap();
        assert_eq!(l.photos.iter().map(|p| p.id).collect::<Vec<_>>(), vec![ids[1], ids[2], ids[0]]);
        l.stack(ids[0], Order::Backward).unwrap();
        assert_eq!(l.photos.iter().map(|p| p.id).collect::<Vec<_>>(), vec![ids[1], ids[0], ids[2]]);
        l.stack(ids[2], Order::ToBack).unwrap();
        assert_eq!(l.photos.first().map(|p| p.id), Some(ids[2]));
    }

    #[test]
    fn ids_are_not_reused_after_a_delete() {
        let mut l = Layer::default();
        let a = l.add_photo(Track::Digital, drop_at(1, 1.0, 0.0, 0.0, None)).unwrap();
        l.delete_photos(&[a]);
        let b = l.add_photo(Track::Digital, drop_at(1, 1.0, 0.0, 0.0, None)).unwrap();
        assert_ne!(a, b);
    }

    #[test]
    fn every_change_is_an_undo_step_and_redo_brings_it_back() {
        let mut bs = Boards::default();
        let id = bs.create(Some("Spring"), Track::Digital).unwrap();
        bs.edit(id, |b| b.digital.add_frame(Track::Digital, Preset::Story, None, None, 1, None)).unwrap();
        bs.edit(id, |b| b.digital.add_photo(Track::Digital, drop_at(1, 1.0, 10.0, 10.0, None))).unwrap();
        assert_eq!(bs.get(id).map(|b| (b.digital.frames.len(), b.digital.photos.len())), Some((1, 1)));
        assert!(bs.undo());
        assert_eq!(bs.get(id).map(|b| b.digital.photos.len()), Some(0));
        assert!(bs.undo());
        assert_eq!(bs.get(id).map(|b| b.digital.frames.len()), Some(0));
        assert!(bs.redo() && bs.redo());
        assert_eq!(bs.get(id).map(|b| (b.digital.frames.len(), b.digital.photos.len())), Some((1, 1)));
        assert!(!bs.redo());
        // deleting a board is an undo step too, and undo opens it again
        bs.delete(id).unwrap();
        assert!(bs.list().is_empty() && bs.current().is_none());
        assert!(bs.undo());
        assert_eq!(bs.current().map(|b| b.name.as_str()), Some("Spring"));
    }

    #[test]
    fn a_failed_edit_changes_nothing_and_is_not_an_undo_step() {
        let mut bs = Boards::default();
        let id = bs.create(None, Track::Digital).unwrap();
        let steps = bs.undo.len();
        assert!(bs.edit(id, |b| b.digital.move_photo(99, 0.0, 0.0)).is_err());
        assert_eq!(bs.undo.len(), steps);
    }

    #[test]
    fn a_saved_file_reads_back_the_same_and_a_hostile_one_is_cleaned() {
        let mut bs = Boards::default();
        let id = bs.create(Some("Zine"), Track::Print).unwrap();
        bs.edit(id, |b| {
            let f = b.print.add_frame(Track::Print, Preset::ZineSpread, None, None, 1, None)?;
            b.print.add_photo(Track::Print, drop_at(3, 1.5, 300.0, 300.0, Some(f)))
        })
        .unwrap();
        let file: BoardsFile = serde_json::from_slice(&bs.to_file()).unwrap();
        let (back, dropped) = Boards::load(file);
        assert_eq!(dropped, 0);
        assert_eq!(back.list(), bs.list());
        assert_eq!(back.current_id(), Some(id));

        let hostile = r#"{"version":1,"boards":[
            {"id":1,"name":"ok","digital":{"frames":[{"id":1,"preset":"story","name":"a","x":0,"y":0,"w":1080,"h":1920},
                {"id":1,"preset":"story","name":"repeat","x":0,"y":0,"w":1080,"h":1920},
                {"id":2,"preset":"web","name":"tiny","x":0,"y":0,"w":1,"h":1}],
              "photos":[{"id":3,"photo":1,"x":0,"y":0,"w":100,"h":100,"aspect":1.0,"crop":[0.9,0,0.1,1]}]}},
            {"id":1,"name":"same id"},{"id":2,"name":"   "}],"current":9}"#;
        let (b, dropped) = Boards::load(serde_json::from_str(hostile).unwrap());
        assert_eq!(b.list().len(), 1);
        assert_eq!(dropped, 2 + 3, "two boards and three entries left out");
        assert_eq!(b.current_id(), None, "a current board that is not there is none");
    }
}
