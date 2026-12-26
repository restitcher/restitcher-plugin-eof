//! From what is in the file to the embroidery intent format.
//!
//! Density 4.0 is 0.2 mm between the rows of a fill (Embird's public manual). In a satin the stitches on the same side are 0.4 mm apart. Embird
//! sews it as a zigzag; in one of the version 26 files the finished stitches are parallel lines instead, with a small step along the side.

use crate::file::{Design, Kind, Piece, Shape};
use crate::satin;
use embroidery_intent::{After, Area, Document, Object, ObjectKind, Point, Severity, Size, Stitch, Thread, Underlay, UnderlayKind, Underlays, Warning};
use serde_json::{json, Map, Value};

const DENSITY: f64 = 4.0; // what Embird starts with

pub fn document(design: &Design) -> Document {
    let mut out = Out { design, doc: Document::design("eof"), objects: vec![], found: 0, no_directions: 0 };
    out.doc.source.format_version = Some(design.version.clone());
    out.doc.title = Some(design.name.clone()).filter(|n| !n.is_empty() && n != "Design Name");
    for o in &design.objects {
        out.add(o);
    }
    let unknown = design.objects.iter().filter(|o| o.kind == Kind::Outline && !matches!(o.sample, Some(SINGLE | TRIPLE))).count() as u32;
    if unknown > 0 {
        let text = "outlines are read as a plain running line; Embird may sew them as satin or a pattern";
        out.warn("outline-style-unknown", text.into(), Some(unknown));
    }
    if design.objects.iter().any(|o| o.kind == Kind::Fill && !o.as_satin) {
        out.warn("fill-pattern", "Embird's fill patterns have no match elsewhere; a plain fill with 4 mm stitches is used".into(), None);
    }
    if out.found > 0 {
        let text = "Embird finds the columns of these satins by itself; here they were taken from its finished stitches";
        out.warn("satin-from-stitches", text.into(), Some(out.found));
    }
    if out.no_directions > 0 {
        let text = "Embird works out the stitch angles in these columns by itself and the file has no stitches to take them from; they are spread evenly";
        out.warn("satin-angles-unknown", text.into(), Some(out.no_directions));
    }
    if design.lost_openings > 0 {
        out.warn("opening-without-fill", "openings that don't follow a fill are left out".into(), Some(design.lost_openings));
    }
    out.doc.objects = Some(out.objects);
    // The middle of the hoop is the middle of the page. A page without a size that makes sense says nothing.
    if design.page.iter().all(|v| (1.0..5000.0).contains(v)) {
        let _ = plugin_common::place::put(&mut out.doc, design.page.map(|v| v / 2.0)); // it only fails for paths that aren't ours
    }
    out.doc.ext.insert("eof".into(), ext(json!({"stitches": design.stitches})));
    out.doc
}

struct Out<'a> {
    design: &'a Design,
    doc: Document,
    objects: Vec<Object>,
    /// How many satins got their sides from stitches.
    found: u32,
    /// How many automatic columns have no stitches to take the directions from.
    no_directions: u32,
}

impl Out<'_> {
    fn warn(&mut self, code: &str, text: String, count: Option<u32>) {
        self.doc.warnings.push(Warning { count, ..Warning::new(code, Severity::Changed, None, text) });
    }

    fn thread(&mut self, o: &crate::file::Object) -> String {
        let hex = o.rgb.as_ref().or(self.design.colors.get(usize::from(o.color))).cloned();
        if hex.is_none() {
            self.warn("color-unknown", format!("color number {} is not in the file's color table; black is used", o.color), None);
        }
        let hex = hex.unwrap_or("#000000".into());
        // in newer files objects with the same number can have different colors
        let id = if o.rgb.is_some() { format!("t{}-{}", o.color, &hex[1..]) } else { format!("t{}", o.color) };
        if !self.doc.palette.iter().any(|t| t.id == id) {
            self.doc.palette.push(Thread { id: id.clone(), hex, ..Default::default() });
        }
        id
    }

    fn push(&mut self, from: &crate::file::Object, kind: ObjectKind, group: Value, o: Object) {
        let thread = self.thread(from);
        let id = format!("o{}", self.objects.len() + 1);
        let ext = [("eof".to_string(), ext(group))].into();
        self.objects.push(Object { id, kind, thread: Some(thread), after: Some(After::Auto), ext, ..o });
    }

    /// A fill that Embird sews as satin: columns if its stitches show them, otherwise the shape.
    fn shape_as_satin(&mut self, o: &crate::file::Object, areas: Vec<Area>, group: &Value) {
        let block = o.settings.as_deref().or(self.design.fill.as_deref());
        let (density, _) = density(block);
        let stitch = |pattern| Some(Stitch { pull_mm: pull(o), ..satin_stitch(density, pattern) });
        let underlay = Some(Underlays::Auto("auto".into()));
        let ring = |d: &str| satin::ring_area(&corners(d));
        let size: f64 = areas.iter().map(|a| ring(&a.outline) - a.holes.iter().map(|h| ring(h)).sum::<f64>()).sum();
        if let Some(columns) = satin::columns(&o.sewn, size) {
            self.found += 1;
            for lines in columns {
                let side = |i: usize| lines.iter().map(|l| l[i]).map(|p| format!("{},{}", round(p[0]), round(p[1]))).collect::<Vec<_>>();
                self.push(o, ObjectKind::Satin, group.clone(), Object {
                    rails: Some([0, 1].map(|i| format!("M {}", side(i).join(" L ")))),
                    rungs: lines.iter().map(|l| l.map(round_point)).collect(),
                    stitch: stitch(PARALLEL),
                    underlay: underlay.clone(),
                    guessed: list(&[("rails", true), ("rungs", true), ("underlay", true)]),
                    ..Default::default()
                });
            }
            return;
        }
        for area in areas {
            self.push(o, ObjectKind::Satin, group.clone(), Object {
                outline: Some(area),
                stitch: stitch(None),
                underlay: underlay.clone(),
                guessed: list(&[("underlay", true)]),
                ..Default::default()
            });
        }
    }

    fn add(&mut self, o: &crate::file::Object) {
        let group = json!({"group": o.group});
        let settings = o.settings.as_deref();
        match (&o.shape, o.kind) {
            (Shape::Column(pieces), _) => {
                let (density, guess) = density(settings);
                for part in chains(pieces, |a, b| near(a[0].to, b[0].from) && near(a[1].to, b[1].from)) {
                    let sides = [0, 1].map(|i| part.iter().map(|p| p[i]).collect::<Vec<_>>());
                    let ring = part.len() > 2 && sides.iter().all(|s| near(s[0].from, s[s.len() - 1].to));
                    let mut rungs: Vec<[Point; 2]> = part.iter().map(|p| p.map(|p| p.from)).collect();
                    if !ring {
                        rungs.push(part[part.len() - 1].map(|p| p.to));
                    }
                    // Embird sews a zigzag now; older ones went straight across, and the stitches in the file show it
                    let mut pattern = None;
                    let mut measured = false;
                    if !o.sewn.is_empty() {
                        let [a, b] = sides.each_ref().map(|s| drawn(s));
                        let (lines, crossings) = satin::directions(&o.sewn, [&a, &b]);
                        let long = (length(&a) + length(&b)) / 2.0;
                        if crossings as f64 * density * 0.1 <= TWICE * long {
                            pattern = PARALLEL;
                        }
                        if !lines.is_empty() && !ring {
                            (rungs, measured) = (lines, true);
                        }
                    }
                    if o.automatic && !measured {
                        rungs.clear();
                        self.no_directions += 1;
                    }
                    rungs.retain(|[a, b]| !near(*a, *b));
                    let underlay = settings.map_or(Underlays::Auto("auto".into()), under_column);
                    self.push(o, ObjectKind::Satin, group.clone(), Object {
                        rails: Some(sides.map(|s| path(&s, ring))),
                        rungs: rungs.into_iter().map(|r| r.map(round_point)).collect(),
                        stitch: Some(Stitch { pull_mm: pull(o), ..satin_stitch(density, pattern) }),
                        guessed: list(&[("rungs", measured), ("stitch.spacing_mm", guess), ("underlay", matches!(underlay, Underlays::Auto(_)))]),
                        underlay: Some(underlay),
                        ..Default::default()
                    });
                }
            }
            (Shape::Edges(edges, openings), _) if o.as_satin => self.shape_as_satin(o, areas(edges, openings), &group),
            (Shape::Edges(edges, openings), _) => {
                let block = settings.or(self.design.fill.as_deref());
                let (density, guess) = density(block);
                let number = |i: usize| block.map(|b| i16::from_le_bytes([b[i], b[i + 1]]));
                self.push(
                    o,
                    ObjectKind::Fill,
                    json!({"group": o.group, "pattern": number(12).unwrap_or(0)}),
                    Object {
                        areas: areas(edges, openings),
                        stitch: Some(Stitch {
                            spacing_mm: Some(Size::Fixed(round(density * 0.05))),
                            angle_deg: Some(number(14).unwrap_or(0).into()),
                            length_mm: Some(Size::Fixed(4.0)),
                            pull_mm: pull(o),
                            ..Default::default()
                        }),
                        underlay: Some(block.map_or(Underlays::Auto("auto".into()), under_fill)),
                        guessed: list(&[
                            ("stitch.spacing_mm", guess),
                            ("stitch.angle_deg", block.is_none()),
                            ("stitch.length_mm", true),
                            ("underlay", block.is_none()),
                        ]),
                        ..Default::default()
                    },
                );
            }
            (Shape::Line(pieces), kind) => {
                for part in chains(pieces, |a, b| near(a.to, b.from)) {
                    if kind == Kind::Manual {
                        let points = std::iter::once(part[0].from).chain(part.iter().map(|p| p.to)).map(round_point).collect();
                        self.push(o, ObjectKind::Manual, group.clone(), Object { points, ..Default::default() });
                        continue;
                    }
                    let (name, given, usual) = match kind {
                        Kind::Connection => ("connection", settings.map(|s| f64::from(s[1]) / 10.0), 2.5),
                        _ => ("outline", settings.filter(|_| o.sample.is_some()).map(|s| f64::from(s[3]) / 10.0), 2.0),
                    };
                    let bean = (o.sample == Some(TRIPLE)).then_some(1);
                    self.push(o, ObjectKind::Run, group.clone(), Object {
                        name: Some(name.into()),
                        path: Some(path(part, false)),
                        stitch: Some(Stitch { length_mm: Some(Size::Fixed(given.unwrap_or(usual))), bean, ..Default::default() }),
                        guessed: list(&[("stitch.length_mm", given.is_none())]),
                        ..Default::default()
                    });
                }
            }
        }
    }
}

fn ext(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap_or_default()
}

fn list(fields: &[(&str, bool)]) -> Vec<String> {
    fields.iter().filter(|f| f.1).map(|f| f.0.to_string()).collect()
}

/// The density in a block of settings, or the usual one; `true` if it isn't from the file.
fn density(block: Option<&[u8]>) -> (f64, bool) {
    match block.map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])) {
        Some(v) if (0.5..=200.0).contains(&v) => (v.into(), false),
        _ => (DENSITY, true),
    }
}

/// From this many lines across for every one expected, a column goes back the same way (it would be 2, but the narrow ends don't; seen: up to 1.25 and from 1.38).
const TWICE: f64 = 1.3;

fn length(line: &[Point]) -> f64 {
    line.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum()
}

/// Embird's samples for a line: a running stitch and a bean stitch.
pub const SINGLE: u8 = 1;
pub const TRIPLE: u8 = 2;

/// Straight across, a step along the side, straight back.
const PARALLEL: Option<&str> = Some("parallel");

/// Both kinds have their stitches `density` x 0.1 mm apart on the same side.
fn satin_stitch(density: f64, pattern: Option<&str>) -> Stitch {
    Stitch { spacing_mm: Some(Size::Fixed(round(density * 0.1))), pattern: pattern.map(Into::into), ..Default::default() }
}

fn pull(o: &crate::file::Object) -> Option<[f64; 2]> {
    (o.pull > 0).then(|| [round(f64::from(o.pull) * 0.1); 2])
}

/// The underlay of a column: at 5 whether Embird chooses it, at 7, 8 and 9 the kinds, at 19 how close the zigzag is.
fn under_column(block: &[u8]) -> Underlays {
    if block[5] != 0 {
        return Underlays::Auto("auto".into());
    }
    let kind = |i: usize, kind| (block[i] != 0).then(|| Underlay { kind, ..Default::default() });
    // it goes there and back, across every so many 0.1 mm
    let zigzag = kind(9, UnderlayKind::Zigzag)
        .map(|u| Underlay { spacing_mm: Some(Size::Fixed(round(f64::from(block[19]) * 0.2))), repeats: Some(2), ..u });
    Underlays::List([kind(7, UnderlayKind::Center), kind(8, UnderlayKind::Edge), zigzag].into_iter().flatten().collect())
}

/// The underlay of a fill: an edge (at 8), then rows in up to two directions (at 9 and 10, the angles at 16 and 18, the distances at 24 and 26).
fn under_fill(block: &[u8]) -> Underlays {
    let edge = (block[8] != 0).then(|| Underlay { kind: UnderlayKind::Edge, ..Default::default() });
    let rows = [0, 1].map(|i| {
        (block[9 + i] != 0).then(|| Underlay {
            kind: UnderlayKind::Rows,
            angle_deg: Some(i16::from_le_bytes([block[16 + 2 * i], block[17 + 2 * i]]).into()),
            spacing_mm: Some(Size::Fixed(round(f64::from(block[24 + 2 * i]) * 0.1))),
            ..Default::default()
        })
    });
    Underlays::List(edge.into_iter().chain(rows.into_iter().flatten()).collect())
}

/// The points along a line, close together where it bends.
fn drawn(pieces: &[Piece]) -> Vec<Point> {
    let mut out = vec![pieces[0].from];
    for p in pieces {
        if let Some(half) = p.half {
            let control = [0, 1].map(|i| 2.0 * half[i] - (p.from[i] + p.to[i]) / 2.0);
            out.extend((1..16).map(|k| f64::from(k) / 16.0).map(|t| {
                [0, 1].map(|i| (1.0 - t) * (1.0 - t) * p.from[i] + 2.0 * t * (1.0 - t) * control[i] + t * t * p.to[i])
            }));
        }
        out.push(p.to);
    }
    out
}

fn near(a: Point, b: Point) -> bool {
    (a[0] - b[0]).abs() < 0.02 && (a[1] - b[1]).abs() < 0.02
}

/// Split where a piece doesn't start at the end of the one before.
fn chains<T>(pieces: &[T], joined: impl Fn(&T, &T) -> bool) -> impl Iterator<Item = &[T]> {
    pieces.chunk_by(joined)
}

/// Embird leaves out what is inside an edge that runs the other way round than the one around it. An edge inside another that runs the same way
/// changes nothing.
/// An opening always is a hole.
fn areas(edges: &[Vec<Piece>], openings: &[Vec<Piece>]) -> Vec<Area> {
    let rings: Vec<Vec<Point>> = edges.iter().map(|e| e.iter().map(|p| p.from).collect()).collect();
    let way = |r: &[Point]| if turning(r) < 0.0 { -1 } else { 1 };
    let mut out: Vec<(Area, Vec<Point>)> = vec![];
    let mut holes = vec![];
    for (i, e) in edges.iter().enumerate() {
        let around: i32 = rings.iter().enumerate().filter(|(k, r)| *k != i && inside(e[0].to, r)).map(|(_, r)| way(r)).sum();
        if around == 0 {
            out.push((Area { outline: path(e, true), holes: vec![] }, rings[i].clone()));
        } else if around + way(&rings[i]) == 0 {
            holes.push(e);
        }
    }
    for e in holes {
        // the smallest one around it
        let size = |a: &&mut (Area, Vec<Point>)| (turning(&a.1).abs() * 1e4) as u64;
        if let Some((area, _)) = out.iter_mut().filter(|(_, corners)| inside(e[0].to, corners)).min_by_key(size) {
            area.holes.push(path(e, true));
        }
    }
    for e in openings {
        let around = out.iter().position(|(_, corners)| inside(e[0].to, corners)).unwrap_or(0);
        if let Some((area, _)) = out.get_mut(around) {
            area.holes.push(path(e, true));
        }
    }
    out.into_iter().map(|a| a.0).collect()
}

/// Twice the area of a ring; the sign says which way round it runs.
fn turning(ring: &[Point]) -> f64 {
    ring.iter().zip(ring.iter().cycle().skip(1)).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum()
}

fn inside(p: Point, ring: &[Point]) -> bool {
    let next = ring.iter().cycle().skip(1);
    ring.iter().zip(next).filter(|([x1, y1], [x2, y2])| (*y1 > p[1]) != (*y2 > p[1]) && p[0] < (x2 - x1) * (p[1] - y1) / (y2 - y1) + x1).count() % 2
        == 1
}

/// To a ten-thousandth of a millimetre.
fn round(v: f64) -> f64 {
    format!("{v:.4}").parse().unwrap_or(v)
}

/// The points on a path that this file wrote; curves count as straight.
fn corners(d: &str) -> Vec<Point> {
    let numbers = |s: &str| s.split_once(',').and_then(|(x, y)| Some([x.parse().ok()?, y.parse().ok()?]));
    d.split(['M', 'L', 'C', 'Z']).filter_map(|part| numbers(part.split_whitespace().last()?)).collect()
}

fn round_point(p: Point) -> Point {
    p.map(round)
}

fn path(pieces: &[Piece], close: bool) -> String {
    let at = |p: Point| format!("{},{}", round(p[0]), round(p[1]));
    let mut d = format!("M {}", at(pieces[0].from));
    for p in pieces {
        match p.half {
            None => d += &format!(" L {}", at(p.to)),
            Some(half) => {
                // the curve with one control point that goes through `half`, written with two
                let control = [0, 1].map(|i| 2.0 * half[i] - (p.from[i] + p.to[i]) / 2.0);
                let [a, b] = [p.from, p.to].map(|end| [0, 1].map(|i| (end[i] + 2.0 * control[i]) / 3.0));
                d += &format!(" C {} {} {}", at(a), at(b), at(p.to));
            }
        }
    }
    if close {
        d += " Z";
    }
    d
}
