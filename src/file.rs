//! What is in a file of version 2, 3 or 26. All numbers are little-endian. First the old versions:
//!
//! ```text
//! 0x00    " Embird Compact Format v2.0", padded to 0x21
//! 0x21    49 colors: all reds, all greens, all blues
//! 0x147   u32 number of nodes, u32 objects, u32 stitches Embird made (0 = never sewn), then the name (length byte + text)
//! 0x234   a small preview, 32 x 32 color numbers, column by column
//! ~0x61b  the design's defaults: first a fill's cover (37 bytes) and the rest of a fill (20), then the columns
//! then    ten patterns named "User Defined N", the objects, and all nodes. Nothing after that.
//! ```
//!
//! Object: color number, kind, group, u32 end (how many nodes up to and including this object), type, \[v3: 40 bytes: RGB and leftovers\],
//! flags. Each of the flag bits 0, 1, 2 that is OFF is followed by that block of settings; on = the defaults.
//!
//! Node: type, flags, then points as two u16. A curve has one extra point: halfway, on the line.
//! - 0x03/0x04 column: left start\*, left end, \[halfway\], right start\*, right end, \[halfway\]. Bits 0/1 = curve left/right, 2/3 = that start
//!   is left out
//! - 0x20 outline, 0x21 connection, 0x23 fill edge, 0x24 the last piece of a fill edge: start\*, end, \[halfway\]. Bit 0 = curve, 2 = no start
//! - 0x2c manual stitches: start\*, end. Bit 3 = no start
//!
//! Version 26 has the same parts with these differences:
//! - the points count in 0.1 mm, as two f32
//! - object: u32 number of its first stitch, u32 stitches, color number, kind, group, 1, u32 end, 0 or 1, type, 0 or 1, RGB, 0xff, 159 bytes, flags
//! - two more kinds: 1/6 is an automatic column (nodes 0x07/0x08), where the two sides don't belong together point by point, and 6/10 (node 0x27) cuts an opening into the fill before it
//! - node: one more byte (0) after the flags, and the bytes of the points are changed by where they are, see [`plain`]
//! - after the nodes come the finished stitches, 9 bytes each (see [`finished`]), and more that isn't needed here
//!
//! Version 6 changes the points in another way that isn't known, so this reader stops there and says so.

use embroidery_intent::Point;

const UNITS: f64 = 120.0; // per millimetre
const NEW_UNITS: f64 = 10.0;
/// Two metres. Points beyond that mean the file was not understood.
const FARTHEST: f64 = 2000.0;
pub const PATTERN_END: &[u8] = b"\x88\x13\x10\x27\x88\x13";
const TOO_SHORT: &str = "the file ends too early; is it complete?";
/// Where the design's defaults can start.
const DEFAULTS: usize = 0x600;
const SMALLEST: usize = 0x640;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Column,
    Outline,
    Connection,
    Fill,
    /// Cut out of the fill before it.
    Opening,
    Manual,
}

impl Kind {
    /// The file says it twice, with two different numbers.
    fn new(kind: u8, again: u8, version: u32) -> Option<Kind> {
        Some(match (kind, again) {
            (1, 6) if version == 26 => Kind::Column,
            (6, 10) if version == 26 => Kind::Opening,
            (0, 5) => Kind::Column,
            (4, 8) => Kind::Outline,
            (5, 11) => Kind::Connection,
            (6, 9) => Kind::Fill,
            (7, 7) => Kind::Manual,
            _ => return None,
        })
    }

    fn nodes(self) -> &'static [u8] {
        match self {
            Kind::Column => &[3, 4, 7, 8],
            Kind::Outline => &[0x20],
            Kind::Connection => &[0x21],
            Kind::Fill => &[0x23, LAST_OF_EDGE],
            Kind::Opening => &[0x27],
            Kind::Manual => &[MANUAL],
        }
    }

    /// The sizes of its blocks of settings.
    fn blocks(self, version: u32) -> &'static [usize] {
        match self {
            Kind::Column => &[34, 4],
            Kind::Outline if version == 2 => &[8, 14],
            Kind::Outline => &[8, 14, 6],
            Kind::Connection => &[3],
            Kind::Fill | Kind::Opening => &[37, 20],
            Kind::Manual => &[2],
        }
    }
}

/// Pull compensation in 0.1 mm if an object doesn't have its own; the same in every file seen.
const USUAL_PULL: u8 = 1;
const LAST_OF_EDGE: u8 = 0x24;
const MANUAL: u8 = 0x2c;

/// A line from one point to the next, or a curve through a point halfway.
#[derive(Debug, Clone, Copy)]
pub struct Piece {
    pub from: Point,
    pub to: Point,
    pub half: Option<Point>,
}

#[derive(Debug, Clone)]
pub enum Shape {
    /// Pieces of the left and the right side.
    Column(Vec<[Piece; 2]>),
    /// The closed edges of a fill, outlines and holes; then the openings that were cut into it.
    Edges(Vec<Vec<Piece>>, Vec<Vec<Piece>>),
    Line(Vec<Piece>),
}

pub struct Object {
    pub color: u8,
    /// Its own color; older files only have the color table.
    pub rgb: Option<String>,
    pub kind: Kind,
    pub group: u8,
    /// Its first block of settings; `None` if it uses the design's defaults.
    pub settings: Option<Vec<u8>>,
    /// A fill that Embird sews as satin, following its shape ("auto column").
    pub as_satin: bool,
    /// Pull compensation in 0.1 mm, on each side.
    pub pull: u8,
    /// An outline that is one of Embird's line samples; `None` if it is sewn as satin or a border, or if that isn't known.
    pub sample: Option<u8>,
    /// An automatic column: Embird finds the directions of the stitches by itself.
    pub automatic: bool,
    /// Its finished stitches; only for satins.
    pub sewn: Vec<Point>,
    pub shape: Shape,
}

pub struct Design {
    pub version: String,
    pub name: String,
    pub colors: Vec<String>,
    pub stitches: u32,
    /// The design's default settings of a fill.
    pub fill: Option<Vec<u8>>,
    pub objects: Vec<Object>,
    /// Openings without a fill before them.
    pub lost_openings: u32,
    /// Its size in mm.
    pub page: Point,
}

struct Data<'a> {
    data: &'a [u8],
    at: usize,
    /// The number of the node being read, in files that need it.
    node: Option<u32>,
}

/// The original of byte `k` (0 to 3) of a coordinate (`axis` 0 is x, 1 is y) in version 26. There is no key: the only thing that counts is
/// where the byte is.
fn plain(byte: u8, node: u32, axis: u32, k: u32) -> u8 {
    let place = node + 4 * axis + k + 1;
    let (low, high) = (place as u8, (place >> 8) as u8);
    (byte ^ low.wrapping_add(high).wrapping_neg()).wrapping_sub(low ^ high)
}

impl<'a> Data<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let part = self.data.get(self.at..self.at + n).ok_or(TOO_SHORT)?;
        self.at += n;
        Ok(part)
    }
    fn byte(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn point(&mut self) -> Result<Point, String> {
        if let Some(node) = self.node {
            let b = self.take(8)?;
            let p = [0, 1].map(|axis| {
                let bytes = [0, 1, 2, 3].map(|k| plain(b[(4 * axis + k) as usize], node, axis, k));
                f64::from(f32::from_le_bytes(bytes)) / NEW_UNITS
            });
            // also not true for "not a number"
            let fits = p.iter().all(|v| v.abs() < FARTHEST);
            return if fits { Ok(p) } else { Err("the points don't make sense; this file is put together in a way this reader doesn't know".into()) };
        }
        let b = self.take(4)?;
        Ok([0, 2].map(|i| f64::from(u16::from_le_bytes([b[i], b[i + 1]])) / UNITS))
    }
    /// `before` is where the last piece ended; it's only needed if the file leaves the start out.
    fn piece(&mut self, no_start: bool, curve: bool, before: Option<Point>) -> Result<Piece, String> {
        let from = if no_start { before.ok_or("a line has no starting point")? } else { self.point()? };
        Ok(Piece { from, to: self.point()?, half: if curve { Some(self.point()?) } else { None } })
    }
}

/// The finished stitches of version 26 in the order they are sewn. `None` if they don't make sense.
///
/// A stitch is x and y as f32 and a type. In every group of four the first has x and y the other way round, and the second and third have each
/// other's x. Before that, every 53rd has a part of its x added to y.
fn finished(data: &[u8]) -> Option<Vec<Point>> {
    const PART: f64 = 1.1382; // measured
    let number = |b: &[u8]| f64::from(f32::from_le_bytes([b[0], b[1], b[2], b[3]])) / NEW_UNITS;
    let mut out: Vec<Point> = data.as_chunks::<9>().0.iter().map(|b| [number(b), number(&b[4..])]).collect();
    for p in out.iter_mut().skip(2).step_by(53) {
        p[1] -= PART * p[0];
    }
    for four in out.chunks_mut(4) {
        four[0].reverse();
        if let [_, a, b, ..] = four {
            std::mem::swap(&mut a[0], &mut b[0]);
        }
    }
    out.iter().flatten().all(|v| v.abs() < FARTHEST).then_some(out)
}

fn u32_at(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
}

fn find(data: &[u8], what: &[u8], from: usize) -> Option<usize> {
    data.get(from..)?.windows(what.len()).position(|w| w == what).map(|i| from + i)
}

/// "Embird Compact Format v2.0" -> (2, 0)
fn version(data: &[u8]) -> Option<(u32, u32)> {
    let head = String::from_utf8_lossy(&data[..data.len().min(0x21)]).into_owned();
    let head = head.strip_prefix(' ').unwrap_or(&head).strip_prefix("Embird ")?;
    let rest = head.strip_prefix("Compact ").or_else(|| head.strip_prefix("Outline "))?.strip_prefix("Format v")?;
    let (major, rest) = rest.split_once('.')?;
    let minor = &rest[..rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len())];
    let number = |s: &str| s.bytes().all(|c| c.is_ascii_digit()).then(|| s.parse().ok())?;
    Some((number(major)?, number(minor)?))
}

/// The first object comes after the last pattern.
fn first_object(data: &[u8]) -> Option<usize> {
    let mut at = 0;
    while let Some(i) = find(data, PATTERN_END, at) {
        at = i + PATTERN_END.len();
        let next = &data[at..data.len().min(at + 8)];
        if !(next.starts_with(b"\x01\x00") && next.get(3..) == Some(b"User ")) {
            return Some(at);
        }
    }
    None
}

/// 0x80 to 0x9f in the character set of Western European Windows; the others are the same as in Unicode.
const HIGH: [char; 32] = [
    '€', '\u{fffd}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{fffd}', 'Ž', '\u{fffd}', '\u{fffd}', '‘', '’', '“', '”', '•', '–',
    '—', '˜', '™', 'š', '›', 'œ', '\u{fffd}', 'ž', 'Ÿ',
];

/// A letter in that character set, or a question mark.
pub fn byte(c: char) -> u8 {
    match (HIGH.iter().position(|h| *h == c && c != '\u{fffd}'), u8::try_from(c)) {
        (Some(i), _) => 0x80 + i as u8,
        (None, Ok(b)) if !(0x80..0xa0).contains(&b) && b >= b' ' => b,
        _ => b'?',
    }
}

/// Text from Windows, Western European.
fn text(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| if (0x80..0xa0).contains(&b) { HIGH[usize::from(b) - 0x80] } else { b.into() }).collect()
}

pub fn parse(data: &[u8]) -> Result<Design, String> {
    let (major, minor) = version(data).ok_or("this is not an Embird Studio design")?;
    if ![2, 3, 26].contains(&major) {
        return Err(format!(
            "file version {major}.{minor} can't be read, only 2, 3 and 26. If you have a current Embird, open the design there and save it again"
        ));
    }
    if data.len() < SMALLEST {
        return Err(TOO_SHORT.into());
    }
    let (nodes, count, stitches) = (u32_at(data, 0x147), u32_at(data, 0x14b), u32_at(data, 0x14f));
    if nodes == 0 || count == 0 {
        return Err("there is nothing in this design".into());
    }
    let start = first_object(data).ok_or("the objects can't be found; is the file complete?")?;

    let fill = find(&data[..start], &4f32.to_le_bytes(), DEFAULTS)
        .filter(|k| k + 57 <= start && data[k + 37..].starts_with(b"\x64\x00"));
    let mut d = Data { data, at: start, node: None };
    let mut heads = vec![];
    let mut last = 0;
    for i in 1..=count {
        let (color, kind, again, group, end, rgb);
        let mut sewn = 0..0;
        if major == 26 {
            let head = d.take(182)?;
            (color, kind, group, end, again) = (head[8], head[9], head[10], u32_at(head, 12), head[17]);
            let first = (u32_at(head, 0) as usize).saturating_sub(1);
            sewn = first..first + u32_at(head, 4) as usize;
            rgb = Some(format!("#{:02x}{:02x}{:02x}", head[19], head[20], head[21]));
        } else {
            let head = d.take(8)?;
            (color, kind, group, end, again, rgb) = (head[0], head[1], head[2], u32_at(head, 3), head[7], None);
            if major == 3 {
                d.take(40)?;
            }
        }
        let flags = d.byte()?;
        let kind = Kind::new(kind, again, major)
            .filter(|_| last < end && end <= nodes && flags <= 7)
            .ok_or_else(|| format!("object {i} of {count} is of a kind this reader doesn't know ({kind}/{again})"))?;
        let (mut settings, mut more) = (None, None);
        for (k, size) in kind.blocks(major).iter().enumerate() {
            if flags >> k & 1 == 0 {
                let block = d.take(*size)?;
                match k {
                    0 => settings = Some(block.to_vec()),
                    1 => more = Some(block),
                    _ => {}
                }
            }
        }
        let more = more.or(fill.filter(|_| kind == Kind::Fill).map(|k| &data[k + 37..k + 57]));
        let as_satin = kind == Kind::Fill && more.is_some_and(|b| b[6] == 1);
        let pull = match kind {
            Kind::Fill => more.map_or(USUAL_PULL, |b| b[2]),
            Kind::Column => more.map_or(USUAL_PULL, |b| b[1]),
            _ => 0,
        };
        // at 6 and 7 whether it is satin or applique, at 1 the sample
        let line = kind == Kind::Outline && more.is_some_and(|b| b[6] == 0 && b[7] == 0);
        let sample = settings.as_ref().filter(|_| line).map(|b| b[1]);
        heads.push((color, rgb, kind, group, settings, (as_satin, (pull, sample), again == 6, major == 26 && kind == Kind::Column, sewn), end - last));
        last = end;
    }
    if last != nodes {
        return Err("the objects and their points don't add up".into());
    }

    let mut objects: Vec<Object> = vec![];
    let mut ranges = vec![];
    let mut lost_openings = 0;
    let mut number = 0;
    let mut here = None; // a line can go on from the object before it
    for (color, rgb, kind, group, settings, (as_satin, (pull, sample), automatic, column, range), count) in heads {
        let (mut sides, mut edges, mut line) = (vec![], vec![], vec![]);
        for _ in 0..count {
            let (node, flags) = (d.byte()?, d.byte()?);
            if major == 26 {
                d.byte()?;
                d.node = Some(number);
                number += 1;
            }
            if !kind.nodes().contains(&node) || flags > 15 {
                return Err("the points of an object can't be read".into());
            }
            let has = |bit: u8| flags >> bit & 1 == 1;
            if kind == Kind::Column {
                let before = sides.last().map(|s: &[Piece; 2]| s.map(|p| p.to));
                let left = d.piece(has(2), has(0), before.map(|b| b[0]))?;
                sides.push([left, d.piece(has(3), has(1), before.map(|b| b[1]))?]);
                continue;
            }
            let piece = if node == MANUAL { d.piece(has(3), false, here)? } else { d.piece(has(2), has(0), here)? };
            here = Some(piece.to);
            line.push(piece);
            if node == LAST_OF_EDGE {
                edges.push(std::mem::take(&mut line));
            }
        }
        let shape = match kind {
            Kind::Column => Shape::Column(sides),
            Kind::Fill => {
                if !line.is_empty() {
                    edges.push(line);
                }
                Shape::Edges(edges, vec![])
            }
            Kind::Opening => {
                // openings follow their fill, one object each
                match objects.last_mut().map(|o| &mut o.shape) {
                    Some(Shape::Edges(_, openings)) => openings.push(line),
                    _ => lost_openings += 1,
                }
                continue;
            }
            _ => Shape::Line(line),
        };
        objects.push(Object { color, rgb, kind, group, settings, as_satin, pull, sample, automatic, sewn: vec![], shape });
        ranges.push(if as_satin || column { range } else { 0..0 });
    }
    if major == 26 {
        // the shapes are what counts; the stitches only help to find the sides of satins
        let all = finished(d.take(9 * stitches as usize)?).unwrap_or_default();
        for (o, range) in objects.iter_mut().zip(ranges) {
            o.sewn = all.get(range).unwrap_or_default().to_vec();
        }
    } else if d.at != data.len() {
        return Err("the points don't end where the file ends".into());
    }

    let name = &data[0x154..0x154 + usize::from(data[0x153])];
    Ok(Design {
        version: format!("{major}.{minor}"),
        name: text(name).trim_matches(['\0', ' ']).to_string(),
        colors: (0x21..0x21 + 49).map(|i| format!("#{:02x}{:02x}{:02x}", data[i], data[i + 49], data[i + 98])).collect(),
        stitches,
        fill: fill.map(|k| data[k..k + 37].to_vec()),
        objects,
        lost_openings,
        page: [0xda, 0xde].map(|at| f64::from(u32_at(data, at)) / 10.0),
    })
}
