//! From the embroidery intent format to an Embird file of version 2.0.
//!
//! Why the oldest version: it stores its points as they are and needs no finished stitches (0 stitches = not sewn yet), and the current Embird
//! still comes with a library of shapes in it. How the file is put together is in `file.rs`; `head` below has the rest of the numbers. What they
//! mean isn't known for all of them: those are Embird's usual settings, the same in every file seen.
//!
//! Embird sews a column as a zigzag with `density` × 0.1 mm between two stitches on the same side, and the rows of a fill `density` × 0.05 mm apart.

use crate::intent::{SINGLE, TRIPLE};
use embroidery_intent::*;
use plugin_common::column::{column, moved};
use plugin_common::geometry::{inside, length, parse, Matrix, Path, Seg};
use plugin_common::pairs::paired;
use plugin_common::place::lost;
use std::collections::{BTreeMap, HashMap};

const UNITS: f64 = 120.0; // per millimetre
/// Embird's usual page, in mm.
const PAGE: f64 = 150.0;
/// The points are u16.
const LARGEST: f64 = 540.0;
const COLORS: usize = 49;
const LONGEST_NAME: usize = 100;
const PREVIEW: usize = 32;
/// How far a curve may be from the drawn one, in mm.
const CLOSE: f64 = 0.02;
/// Embird makes no stitches for a line shorter than this, in mm, and complains.
const SPECK: f64 = 0.1;

const COLUMN: [u8; 2] = [0, 5];
const LINE: [u8; 2] = [4, 8];
const CONNECTION: [u8; 2] = [5, 11];
const FILL: [u8; 2] = [6, 9];
const MANUAL: [u8; 2] = [7, 7];

/// Density 4.0 and what follows it, for a fill: at 12 the pattern, at 14 the angle. The underlay: at 8 whether it has an edge, at 9 and 10 whether
/// it has rows in the first and the second direction, at 16 and 18 their angles, at 24 and 26 their distance in 0.1 mm.
const USUAL_FILL: [u8; 37] =
    [0, 0, 128, 64, 0, 0, 0, 0, 1, 1, 1, 1, 5, 0, 0, 0, 50, 0, 206, 255, 25, 4, 12, 30, 50, 6, 50, 0, 50, 50, 14, 1, 0, 0, 0, 60, 0];
/// At 2 the pull compensation in 0.1 mm, on each side; at 6 whether the shape is sewn as satin ("auto column"), at 7 whether Embird chooses the
/// underlay for that.
const REST_OF_FILL: [u8; 20] = [100, 0, 1, 1, 1, 0, 0, 1, 0, 0, 0, 8, 10, 5, 20, 0, 0, 0, 0, 0];
/// The same for a column. The underlay: at 5 whether Embird chooses it, at 7, 8 and 9 a center line, an edge and a zigzag, at 19 the distance
/// between two lines of the zigzag in 0.1 mm. It goes there and back.
const USUAL_COLUMN: [u8; 34] =
    [0, 0, 128, 64, 1, 1, 1, 0, 1, 1, 1, 1, 0, 0, 0, 0, 25, 10, 17, 20, 5, 40, 2, 1, 0, 1, 0, 5, 0, 1, 0, 30, 30, 8];
/// At 1 the pull compensation.
const REST_OF_COLUMN: [u8; 4] = [1, 1, 100, 0];
/// A line: at 1 the sample, at 3 its longest stitch in 0.1 mm.
const USUAL_LINE: [u8; 8] = [1, 1, 0, 20, 7, 0, 20, 0];
const REST_OF_LINE: [u8; 14] = [1, 1, 1, 0, 0, 1, 0, 0, 40, 0, 20, 1, 30, 8];
/// In the middle the length of a stitch, in 0.1 mm.
const USUAL_CONNECTION: [u8; 3] = [1, 17, 5];

/// A line or a curve through a point halfway.
#[derive(Clone, Copy)]
struct Piece {
    from: Point,
    to: Point,
    half: Option<Point>,
}

struct Item {
    kind: [u8; 2],
    color: u8,
    group: u8,
    /// Its first block of settings, if it isn't the usual one.
    settings: Option<Vec<u8>>,
    /// The second block, for a fill or a column.
    more: Option<Vec<u8>>,
    nodes: Vec<Node>,
}

/// One node of the file: a piece of a line, or of both sides of a column. `first`: it doesn't go on where the last one ended.
struct Node {
    kind: u8,
    first: bool,
    pieces: Vec<Piece>,
}

#[derive(Default)]
struct Out {
    items: Vec<Item>,
    /// The thread of every used place in the color table, and its color.
    colors: Vec<(String, [u8; 3])>,
    /// Said once, however many objects it is about.
    said: BTreeMap<&'static str, (Severity, &'static str, u32)>,
    warnings: Vec<Warning>,
}

pub fn write(doc: &Document) -> Result<(Vec<u8>, Vec<Warning>), String> {
    let mut out = Out::default();
    let objects = doc.objects.as_deref().ok_or("only designs can be written")?;
    let hex: HashMap<&str, &str> = doc.palette.iter().map(|t| (t.id.as_str(), t.hex.as_str())).collect();
    let mut stopped = false;
    for (n, o) in objects.iter().enumerate() {
        let thread = o.thread.as_deref().unwrap_or_default();
        let color = out.color(thread, hex.get(thread).copied().unwrap_or("#000000"), stopped);
        out.add(o, color)?;
        // the machine only stops where the color number changes
        stopped = o.after == Some(After::Stop) && objects.get(n + 1).is_some_and(|x| x.thread == o.thread);
        if stopped {
            out.say("stop-became-color", Severity::Changed, "a stop became a change to a second thread of the same color");
        }
    }
    if out.items.is_empty() {
        return Err("there is nothing in this design that can be sewn".into());
    }
    // what Embird itself calls a design without a name
    let title = doc.title.as_deref().filter(|t| !t.is_empty()).unwrap_or("Design Name");
    let data = out.file(title, doc)?;
    let said = std::mem::take(&mut out.said).into_iter();
    out.warnings.extend(said.map(|(code, (severity, text, n))| Warning { count: Some(n), ..Warning::new(code, severity, None, text) }));
    Ok((data, out.warnings))
}

fn paths(d: &str) -> Result<Vec<Path>, String> {
    let all = parse(d, Matrix::scale(1.0, 1.0))?;
    if all.iter().flat_map(Path::points).flatten().any(|v| !v.is_finite()) {
        return Err("path data: a number that is none".into());
    }
    Ok(all.into_iter().filter(|p| !p.segs.is_empty()).collect())
}

fn one(d: &str) -> Result<Path, String> {
    paths(d)?.into_iter().next().ok_or_else(|| "path data: there is no line in it".into())
}

fn far(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn between(a: Point, b: Point, t: f64) -> Point {
    [0, 1].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// `piece` (with one segment) from `a` to `b`, both between 0 and 1, as this file can say it.
fn part(piece: &Path, a: f64, b: f64) -> Piece {
    let (from, to, half) = (piece.at(a), piece.at(b), piece.at((a + b) / 2.0));
    let bent = matches!(piece.segs[0], Seg::Curve(..)) && far(half, between(from, to, 0.5)) > CLOSE / 4.0;
    Piece { from, to, half: bent.then_some(half) }
}

/// In how many parts the curve has to be cut.
fn cuts(piece: &Path) -> usize {
    if matches!(piece.segs[0], Seg::Line(_)) {
        return 1;
    }
    let fits = |n: &usize| {
        let n = *n as f64;
        (0..n as usize).map(|k| k as f64).all(|k| {
            let p = part(piece, k / n, (k + 1.0) / n);
            [0.25, 0.75].iter().all(|t| far(p.at(*t), piece.at((k + t) / n)) < CLOSE)
        })
    };
    (1..24).find(fits).unwrap_or(24)
}

impl Piece {
    fn at(&self, t: f64) -> Point {
        match self.half {
            None => between(self.from, self.to, t),
            Some(h) => {
                let c = [0, 1].map(|i| 2.0 * h[i] - (self.from[i] + self.to[i]) / 2.0);
                between(between(self.from, c, t), between(c, self.to, t), t)
            }
        }
    }
}

fn pieces(p: &Path) -> Vec<Piece> {
    let cut = |s: &Path| {
        let n = cuts(s);
        (0..n).map(|k| part(s, k as f64 / n as f64, (k + 1) as f64 / n as f64)).collect::<Vec<_>>()
    };
    p.pieces().iter().flat_map(cut).filter(|p| far(p.from, p.to) > 1e-3 || p.half.is_some()).collect()
}

fn line(kind: u8, all: Vec<Piece>) -> Vec<Node> {
    all.into_iter().enumerate().map(|(i, p)| Node { kind, first: i == 0, pieces: vec![p] }).collect()
}

/// A closed edge of a fill. The last piece says that it is the last. Embird only leaves a hole out if it runs the other way round than the outline.
fn edge(d: &str, hole: bool) -> Result<Vec<Node>, String> {
    let mut ring = closing(Path { closed: true, ..one(d)? });
    let points = ring.points();
    let next = points.iter().cycle().skip(1);
    if (points.iter().zip(next).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>() < 0.0) != hole {
        ring = Path { closed: true, ..ring.reversed() };
    }
    let mut nodes = line(0x23, pieces(&ring));
    if let Some(last) = nodes.last_mut() {
        (last.kind, last.first) = (0x24, true);
    }
    Ok(nodes)
}

/// A ring that ends exactly where it starts.
fn closing(mut p: Path) -> Path {
    if !p.closed {
        return p;
    }
    let end = p.segs.last().map_or(p.start, Seg::end);
    if far(end, p.start) > 0.01 {
        p.segs.push(Seg::Line(p.start));
    } else if let Some(Seg::Line(e) | Seg::Curve(_, _, e)) = p.segs.last_mut() {
        *e = p.start;
    }
    p
}

/// Both sides, where a piece of one belongs to a piece of the other.
fn sides(a: &Path, b: &Path) -> Option<Vec<Node>> {
    let one = |p: &Path| Path { closed: false, ..p.clone() }.pieces();
    let (p, q) = (one(a), one(b));
    if p.len() != q.len() || p.is_empty() {
        return None;
    }
    let mut nodes = vec![];
    for (p, q) in p.iter().zip(&q) {
        let n = cuts(p).max(cuts(q));
        for (k, l) in (0..n).map(|k| (k as f64 / n as f64, (k + 1) as f64 / n as f64)) {
            nodes.push(Node { kind: 4, first: nodes.is_empty(), pieces: vec![part(p, k, l), part(q, k, l)] });
        }
    }
    Some(nodes)
}

/// Do the points of both sides belong together as they are? Then every line across goes from one to the other.
fn fits(a: &Path, b: &Path, rungs: &[[Point; 2]]) -> bool {
    let (p, q) = (a.nodes(), b.nodes());
    let known = |r: &[Point; 2]| p.iter().zip(&q).any(|(x, y)| far(r[0], *x) < 0.01 && far(r[1], *y) < 0.01);
    a.segs.len() == b.segs.len() && rungs.len() + 2 >= a.segs.len() && rungs.iter().all(known)
}

/// The two sides of a line with a width.
fn widened(center: &Path, width: f64) -> [Path; 2] {
    let mut p = center.points();
    p.dedup_by(|a, b| far(*a, *b) < 1e-3);
    let n = p.len();
    let ring = center.closed || far(p[0], p[n - 1]) < 1e-3;
    let way = |a: Point, b: Point| [0, 1].map(|i| (b[i] - a[i]) / far(a, b).max(1e-9));
    let push = |i: usize| -> Point {
        let into = if i > 0 { way(p[i - 1], p[i]) } else if ring { way(p[n - 2], p[0]) } else { way(p[0], p[1]) };
        let out = if i + 1 < n { way(p[i], p[i + 1]) } else if ring { way(p[0], p[1]) } else { into };
        let sum = [into[0] + out[0], into[1] + out[1]];
        let size = sum[0].hypot(sum[1]);
        // around a corner the sides are further away, but not endlessly
        let more = (2.0 / size.max(1e-9)).min(1.5);
        let d = if size < 1e-6 { into } else { [sum[0] / size, sum[1] / size] };
        [-d[1] * more, d[0] * more]
    };
    let side = |by: f64| {
        let all: Vec<Point> = (0..n).map(|i| (p[i], push(i))).map(|(p, v)| [p[0] + v[0] * by, p[1] + v[1] * by]).collect();
        Path { start: all[0], segs: all[1..].iter().map(|q| Seg::Line(*q)).collect(), closed: false }
    };
    [side(width / 2.0), side(-width / 2.0)]
}

/// A color for a place in the table that the design doesn't use, so there is something to choose from: grays, then seven tones in six shades.
fn spare(i: usize) -> [u8; 3] {
    if i < 7 {
        return [255 - i as u8 * 40; 3];
    }
    let (tone, shade) = (i % 7, (i / 7) as i32);
    let full = [[230, 30, 40], [240, 130, 20], [250, 210, 30], [60, 170, 60], [30, 170, 190], [40, 80, 200], [150, 50, 170]][tone];
    // light ones first
    full.map(|v: i32| if shade < 3 { 255 - (255 - v) * shade / 3 } else { v * (9 - shade) / 6 } as u8)
}

fn parallel(s: &Stitch) -> bool {
    s.pattern.as_deref() == Some("parallel")
}

/// The spacing of a zigzag with as much thread: it has two lines where parallel ones have one.
fn zigzag(s: &Stitch, spacing: f64) -> f64 {
    spacing * if parallel(s) { 2.0 } else { 1.0 }
}

/// In 0.1 mm, as one byte.
fn tenths(mm: f64, least: f64) -> u8 {
    (mm * 10.0).round().clamp(least, 255.0) as u8
}

impl Out {
    fn say(&mut self, code: &'static str, severity: Severity, text: &'static str) {
        self.said.entry(code).or_insert((severity, text, 0)).2 += 1;
    }

    /// The place of a thread in the color table. `other`: not the one it had.
    fn color(&mut self, thread: &str, hex: &str, other: bool) -> u8 {
        let part = |i: usize| hex.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok()).unwrap_or(0);
        let rgb = [part(1), part(3), part(5)];
        let last = self.items.last().map(|i| usize::from(i.color));
        let has = |c: &(usize, &(String, [u8; 3]))| c.1 .0 == thread && !(other && Some(c.0) == last);
        if let Some((i, _)) = self.colors.iter().enumerate().find(has) {
            return i as u8;
        }
        if self.colors.len() < COLORS {
            self.colors.push((thread.into(), rgb));
            return (self.colors.len() - 1) as u8;
        }
        self.say("color-changed", Severity::Changed, "the file has room for 49 colors; the nearest one is used for the others");
        let off = |c: [u8; 3]| (0..3).map(|i| i32::from(c[i]).abs_diff(i32::from(rgb[i])).pow(2)).sum::<u32>();
        (0..COLORS).min_by_key(|i| off(self.colors[*i].1)).unwrap_or(0) as u8
    }

    fn density(&mut self, o: &Object, block: &mut [u8], value: f64) {
        let near = value.clamp(0.5, 200.0);
        if (near - value).abs() > 1e-6 {
            self.warnings.push(Warning::new("value-changed", Severity::Changed, Some(&o.id), format!("the density is {near} now")));
        }
        block[..4].copy_from_slice(&(near as f32).to_le_bytes());
    }

    fn add(&mut self, o: &Object, color: u8) -> Result<(), String> {
        let s = o.stitch.clone().unwrap_or_default();
        let own = o.ext.get("eof");
        let number = |key: &str| own.and_then(|e| e.get(key)).and_then(|v| v.as_i64());
        let group = number("group").and_then(|g| g.try_into().ok()).unwrap_or(0);
        if o.ext.keys().any(|k| k != "eof") {
            self.say("settings-left-out", Severity::Lost, "settings only the program it comes from knows");
        }
        if o.group.is_some() {
            self.say("groups-left-out", Severity::Lost, "which objects belong together");
        }
        if o.entry.is_some() || o.exit.is_some() {
            self.say("ends-left-out", Severity::Lost, "where an object starts and ends; Embird decides that");
        }
        if matches!(o.after, Some(After::Sew | After::Jump | After::Trim)) {
            self.say("connection-left-out", Severity::Lost, "whether the thread is cut after an object; Embird cuts it wherever the next one doesn't start at the same place");
        }
        let knots = s.lock_start.is_some() || s.lock_end.is_some();
        if s.min_length_mm.is_some() || s.push_mm.is_some_and(|v| v != 0.0) || s.short_stitch_inset.is_some() || s.stagger.is_some() || knots {
            self.say("setting-left-out", Severity::Lost, "shortest stitch, short stitches in curves, longer ends, shift of the rows, or the kind of knot");
        }
        let mut item = |kind, settings, more, nodes: Vec<Node>| {
            if !nodes.is_empty() {
                self.items.push(Item { kind, color, group, settings, more, nodes });
            }
        };
        match o.kind {
            ObjectKind::Manual => {
                let step = |w: &[Point]| Piece { from: w[0], to: w[1], half: None };
                item(MANUAL, None, None, line(0x2c, o.points.windows(2).map(step).collect()));
            }
            ObjectKind::Run => {
                let all = paths(o.path.as_deref().unwrap_or_default())?;
                if all.iter().map(|p| length(&p.points())).sum::<f64>() < SPECK {
                    self.say("speck-left-out", Severity::Lost, "lines too short to sew");
                    return Ok(());
                }
                // Embird has a bean stitch that goes three times
                let bean = s.bean.unwrap_or(0);
                let (sample, times) = if bean == 1 { (TRIPLE, 1) } else { (SINGLE, 2 * bean + 1) };
                let passes = s.repeats.unwrap_or(1).max(1).saturating_mul(times).min(99);
                // a connection starts where the object before it ends, whatever is in between, so it is only used for what was one
                let connection = own.is_some() && o.name.as_deref() == Some("connection");
                let mut nodes = vec![];
                for p in all {
                    let ring = p.closed;
                    let back = p.reversed();
                    let there = (0..passes).flat_map(|i| pieces(if i % 2 == 1 && !ring { &back } else { &p })).collect();
                    nodes.extend(line(if connection { 0x21 } else { 0x20 }, there));
                }
                let long = s.length_mm.as_ref().and_then(Size::value);
                if connection {
                    item(CONNECTION, long.map(|v| vec![USUAL_CONNECTION[0], tenths(v, 1.0), USUAL_CONNECTION[2]]), None, nodes);
                } else {
                    let mut block = USUAL_LINE.to_vec();
                    block[1] = sample;
                    if let Some(v) = long {
                        block[3] = tenths(v, 1.0);
                        block[4] = block[4].min(block[3]);
                    }
                    item(LINE, Some(block), Some(REST_OF_LINE.to_vec()), nodes);
                }
                if bean > 1 {
                    self.say("bean-became-passes", Severity::Changed, "a bean stitch became passes along the line");
                }
            }
            ObjectKind::Fill => {
                let more = REST_OF_FILL.to_vec();
                self.fill(o, &s, &o.areas, more, color, group)?
            }
            ObjectKind::Satin => self.satin(o, &s, color, group)?,
            k => return Err(format!("{}: {k:?} can't be written", o.id)),
        }
        Ok(())
    }

    fn fill(&mut self, o: &Object, s: &Stitch, areas: &[Area], mut more: Vec<u8>, color: u8, group: u8) -> Result<(), String> {
        let mut block = USUAL_FILL.to_vec();
        if let Some(a) = s.spacing_mm.as_ref().and_then(Size::value) {
            // rows that spread out: as many rows, evenly
            let even = match s.spacing_end_mm {
                Some(b) if a > 0.0 && b > 0.0 && (b - a).abs() > 1e-6 => {
                    self.say("rows-became-even", Severity::Changed, "rows that spread out have the same distance everywhere now");
                    (b - a) / (b / a).ln()
                }
                _ => a,
            };
            self.density(o, &mut block, even / 0.05);
        }
        if s.rows.is_some_and(|r| r != Rows::Straight) {
            self.say("rows-became-straight", Severity::Changed, "rings and rows that bend became straight rows");
        }
        let pull = s.pull_mm.unwrap_or_default();
        let mean = (pull[0] + pull[1]) / 2.0;
        more[2] = tenths(mean, 0.0);
        if (f64::from(more[2]) * 0.1 - pull[0]).abs() > 0.011 || pull[0] != pull[1] || s.pull_percent.is_some_and(|p| p != [0.0; 2]) {
            self.say("pull-changed", Severity::Changed, "the pull compensation of a fill is the same at both ends, in steps of 0.1 mm");
        }
        if s.length_mm.is_some() && !o.guessed.iter().any(|g| g == "stitch.length_mm") {
            self.say("stitch-length-left-out", Severity::Lost, "how long the stitches of a fill are; Embird's usual pattern decides that");
        }
        // rows run both ways, so 100 degrees is the same as -80
        let angle = 90.0 - (90.0 - s.angle_deg.unwrap_or(0.0)).rem_euclid(180.0);
        if (angle - angle.round()).abs() > 0.05 {
            self.say("angle-rounded", Severity::Changed, "the angle of a fill is a whole number of degrees");
        }
        block[14..16].copy_from_slice(&(angle.round() as i16).to_le_bytes());
        if let Some(own) = o.ext.get("eof") {
            let number = |v: &serde_json::Value| v.as_i64().and_then(|v| i16::try_from(v).ok());
            if let Some(v) = own.get("pattern").and_then(number) {
                block[12..14].copy_from_slice(&v.to_le_bytes());
            }
        }
        if o.kind == ObjectKind::Fill {
            self.under_fill(o, angle, &mut block);
        }
        let mut nodes: Vec<Node> = vec![];
        for a in areas {
            nodes.extend(edge(&a.outline, false)?);
            for h in &a.holes {
                nodes.extend(edge(h, true)?);
            }
        }
        if !nodes.is_empty() {
            self.items.push(Item { kind: FILL, color, group, settings: Some(block), more: Some(more), nodes });
        }
        Ok(())
    }

    /// Embird decides these by itself.
    fn under(&mut self, u: &Underlay) {
        if u.inset_mm.is_some() || u.length_mm.is_some() {
            self.say("underlay-changed", Severity::Changed, "how far the underlay stays from the edge and how long its stitches are; Embird decides that");
        }
    }

    fn under_fill(&mut self, o: &Object, angle: f64, block: &mut [u8]) {
        let Some(Underlays::List(all)) = &o.underlay else { return };
        block[8..11].fill(0);
        let mut free = 0;
        for u in all {
            self.under(u);
            match u.kind {
                UnderlayKind::Edge => block[8] = 1,
                UnderlayKind::Rows | UnderlayKind::Zigzag if free < 2 => {
                    // rows run both ways
                    let turn = 90.0 - (90.0 - u.angle_deg.unwrap_or(angle + 90.0)).rem_euclid(180.0);
                    block[9 + free] = 1;
                    block[16 + 2 * free..18 + 2 * free].copy_from_slice(&(turn.round() as i16).to_le_bytes());
                    if let Some(v) = u.spacing_mm.as_ref().and_then(Size::value) {
                        block[24 + 2 * free] = tenths(v, 1.0);
                    }
                    free += 1;
                }
                _ => self.say("underlay-left-out", Severity::Lost, "a part of the underlay that Embird doesn't have"),
            }
        }
    }

    fn under_column(&mut self, o: &Object, block: &mut [u8]) {
        let Some(Underlays::List(all)) = &o.underlay else { return };
        block[5] = 0;
        block[7..10].fill(0);
        for u in all {
            self.under(u);
            match u.kind {
                UnderlayKind::Center => block[7] = 1,
                UnderlayKind::Edge => block[8] = 1,
                UnderlayKind::Zigzag => {
                    block[9] = 1;
                    // as many lines across as before; Embird's zigzag always goes there and back
                    if let Some(v) = u.spacing_mm.as_ref().and_then(Size::value) {
                        block[19] = tenths(v / f64::from(u.repeats.unwrap_or(1).max(1)), 1.0);
                    }
                }
                UnderlayKind::Rows => self.say("underlay-left-out", Severity::Lost, "a part of the underlay that Embird doesn't have"),
            }
        }
    }

    fn satin(&mut self, o: &Object, s: &Stitch, color: u8, group: u8) -> Result<(), String> {
        let ring = |d: &str| Ok::<_, String>(o.closed == Some(true) || one(d)?.closed);
        let (rails, rungs, closed) = if let Some(r) = &o.rails {
            (Some(r.clone()), o.rungs.clone(), ring(&r[0])?)
        } else if let Some(a) = &o.outline {
            match column(a, &o.rungs) {
                Some((r, lines)) => (Some(r), lines, !a.holes.is_empty()),
                None => (None, vec![], false),
            }
        } else {
            let line = o.center.as_deref().ok_or_else(|| format!("{}: a satin without a shape", o.id))?;
            let center = Path { closed: ring(line)?, ..one(line)? };
            if length(&center.points()) < 1e-2 {
                return Err(format!("{}: a satin without a length", o.id));
            }
            (Some(widened(&center, o.width_mm.unwrap_or(1.0)).map(|p| p.text())), vec![], false)
        };
        let Some(mut rails) = rails else {
            let area = o.outline.clone().unwrap_or_default();
            // twice as many rows in a fill for the same density
            let half = |v: f64| Size::Fixed(zigzag(s, v) / 2.0);
            let spacing = s.spacing_mm.as_ref().and_then(Size::value).map(half);
            let like = Stitch { spacing_mm: spacing, pull_mm: s.pull_mm, pull_percent: s.pull_percent, ..Default::default() };
            self.say("satin-directions", Severity::Changed, "a satin whose shape isn't one plain column; Embird finds the directions of its stitches by itself");
            let mut more = REST_OF_FILL.to_vec();
            more[6] = 1;
            if let Some(Underlays::List(all)) = &o.underlay {
                if all.is_empty() {
                    more[7] = 0;
                } else {
                    self.say("underlay-automatic", Severity::Changed, "Embird chooses the underlay of these satins");
                }
            }
            return self.fill(o, &like, &[area], more, color, group);
        };
        if parallel(s) {
            self.say("parallel-became-zigzag", Severity::Changed, "parallel lines across a satin became a zigzag; it needs as much thread as before");
        }
        let (mm, percent) = (s.pull_mm.unwrap_or_default(), s.pull_percent.unwrap_or_default());
        let mut rungs = rungs;
        let mut more = REST_OF_COLUMN.to_vec();
        more[1] = 0;
        // Embird's own setting if it can say it, otherwise the shape
        if percent == [0.0; 2] && mm[0] == mm[1] && (f64::from(tenths(mm[0], 0.0)) * 0.1 - mm[0]).abs() < 0.011 {
            more[1] = tenths(mm[0], 0.0);
        } else {
            if let Some(new) = moved(&rails, &rungs, |w| [0, 1].map(|i| mm[i] + w * percent[i] / 100.0)) {
                (rails, rungs) = new;
                self.say("sides-moved", Severity::Changed, "the pull compensation of a satin is part of its shape now");
            }
        }
        let [a, b] = [one(&rails[0])?, one(&rails[1])?].map(|p| closing(Path { closed, ..p }));
        let (a, b) = if o.center.is_some() || fits(&a, &b, &rungs) { (a, b) } else { paired(&a, &b, &rungs, closed) };
        let nodes = sides(&a, &b).ok_or_else(|| format!("{}: the sides of a satin don't belong together", o.id))?;
        let mut block = USUAL_COLUMN.to_vec();
        if let Some(v) = s.spacing_mm.as_ref().and_then(Size::value) {
            let v = zigzag(s, v);
            self.density(o, &mut block, v * 10.0);
        }
        self.under_column(o, &mut block);
        if s.split_mm.is_some() {
            self.say("split-left-out", Severity::Lost, "how long a satin stitch may be; Embird decides that");
        }
        self.items.push(Item { kind: COLUMN, color, group, settings: Some(block), more: Some(more), nodes });
        Ok(())
    }

    fn file(&mut self, title: &str, doc: &Document) -> Result<Vec<u8>, String> {
        let all = || self.items.iter().flat_map(|i| &i.nodes).flat_map(|n| &n.pieces).flat_map(|p| [Some(p.from), Some(p.to), p.half]).flatten();
        let (mut low, mut high) = ([f64::MAX; 2], [f64::MIN; 2]);
        for p in all() {
            for i in 0..2 {
                (low[i], high[i]) = (low[i].min(p[i]), high[i].max(p[i]));
            }
        }
        let size = [0, 1].map(|i| high[i] - low[i]);
        if size.iter().any(|v| *v > LARGEST) {
            return Err(format!("the design is {:.0} x {:.0} mm; this kind of file has room for {LARGEST} x {LARGEST} mm", size[0], size[1]));
        }
        // The middle of the hoop is the middle of the page, with some room around the design. Without a place of its own the design goes there.
        let page = |hoop: Point| {
            let room = [0, 1].map(|i| 2.0 * (high[i] - hoop[i]).max(hoop[i] - low[i]));
            room.map(|v| if v > PAGE { ((v + 5.0) / 10.0).ceil() * 10.0 } else { PAGE })
        };
        let middle = [0, 1].map(|i| (low[i] + high[i]) / 2.0);
        let mut hoop = doc.hoop_center.unwrap_or(middle);
        if page(hoop).iter().any(|v| *v > LARGEST) {
            self.warnings.extend(lost(doc, "a page this large doesn't fit in the file, so Restitcher"));
            hoop = middle;
        }
        let page = page(hoop);
        let shift = [0, 1].map(|i| page[i] / 2.0 - hoop[i]);
        let at = |p: Point| [0, 1].map(|i| ((p[i] + shift[i]) * UNITS).round().clamp(0.0, 65535.0) as u16);

        let count = |n: usize| u32::try_from(n).map_err(|_| "the design is too large".to_string());
        let nodes = count(self.items.iter().map(|i| i.nodes.len()).sum())?;
        let ends = [low, high].map(|p| [0, 1].map(|i| ((p[i] + shift[i]) * 10.0) as f32));
        let mut b = self.head(title, page, ends, [nodes, count(self.items.len())?], |p| [0, 1].map(|i| (p[i] - low[i]) / size[0].max(size[1]).max(1e-3)));
        let mut end = 0;
        for i in &self.items {
            end += i.nodes.len() as u32;
            b.extend([i.color, i.kind[0], i.group]);
            b.extend(end.to_le_bytes());
            b.push(i.kind[1]);
            // on = the usual settings
            let two = [FILL, COLUMN, LINE].contains(&i.kind);
            b.push(u8::from(i.settings.is_none()) | u8::from(two && i.more.is_none()) << 1);
            b.extend(i.settings.iter().chain(&i.more).flatten());
        }
        for n in self.items.iter().flat_map(|i| &i.nodes) {
            let bent = n.pieces.iter().enumerate().map(|(k, p)| u8::from(p.half.is_some()) << k).sum::<u8>();
            b.extend([n.kind, bent | if n.first { 0 } else { 12 }]);
            for p in &n.pieces {
                let start = n.first.then_some(p.from);
                b.extend([start, Some(p.to), p.half].into_iter().flatten().flat_map(at).flat_map(u16::to_le_bytes));
            }
        }
        Ok(b)
    }

    /// Everything before the objects. `ends`: smallest and largest x and y in 0.1 mm; `share`: where a point is, from 0 to 1.
    fn head(&self, title: &str, page: Point, ends: [[f32; 2]; 2], counts: [u32; 2], share: impl Fn(Point) -> Point) -> Vec<u8> {
        let mut b = b" Embird Compact Format v2.0".to_vec();
        b.resize(0x21, b' ');
        for part in 0..3 {
            b.extend((0..COLORS).map(|i| self.colors.get(i).map_or(spare(i), |c| c.1)[part]));
        }
        b.extend([5, 0]);
        b.extend([40, 0, 1, 0].repeat(5));
        b.resize(0xd8, 0);
        b.extend(100u16.to_le_bytes());
        b.extend(page.iter().flat_map(|v| ((v * 10.0) as u32).to_le_bytes()));
        b.extend([1, 0, 0, 0]);
        let mut numbers = |all: &[f32]| b.extend(all.iter().flat_map(|v| v.to_le_bytes()));
        numbers(&[1e11, 1e11, -1e11, -1e11, 0.0, 0.0, 0.0, 0.0, -2e9, -2e9, 1.0, 1.0]);
        let [low, high] = ends;
        numbers(&[low[0], high[0], low[1], high[1], low[0], high[0], low[1], high[1]]);
        let joined = u8::from(self.items.iter().any(|i| i.group > 1));
        b.extend([1, 1, 0, joined, 0, 0, 0, 1, 0, 2, 0, 1, 0, 5, 0, 3, 0]);
        b.extend(counts.iter().flat_map(|v| v.to_le_bytes()));
        b.extend(0u32.to_le_bytes()); // not sewn yet
        let name: Vec<u8> = title.chars().take(LONGEST_NAME).map(crate::file::byte).collect();
        b.push(name.len() as u8);
        b.extend(name);
        b.resize(0x20a, 0);
        b.extend([1; 9]);
        b.extend(self.preview(share));
        b.extend([1, 1, 0, 0, 1, 10, 0]);
        b.extend(USUAL_FILL);
        b.extend(REST_OF_FILL);
        for _ in 0..3 {
            b.extend(USUAL_COLUMN);
            b.extend(REST_OF_COLUMN);
        }
        b.extend(USUAL_LINE);
        b.extend(REST_OF_LINE);
        b.extend(USUAL_CONNECTION);
        b.extend([50, 5]);
        b.extend([0, 20].repeat(5));
        // ten patterns the user can fill in, all empty
        for (n, size) in [(1, 40u16), (2, 40), (-2, 80), (-1, 80), (0, 80), (1, 80), (2, 80), (3, 80), (4, 80), (5, 80)] {
            let name = format!("User Defined {n}");
            b.extend([1, 0, name.len() as u8]);
            b.extend(name.bytes());
            b.resize(b.len() + 23 - name.len(), 0);
            b.extend(1u32.to_le_bytes());
            b.extend([size; 3].iter().flat_map(|v| v.to_le_bytes()));
            b.extend([0; 4]);
            b.extend(crate::file::PATTERN_END);
        }
        b
    }

    /// 32 x 32 color numbers, column by column.
    fn preview(&self, share: impl Fn(Point) -> Point) -> Vec<u8> {
        let mut picture = vec![0; PREVIEW * PREVIEW];
        let cell = |v: f64| ((v * PREVIEW as f64) as usize).min(PREVIEW - 1);
        for i in &self.items {
            let rings: Vec<Vec<Point>> = if i.kind == FILL {
                i.nodes.chunk_by(|a, _| a.kind != 0x24).map(|r| r.iter().map(|n| share(n.pieces[0].from)).collect()).collect()
            } else if i.kind == COLUMN {
                i.nodes.iter().map(|n| [n.pieces[0].from, n.pieces[0].to, n.pieces[1].to, n.pieces[1].from].map(&share).to_vec()).collect()
            } else {
                vec![]
            };
            for (k, place) in picture.iter_mut().enumerate() {
                let p = [k / PREVIEW, k % PREVIEW].map(|v| (v as f64 + 0.5) / PREVIEW as f64);
                let within = rings.iter().filter(|r| inside(r, p)).count();
                if if i.kind == FILL { within % 2 == 1 } else { within > 0 } {
                    *place = i.color;
                }
            }
            for p in i.nodes.iter().flat_map(|n| &n.pieces).flat_map(|p| (0..=8).map(|t| p.at(f64::from(t) / 8.0))) {
                let [x, y] = share(p).map(cell);
                picture[PREVIEW * x + y] = i.color;
            }
        }
        picture
    }
}
