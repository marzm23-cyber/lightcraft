//! The Classic theme's icons: one-bit pixel pictures on a 24 x 24 grid, drawn in the icon's own colour.
//!
//! The pictures are derived from Pixelarticons by Gerrit Halfmann (MIT licence; the copyright line and
//! licence text are in `NOTICE`, and the row in `assets/ATTRIBUTION.md`). Each row of a picture is a number whose
//! bits, left to right from bit 23, are its pixels. Icons without a picture here keep the vector drawing.

use egui::{Color32, Painter, Rect, pos2, vec2};

use crate::icons::Icon;

type Picture = [u32; 24];

// pixelarticons `folder`
const FOLDER: Picture = [
    0x000000, 0x000000, 0x000000, 0x000000, 0x0fc000, 0x0fc000, 0x303ff0, 0x303ff0, 0x30000c, 0x30000c, 0x30000c, 0x30000c, 0x30000c, 0x30000c,
    0x30000c, 0x30000c, 0x30000c, 0x30000c, 0x0ffff0, 0x0ffff0, 0x000000, 0x000000, 0x000000, 0x000000,
];

// pixelarticons `search`
const SEARCH: Picture = [
    0x000000, 0x000000, 0x03fc00, 0x03fc00, 0x0c0300, 0x0c0300, 0x3000c0, 0x3000c0, 0x3000c0, 0x3000c0, 0x3000c0, 0x3000c0, 0x3000c0, 0x3000c0,
    0x0c0300, 0x0c0300, 0x03fcc0, 0x03fcc0, 0x000030, 0x000030, 0x00000c, 0x00000c, 0x000000, 0x000000,
];

// pixelarticons `sliders`
const SLIDERS: Picture = [
    0x000000, 0x000000, 0x000000, 0x000000, 0x061860, 0x061860, 0x067e60, 0x067e60, 0x060060, 0x060060, 0x001860, 0x001860, 0x3f1860, 0x3f1860,
    0x061800, 0x061800, 0x0618fc, 0x0618fc, 0x061860, 0x061860, 0x000000, 0x000000, 0x000000, 0x000000,
];

// pixelarticons `settings-cog`
const SETTINGS_COG: Picture = [
    0x007e00, 0x007e00, 0x3e667c, 0x3e667c, 0x31e78c, 0x31e78c, 0x30000c, 0x0c0030, 0x0c3c30, 0xfc3c3f, 0xfcc33f, 0xc0c303, 0xc0c303, 0xfcc33f,
    0xfc3c3f, 0x0c3c30, 0x0c0030, 0x30000c, 0x31e78c, 0x31e78c, 0x3e667c, 0x3e667c, 0x007e00, 0x007e00,
];

// pixelarticons `trash`
const TRASH: Picture = [
    0x000000, 0x000000, 0x007e00, 0x007e00, 0x018180, 0x018180, 0x3ffffc, 0x3ffffc, 0x0c0030, 0x0c0030, 0x0c0030, 0x0c0030, 0x0c0030, 0x0c0030,
    0x0c0030, 0x0c0030, 0x0c0030, 0x0c0030, 0x0c0030, 0x0c0030, 0x03ffc0, 0x03ffc0, 0x000000, 0x000000,
];

// pixelarticons `close`
const CLOSE: Picture = [
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x060060, 0x060060, 0x018180, 0x018180, 0x006600, 0x006600, 0x001800, 0x001800, 0x006600,
    0x006600, 0x018180, 0x018180, 0x060060, 0x060060, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
];

// pixelarticons `check`
const CHECK: Picture = [
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000030, 0x000030, 0x0000c0, 0x0000c0, 0x000300, 0x000300, 0x0c0c00, 0x0c0c00,
    0x033000, 0x033000, 0x00c000, 0x00c000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
];

// pixelarticons `plus`
const PLUS: Picture = [
    0x000000, 0x000000, 0x000000, 0x000000, 0x001800, 0x001800, 0x001800, 0x001800, 0x001800, 0x001800, 0x001800, 0x0ffff0, 0x0ffff0, 0x001800,
    0x001800, 0x001800, 0x001800, 0x001800, 0x001800, 0x001800, 0x000000, 0x000000, 0x000000, 0x000000,
];

// pixelarticons `minus`
const MINUS: Picture = [
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x0ffff0, 0x0ffff0, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
];

// pixelarticons `clock`
const CLOCK: Picture = [
    0x000000, 0x000000, 0x03ffc0, 0x03ffc0, 0x0c0030, 0x0c0030, 0x30180c, 0x30180c, 0x30180c, 0x30180c, 0x30180c, 0x30180c, 0x30180c, 0x30060c,
    0x30060c, 0x30018c, 0x30018c, 0x30000c, 0x0c0030, 0x0c0030, 0x03ffc0, 0x03ffc0, 0x000000, 0x000000,
];

// pixelarticons `calendar`
const CALENDAR: Picture = [
    0x000000, 0x000000, 0x018180, 0x018180, 0x07ffe0, 0x07ffe0, 0x180018, 0x180018, 0x1ffff8, 0x1ffff8, 0x180018, 0x180018, 0x180018, 0x180018,
    0x180018, 0x180018, 0x180018, 0x180018, 0x180018, 0x180018, 0x07ffe0, 0x07ffe0, 0x000000, 0x000000,
];

// pixelarticons `info-box`
const INFO_BOX: Picture = [
    0x000000, 0x000000, 0x0ffff0, 0x0ffff0, 0x30000c, 0x30000c, 0x30000c, 0x30180c, 0x30180c, 0x30000c, 0x30000c, 0x30180c, 0x30180c, 0x30180c,
    0x30180c, 0x30180c, 0x30180c, 0x30000c, 0x30000c, 0x30000c, 0x0ffff0, 0x0ffff0, 0x000000, 0x000000,
];

// pixelarticons `pencil`
const PENCIL: Picture = [
    0x000000, 0x000000, 0x000300, 0x000300, 0x000cc0, 0x000cc0, 0x003330, 0x003330, 0x00c0cc, 0x00c0cc, 0x030c30, 0x030c30, 0x0c30c0, 0x0c30c0,
    0x30c300, 0x30c300, 0x3c0c00, 0x3c0c00, 0x3f3000, 0x3f3000, 0x3fc000, 0x3fc000, 0x000000, 0x000000,
];

// pixelarticons `image`
const IMAGE: Picture = [
    0x000000, 0x000000, 0x0ffff0, 0x0ffff0, 0x30000c, 0x30000c, 0x30c00c, 0x30c00c, 0x33300c, 0x33300c, 0x30c00c, 0x30c00c, 0x3000cc, 0x3000cc,
    0x30333c, 0x30333c, 0x30cc0c, 0x30cc0c, 0x33030c, 0x33030c, 0x0ffff0, 0x0ffff0, 0x000000, 0x000000,
];

// pixelarticons `video`
const VIDEO: Picture = [
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x0fff00, 0x0fff00, 0x3000cc, 0x3000cc, 0x3000fc, 0x3000fc, 0x3000fc, 0x3000fc, 0x3000fc,
    0x3000fc, 0x3000cc, 0x3000cc, 0x0fff00, 0x0fff00, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
];

// pixelarticons `heart`
const HEART: Picture = [
    0x000000, 0x000000, 0x0781e0, 0x0781e0, 0x186618, 0x186618, 0x601806, 0x601806, 0x600006, 0x600006, 0x600006, 0x600006, 0x180018, 0x180018,
    0x060060, 0x060060, 0x018180, 0x018180, 0x006600, 0x006600, 0x001800, 0x001800, 0x000000, 0x000000,
];

// pixelarticons `star`
const STAR: Picture = [
    0x000000, 0x001800, 0x001800, 0x006600, 0x006600, 0x006600, 0x006600, 0x7f81fe, 0x7f81fe, 0x600006, 0x600006, 0x180018, 0x180018, 0x060060,
    0x060060, 0x060060, 0x183c18, 0x183c18, 0x18c318, 0x18c318, 0x1f00f8, 0x1f00f8, 0x000000, 0x000000,
];

// pixelarticons `bookmark`
const BOOKMARK: Picture = [
    0x000000, 0x000000, 0x03ffc0, 0x03ffc0, 0x0c0030, 0x0c0030, 0x0c0030, 0x0c0030, 0x0c0030, 0x0c0030, 0x0c0030, 0x0c0030, 0x0c0030, 0x0c0030,
    0x0c0030, 0x0c0030, 0x0c3c30, 0x0c3c30, 0x0cc330, 0x0cc330, 0x0f00f0, 0x0f00f0, 0x000000, 0x000000,
];

// pixelarticons `monitor`
const MONITOR: Picture = [
    0x000000, 0x000000, 0x0ffff0, 0x0ffff0, 0x30000c, 0x30000c, 0x30000c, 0x30000c, 0x30000c, 0x30000c, 0x30000c, 0x30000c, 0x30000c, 0x30000c,
    0x30000c, 0x30000c, 0x0ffff0, 0x0ffff0, 0x001800, 0x001800, 0x00ff00, 0x00ff00, 0x000000, 0x000000,
];

// pixelarticons `sun`
const SUN: Picture = [
    0x000000, 0x000000, 0x001800, 0x001800, 0x001800, 0x060060, 0x060060, 0x007e00, 0x007e00, 0x018180, 0x018180, 0x39819c, 0x39819c, 0x018180,
    0x018180, 0x007e00, 0x007e00, 0x060060, 0x060060, 0x001800, 0x001800, 0x001800, 0x000000, 0x000000,
];

// pixelarticons `moon`
const MOON: Picture = [
    0x000000, 0x000000, 0x03fc00, 0x03fc00, 0x0c3000, 0x0c3000, 0x30c000, 0x30c000, 0x30c000, 0x30c000, 0x30c00c, 0x30c00c, 0x30303c, 0x30303c,
    0x300fcc, 0x300fcc, 0x0c000c, 0x0c000c, 0x030030, 0x030030, 0x00ffc0, 0x00ffc0, 0x000000, 0x000000,
];

// pixelarticons `map-pin`
const MAP_PIN: Picture = [
    0x000000, 0x000000, 0x01ff80, 0x01ff80, 0x060060, 0x060060, 0x183c18, 0x183c18, 0x18c318, 0x18c318, 0x18c318, 0x18c318, 0x183c18, 0x183c18,
    0x060060, 0x060060, 0x060060, 0x018180, 0x018180, 0x006600, 0x006600, 0x001800, 0x001800, 0x000000,
];

// pixelarticons `eye`
const EYE: Picture = [
    0x000000, 0x000000, 0x000000, 0x000000, 0x00ff00, 0x00ff00, 0x0f00f0, 0x0f00f0, 0x303c0c, 0x303c0c, 0xc0f303, 0xc0f303, 0xc0ff03, 0xc0ff03,
    0x303c0c, 0x303c0c, 0x0f00f0, 0x0f00f0, 0x00ff00, 0x00ff00, 0x000000, 0x000000, 0x000000, 0x000000,
];

// pixelarticons `share`
const SHARE: Picture = [
    0x000000, 0x000000, 0x001800, 0x001800, 0x007e00, 0x007e00, 0x01ff80, 0x01ff80, 0x001800, 0x001800, 0x001800, 0x001800, 0x0f99f0, 0x0f99f0,
    0x30180c, 0x30180c, 0x30180c, 0x30180c, 0x30000c, 0x30000c, 0x0ffff0, 0x0ffff0, 0x000000, 0x000000,
];

// pixelarticons `arrow-left`
const ARROW_LEFT: Picture = [
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x003000, 0x003000, 0x00f000, 0x00f000, 0x03f000, 0x03f000, 0x0ffff0, 0x0ffff0, 0x03f000,
    0x03f000, 0x00f000, 0x00f000, 0x003000, 0x003000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
];

// pixelarticons `arrow-right`
const ARROW_RIGHT: Picture = [
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000c00, 0x000c00, 0x000f00, 0x000f00, 0x000fc0, 0x000fc0, 0x0ffff0, 0x0ffff0, 0x000fc0,
    0x000fc0, 0x000f00, 0x000f00, 0x000c00, 0x000c00, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
];

// pixelarticons `chevron-down`
const CHEVRON_DOWN: Picture = [
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x060060, 0x060060, 0x018180, 0x018180, 0x006600, 0x006600,
    0x001800, 0x001800, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
];

// pixelarticons `chevron-up`
const CHEVRON_UP: Picture = [
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x001800, 0x001800, 0x006600, 0x006600, 0x018180, 0x018180,
    0x060060, 0x060060, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
];

// pixelarticons `chevron-left`
const CHEVRON_LEFT: Picture = [
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000300, 0x000300, 0x000c00, 0x000c00, 0x003000, 0x003000, 0x00c000, 0x00c000, 0x003000,
    0x003000, 0x000c00, 0x000c00, 0x000300, 0x000300, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
];

// pixelarticons `chevron-right`
const CHEVRON_RIGHT: Picture = [
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x00c000, 0x00c000, 0x003000, 0x003000, 0x000c00, 0x000c00, 0x000300, 0x000300, 0x000c00,
    0x000c00, 0x003000, 0x003000, 0x00c000, 0x00c000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
];

// pixelarticons `crop`
const CROP: Picture = [
    0x000000, 0x000000, 0x030000, 0x030000, 0x030000, 0x030000, 0x3fff00, 0x3fff00, 0x0000c0, 0x0000c0, 0x0300c0, 0x0300c0, 0x0300c0, 0x0300c0,
    0x0300c0, 0x0300c0, 0x00fcfc, 0x00fcfc, 0x0000c0, 0x0000c0, 0x0000c0, 0x0000c0, 0x000000, 0x000000,
];

// pixelarticons `play`
const PLAY: Picture = [
    0x000000, 0x000000, 0x000000, 0x018000, 0x018000, 0x01e000, 0x01e000, 0x019800, 0x019800, 0x018600, 0x018600, 0x018180, 0x018180, 0x018600,
    0x018600, 0x019800, 0x019800, 0x01e000, 0x01e000, 0x018000, 0x018000, 0x000000, 0x000000, 0x000000,
];

// pixelarticons `pause`
const PAUSE: Picture = [
    0x000000, 0x000000, 0x000000, 0x000000, 0x0fcfc0, 0x0fcfc0, 0x0cccc0, 0x0cccc0, 0x0cccc0, 0x0cccc0, 0x0cccc0, 0x0cccc0, 0x0cccc0, 0x0cccc0,
    0x0cccc0, 0x0cccc0, 0x0cccc0, 0x0cccc0, 0x0fcfc0, 0x0fcfc0, 0x000000, 0x000000, 0x000000, 0x000000,
];

// pixelarticons `layout`
const LAYOUT: Picture = [
    0x000000, 0x000000, 0x000000, 0x000000, 0x0ffff0, 0x0ffff0, 0x30000c, 0x30000c, 0x3ffffc, 0x3ffffc, 0x30c00c, 0x30c00c, 0x30c00c, 0x30c00c,
    0x30c00c, 0x30c00c, 0x30c00c, 0x30c00c, 0x0ffff0, 0x0ffff0, 0x000000, 0x000000, 0x000000, 0x000000,
];

// pixelarticons `more-horizontal`
const MORE_HORIZONTAL: Picture = [
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x181818, 0x181818, 0x666666, 0x666666, 0x181818,
    0x181818, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
];

// pixelarticons `reload`
const RELOAD: Picture = [
    0x000000, 0x000000, 0x000300, 0x000300, 0x0003c0, 0x0003c0, 0x0ffff0, 0x0ffff0, 0x3003c0, 0x3003c0, 0x300300, 0x30030c, 0x30c00c, 0x00c00c,
    0x03c00c, 0x03c00c, 0x0ffff0, 0x0ffff0, 0x03c000, 0x03c000, 0x00c000, 0x00c000, 0x000000, 0x000000,
];

// pixelarticons `menu`
const MENU: Picture = [
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x0ffff0, 0x0ffff0, 0x000000, 0x000000, 0x000000, 0x0ffff0, 0x0ffff0, 0x000000,
    0x000000, 0x000000, 0x0ffff0, 0x0ffff0, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
];

// pixelarticons `eraser`
const ERASER: Picture = [
    0x000000, 0x000000, 0x000000, 0x000000, 0x000600, 0x000600, 0x001980, 0x001980, 0x006060, 0x006060, 0x019818, 0x019818, 0x060660, 0x060660,
    0x180180, 0x180180, 0x060600, 0x060600, 0x01fff8, 0x01fff8, 0x000000, 0x000000, 0x000000, 0x000000,
];

// pixelarticons `circle`
const CIRCLE: Picture = [
    0x000000, 0x000000, 0x03ffc0, 0x03ffc0, 0x0c0030, 0x0c0030, 0x30000c, 0x30000c, 0x30000c, 0x30000c, 0x30000c, 0x30000c, 0x30000c, 0x30000c,
    0x30000c, 0x30000c, 0x30000c, 0x30000c, 0x0c0030, 0x0c0030, 0x03ffc0, 0x03ffc0, 0x000000, 0x000000,
];

// pixelarticons `copy`
const COPY: Picture = [
    0x000000, 0x000000, 0x0fff00, 0x0fff00, 0x3000c0, 0x3000c0, 0x30fff0, 0x30fff0, 0x33000c, 0x33000c, 0x33000c, 0x33000c, 0x33000c, 0x33000c,
    0x33000c, 0x33000c, 0x0f000c, 0x0f000c, 0x03000c, 0x03000c, 0x00fff0, 0x00fff0, 0x000000, 0x000000,
];

// pixelarticons `flag`
const FLAG: Picture = [
    0x000000, 0x000000, 0x0c0000, 0x0c0000, 0x0ffff0, 0x0ffff0, 0x0c00c0, 0x0c00c0, 0x0c0300, 0x0c0300, 0x0c00c0, 0x0c00c0, 0x0ffff0, 0x0ffff0,
    0x0c0000, 0x0c0000, 0x0c0000, 0x0c0000, 0x0c0000, 0x0c0000, 0x0c0000, 0x0c0000, 0x000000, 0x000000,
];

fn picture(icon: Icon) -> Option<&'static Picture> {
    Some(match icon {
        Icon::Folder | Icon::Album => &FOLDER,
        Icon::Search => &SEARCH,
        Icon::Sliders => &SLIDERS,
        Icon::Gear => &SETTINGS_COG,
        Icon::Trash => &TRASH,
        Icon::Close => &CLOSE,
        Icon::Check => &CHECK,
        Icon::Plus => &PLUS,
        Icon::Minus => &MINUS,
        Icon::Clock => &CLOCK,
        Icon::Calendar => &CALENDAR,
        Icon::Info => &INFO_BOX,
        Icon::Pencil => &PENCIL,
        Icon::Photos => &IMAGE,
        Icon::Video => &VIDEO,
        Icon::Heart => &HEART,
        Icon::Star => &STAR,
        Icon::Tag => &BOOKMARK,
        Icon::Monitor => &MONITOR,
        Icon::Sun => &SUN,
        Icon::Moon => &MOON,
        Icon::MapPin => &MAP_PIN,
        Icon::Eye => &EYE,
        Icon::Share => &SHARE,
        Icon::Back => &ARROW_LEFT,
        Icon::Forward => &ARROW_RIGHT,
        Icon::ChevronDown => &CHEVRON_DOWN,
        Icon::ChevronUp => &CHEVRON_UP,
        Icon::ChevronLeft => &CHEVRON_LEFT,
        Icon::ChevronRight => &CHEVRON_RIGHT,
        Icon::Crop => &CROP,
        Icon::Play => &PLAY,
        Icon::Pause => &PAUSE,
        Icon::Sidebar => &LAYOUT,
        Icon::More => &MORE_HORIZONTAL,
        Icon::Rotate => &RELOAD,
        Icon::Filter => &MENU,
        Icon::Eraser => &ERASER,
        Icon::Presets | Icon::Circle => &CIRCLE,
        Icon::Versions => &COPY,
        Icon::Activity => &CLOCK,
        Icon::Dots => &MORE_HORIZONTAL,
        Icon::FlagPick | Icon::FlagPickFilled => &FLAG,
        Icon::StarFilled => &STAR,
        _ => return None,
    })
}

/// The body colour of an icon whose outline shuts in a shape: the sixteen-colour palette's yellow, white, pale blue
/// and grey. Icons that are only lines have none.
fn body_colour(icon: Icon) -> Option<Color32> {
    let rgb = |r: u8, g: u8, b: u8| Some(Color32::from_rgb(r, g, b));
    match icon {
        Icon::Folder | Icon::Album => rgb(255, 255, 0),
        Icon::Photos => rgb(160, 224, 255),
        Icon::Info => rgb(0, 128, 255),
        Icon::Clock | Icon::Activity | Icon::Calendar => rgb(255, 255, 255),
        Icon::StarFilled => rgb(255, 255, 0),
        Icon::Monitor => rgb(0, 128, 128),
        Icon::Trash => rgb(192, 192, 192),
        Icon::Heart => rgb(255, 0, 0),
        Icon::Tag => rgb(255, 255, 0),
        Icon::Sidebar => rgb(255, 255, 255),
        Icon::Eye => rgb(255, 255, 255),
        _ => None,
    }
}

/// The picture's empty pixels that the outline shuts in: every empty pixel the border cannot be reached from
/// through empty pixels (a flood from the edges, four ways).
fn enclosed(rows: &Picture) -> Picture {
    let ink = |x: usize, y: usize| rows[y] >> (23 - x) & 1 == 1;
    let mut outside = [[false; 24]; 24];
    let mut stack = Vec::new();
    for i in 0..24 {
        stack.extend([(i, 0), (i, 23), (0, i), (23, i)]);
    }
    while let Some((x, y)) = stack.pop() {
        if outside[y][x] || ink(x, y) {
            continue;
        }
        outside[y][x] = true;
        if x > 0 {
            stack.push((x - 1, y));
        }
        if x < 23 {
            stack.push((x + 1, y));
        }
        if y > 0 {
            stack.push((x, y - 1));
        }
        if y < 23 {
            stack.push((x, y + 1));
        }
    }
    let mut inside = [0u32; 24];
    for y in 0..24 {
        for x in 0..24 {
            if !ink(x, y) && !outside[y][x] {
                inside[y] |= 1 << (23 - x);
            }
        }
    }
    inside
}

/// Draw `icon` as pixels centred in `rect` in `color`, each picture pixel a whole number of screen pixels
/// (at least one), so the edges stay sharp. Returns false when the icon has no pixel picture (the caller
/// then draws the vector one).
pub fn paint(p: &Painter, rect: Rect, icon: Icon, color: Color32) -> bool {
    let Some(rows) = picture(icon) else { return false };
    let ppp = p.ctx().pixels_per_point();
    let side = rect.width().min(rect.height());
    // screen pixels per picture pixel, and that in points
    let step = (side * ppp / 24.0).round().max(1.0);
    let unit = step / ppp;
    // a picture that would spill well outside its slot (small icons on a 1x screen) keeps the vector drawing
    if unit * 24.0 > side * 1.25 {
        return false;
    }
    let origin = rect.center() - vec2(24.0, 24.0) * unit / 2.0;
    let snap = |v: f32| (v * ppp).round() / ppp;
    let origin = pos2(snap(origin.x), snap(origin.y));
    // closed shapes get a body colour, as on the old desktop: the pixels the outline shuts in
    if let Some(body) = body_colour(icon) {
        let inside = enclosed(rows);
        for (y, row) in inside.iter().enumerate() {
            let mut x = 0;
            while x < 24 {
                if row >> (23 - x) & 1 == 0 {
                    x += 1;
                    continue;
                }
                let start = x;
                while x < 24 && row >> (23 - x) & 1 == 1 {
                    x += 1;
                }
                let min = origin + vec2(start as f32, y as f32) * unit;
                p.rect_filled(Rect::from_min_size(min, vec2((x - start) as f32, 1.0) * unit), 0.0, body);
            }
        }
    }
    for (y, row) in rows.iter().enumerate() {
        let mut x = 0;
        while x < 24 {
            if row >> (23 - x) & 1 == 0 {
                x += 1;
                continue;
            }
            let start = x;
            while x < 24 && row >> (23 - x) & 1 == 1 {
                x += 1;
            }
            let min = origin + vec2(start as f32, y as f32) * unit;
            p.rect_filled(Rect::from_min_size(min, vec2((x - start) as f32, 1.0) * unit), 0.0, color);
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every picture has ink and stays inside its 24-pixel box, and the icons that share a picture draw alike.
    #[test]
    fn every_picture_has_ink_inside_its_box() {
        let icons = [Icon::Folder, Icon::Album, Icon::Search, Icon::Gear, Icon::Trash, Icon::Close, Icon::Check, Icon::Photos];
        for icon in icons {
            let rows = picture(icon).expect("a picture");
            assert!(rows.iter().any(|r| *r != 0), "{icon:?} is blank");
            assert!(rows.iter().all(|r| r >> 24 == 0), "{icon:?} spills out of the box");
        }
        assert_eq!(picture(Icon::Folder), picture(Icon::Album));
        // the folder's outline shuts in a body, and the body never overlaps the outline
        let folder = picture(Icon::Folder).expect("a picture");
        let body = enclosed(folder);
        assert!(body.iter().any(|r| *r != 0));
        assert!(folder.iter().zip(body).all(|(ink, inside)| ink & inside == 0));
        // a line-only icon shuts in nothing
        assert!(enclosed(picture(Icon::Plus).expect("a picture")).iter().all(|r| *r == 0));
    }
}
