//! From what is in the file to the embroidery intent format.
//!
//! Density 4.0 is 0.2 mm between the rows of a fill (Embird's public manual). A satin has a line across every 0.4 mm. With the usual
//! pattern the lines are parallel, with a small step along the side in between; with others they go back the same way, so there are twice as many.
//! Measured in version 26; the older files have no finished stitches, so there the pattern decides.

use crate::file::{Design, Kind, Piece, Shape};
use crate::satin;
use embroidery_intent::{After, Area, Document, Object, ObjectKind, Point, Severity, Size, Stitch, Thread, Underlays, Warning};
use serde_json::{json, Map, Value};

const DENSITY: f64 = 4.0; // what Embird starts with
/// Where the settings of a column have its pattern. All 10 columns of version 26 with the usual one are sewn as parallel lines, the 11 with
/// another one aren't.
const PATTERN: usize = 27;
const USUAL_PATTERN: u8 = 5;

pub fn document(design: &Design) -> Document {
    let mut out = Out { design, doc: Document::design("eof"), objects: vec![], found: 0, no_directions: 0 };
    out.doc.source.format_version = Some(design.version.clone());
    out.doc.title = Some(design.name.clone()).filter(|n| !n.is_empty() && n != "Design Name");
    for o in &design.objects {
        out.add(o);
    }
    let count = |kind| design.objects.iter().filter(|o| o.kind == kind).count() as u32;
    if count(Kind::Outline) > 0 {
        let text = "outlines are read as a plain running line; Embird may sew them as satin or a pattern";
        out.warn("outline-style-unknown", text.into(), Some(count(Kind::Outline)));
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
        let stitch = Some(across(density));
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
                    stitch: stitch.clone(),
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
                stitch: stitch.clone(),
                underlay: underlay.clone(),
                guessed: list(&[("underlay", true)]),
                ..Default::default()
            });
        }
    }

    fn add(&mut self, o: &crate::file::Object) {
        let group = json!({"group": o.group});
        let auto = || Some(Underlays::Auto("auto".into()));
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
                    let mut stitch = across(density);
                    let mut measured = false;
                    if o.sewn.is_empty() {
                        if settings.is_some_and(|b| b[PATTERN] != USUAL_PATTERN) {
                            stitch.pattern = None;
                        }
                    } else {
                        let [a, b] = sides.each_ref().map(|s| drawn(s));
                        let (lines, crossings) = satin::directions(&o.sewn, [&a, &b]);
                        let long = (length(&a) + length(&b)) / 2.0;
                        if crossings as f64 * density * 0.1 > TWICE * long {
                            stitch.pattern = None;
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
                    self.push(o, ObjectKind::Satin, group.clone(), Object {
                        rails: Some(sides.map(|s| path(&s, ring))),
                        rungs: rungs.into_iter().map(|r| r.map(round_point)).collect(),
                        stitch: Some(stitch),
                        underlay: auto(),
                        guessed: list(&[("rungs", measured), ("stitch.spacing_mm", guess), ("underlay", true)]),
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
                    json!({
                        "group": o.group,
                        "pattern": number(12).unwrap_or(0),
                        "underlay_angles_deg": [number(16).unwrap_or(50), number(18).unwrap_or(-50)],
                    }),
                    Object {
                        areas: areas(edges, openings),
                        stitch: Some(Stitch {
                            spacing_mm: Some(Size::Fixed(round(density * 0.05))),
                            angle_deg: Some(number(14).unwrap_or(0).into()),
                            length_mm: Some(Size::Fixed(4.0)),
                            ..Default::default()
                        }),
                        underlay: auto(),
                        guessed: list(&[
                            ("stitch.spacing_mm", guess),
                            ("stitch.angle_deg", block.is_none()),
                            ("stitch.length_mm", true),
                            ("underlay", true),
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
                        _ => ("outline", None, 2.0),
                    };
                    self.push(o, ObjectKind::Run, group.clone(), Object {
                        name: Some(name.into()),
                        path: Some(path(part, false)),
                        stitch: Some(Stitch { length_mm: Some(Size::Fixed(given.unwrap_or(usual))), ..Default::default() }),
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

/// Straight across, a step along the side, straight back.
fn across(density: f64) -> Stitch {
    Stitch { spacing_mm: Some(Size::Fixed(round(density * 0.1))), pattern: Some("parallel".into()), ..Default::default() }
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

/// An edge that starts inside an earlier one is a hole in it.
/// An opening always is one.
fn areas(edges: &[Vec<Piece>], openings: &[Vec<Piece>]) -> Vec<Area> {
    let mut out: Vec<(Area, Vec<Point>)> = vec![];
    for e in edges {
        match out.iter_mut().find(|(_, corners)| inside(e[0].to, corners)) {
            Some((area, _)) => area.holes.push(path(e, true)),
            None => out.push((Area { outline: path(e, true), holes: vec![] }, e.iter().map(|p| p.from).collect())),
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
