//! The files here are built by hand, byte by byte; nothing comes from Embird or its samples.

use crate::{file, intent};
use embroidery_intent::*;

struct Built<'a> {
    kind: &'a str,
    color: u8,
    flags: u8,
    settings: Vec<u8>,
    nodes: Vec<Vec<u8>>,
}

fn node(kind: u8, flags: u8, points: &[f64]) -> Vec<u8> {
    let units = points.iter().flat_map(|v| ((v * 120.0).round() as u16).to_le_bytes());
    [kind, flags].into_iter().chain(units).collect()
}

/// Density 4.0, a pattern, an angle, and an underlay: an edge and rows in two directions, 5 mm apart.
fn fill_settings(pattern: i16, angle: i16, under: [i16; 2]) -> Vec<u8> {
    let mut b = 4f32.to_le_bytes().to_vec();
    b.extend([0, 0, 0, 0, 1, 1, 1, 1]);
    b.extend([pattern, angle, under[0], under[1]].iter().flat_map(|v| v.to_le_bytes()));
    b.extend([0, 0, 0, 0, 50, 0, 50]);
    b.resize(37, 0);
    b
}

fn design(version: &str, objects: &[Built]) -> Vec<u8> {
    let mut b = vec![0; 0x640];
    let head = format!(" Embird Compact Format v{version}");
    b[..0x21].fill(b' ');
    b[..head.len()].copy_from_slice(head.as_bytes());
    for (i, color) in [[0x12, 0x34, 0x56], [255, 0, 0]].iter().enumerate() {
        for (k, v) in color.iter().enumerate() {
            b[0x21 + i + 49 * k] = *v;
        }
    }
    let nodes: usize = objects.iter().map(|o| o.nodes.len()).sum();
    for (i, v) in [nodes, objects.len(), 1234].iter().enumerate() {
        b[0x147 + 4 * i..0x14b + 4 * i].copy_from_slice(&(*v as u32).to_le_bytes());
    }
    b[0x153..0x158].copy_from_slice(b"\x04Test");
    b[0x61b..0x640].copy_from_slice(&fill_settings(0, 0, [50, -50]));
    b.extend(b"\x64\0");
    b.resize(b.len() + 60, 0);
    for i in 0..10 {
        b.extend(b"\x01\0\x0f");
        b.extend(format!("User Defined {i:02}").bytes());
        b.resize(b.len() + 20, 0);
        b.extend(b"\x88\x13\x10\x27\x88\x13");
    }
    let mut end = 0;
    for o in objects {
        end += o.nodes.len() as u32;
        let (kind, again) = match o.kind {
            "satin" => (0, 5),
            "outline" => (4, 8),
            "run" => (5, 11),
            "fill" => (6, 9),
            _ => (7, 7),
        };
        b.extend([o.color, kind, 0]);
        b.extend(end.to_le_bytes());
        b.push(again);
        if version.starts_with('3') {
            b.resize(b.len() + 40, 0);
        }
        b.push(o.flags);
        b.extend(&o.settings);
    }
    b.extend(objects.iter().flat_map(|o| o.nodes.concat()));
    b
}

fn square(by: f64) -> Vec<Vec<u8>> {
    let p = |x: f64, y: f64| [x + by, y + by];
    vec![
        node(0x23, 0, &[p(10.0, 10.0), p(30.0, 10.0)].concat()),
        node(0x23, 4, &p(30.0, 30.0)),
        node(0x23, 4, &p(10.0, 30.0)),
        node(0x24, 4, &p(10.0, 10.0)),
    ]
}
fn square_with_a_hole() -> Vec<Vec<u8>> {
    // the other way round than the square
    let hole = [node(0x23, 0, &[15.0, 15.0, 20.0, 20.0]), node(0x23, 4, &[20.0, 15.0]), node(0x24, 4, &[15.0, 15.0])];
    [square(0.0), hole.to_vec()].concat()
}
fn column() -> Vec<Vec<u8>> {
    vec![node(3, 1, &[0.0, 0.0, 10.0, 0.0, 5.0, 2.5, 0.0, 4.0, 10.0, 4.0]), node(4, 0x0c, &[20.0, 0.0, 20.0, 5.0])]
}
fn filled(nodes: Vec<Vec<u8>>) -> Built<'static> {
    Built { kind: "fill", color: 1, flags: 3, settings: vec![], nodes }
}
fn filled_its_own_way(nodes: Vec<Vec<u8>>) -> Built<'static> {
    Built { flags: 2, settings: fill_settings(5, 30, [80, -20]), ..filled(nodes) }
}
fn satin(color: u8) -> Built<'static> {
    Built { kind: "satin", color, flags: 3, settings: vec![], nodes: column() }
}

fn read(data: &[u8]) -> Result<Document, String> {
    let doc = intent::document(&file::parse(data)?);
    // what comes out must also pass the format's own checks
    assert_eq!(parse(&serde_json::to_string(&doc).unwrap()).as_ref(), Ok(&doc));
    Ok(doc)
}
fn objects(data: &[u8]) -> Vec<Object> {
    read(data).unwrap().objects.unwrap()
}
fn codes(doc: &Document) -> Vec<(&str, Option<u32>)> {
    doc.warnings.iter().map(|w| (w.code.as_str(), w.count)).collect()
}

#[test]
fn a_fill_with_a_hole() {
    for version in ["2.0", "2.1", "3.1"] {
        let doc = read(&design(version, &[filled_its_own_way(square_with_a_hole())])).unwrap();
        assert_eq!((doc.title.as_deref(), doc.source.format_version.as_deref()), (Some("Test"), Some(version)));
        assert_eq!(doc.palette, [Thread { id: "t1".into(), hex: "#ff0000".into(), ..Default::default() }]);
        assert_eq!(codes(&doc), [("fill-pattern", None)]);
        assert_eq!(doc.ext["eof"]["stitches"], 1234);
        let [o] = doc.objects.as_deref().unwrap() else { panic!() };
        let [area] = o.areas.as_slice() else { panic!() };
        assert_eq!(area.outline, "M 10,10 L 30,10 L 30,30 L 10,30 L 10,10 Z");
        assert_eq!(area.holes, ["M 15,15 L 20,20 L 20,15 L 15,15 Z"]);
        let stitch = o.stitch.as_ref().unwrap();
        assert_eq!((&stitch.spacing_mm, stitch.angle_deg), (&Some(Size::Fixed(0.2)), Some(30.0)));
        assert_eq!(o.guessed, ["stitch.length_mm"]);
        assert_eq!(serde_json::to_value(&o.ext["eof"]).unwrap(), serde_json::json!({"group": 0, "pattern": 5}));
        let rows = |angle| Underlay { kind: UnderlayKind::Rows, angle_deg: Some(angle), spacing_mm: Some(Size::Fixed(5.0)), ..Default::default() };
        let edge = Underlay { kind: UnderlayKind::Edge, ..Default::default() };
        assert_eq!(o.underlay, Some(Underlays::List(vec![edge, rows(80.0), rows(-20.0)])));
    }
}

#[test]
fn an_edge_inside_that_runs_the_same_way_is_no_hole() {
    let inner = [node(0x23, 0, &[15.0, 15.0, 20.0, 15.0]), node(0x23, 4, &[20.0, 20.0]), node(0x24, 4, &[15.0, 15.0])];
    let o = objects(&design("2.0", &[filled([square(0.0), inner.to_vec()].concat())]));
    assert_eq!((o[0].areas.len(), o[0].areas[0].holes.len()), (1, 0));
    // which one comes first doesn't matter
    let mut nodes = square_with_a_hole();
    nodes.rotate_left(4);
    let o = objects(&design("2.0", &[filled(nodes)]));
    assert_eq!((o[0].areas.len(), o[0].areas[0].holes.len()), (1, 1));
}

#[test]
fn two_separate_areas() {
    assert_eq!(objects(&design("2.0", &[filled([square(0.0), square(50.0)].concat())]))[0].areas.len(), 2);
}

#[test]
fn defaults_of_the_design() {
    let file = design("2.0", &[filled(square(0.0))]);
    let o = &objects(&file)[0];
    let stitch = o.stitch.as_ref().unwrap();
    assert_eq!((&stitch.spacing_mm, stitch.angle_deg), (&Some(Size::Fixed(0.2)), Some(0.0)));
    assert_eq!(o.guessed, ["stitch.length_mm"]);

    // without them, the values are ours and marked so
    let mut file = file;
    file[0x61b] = 1;
    assert_eq!(objects(&file)[0].guessed, ["stitch.spacing_mm", "stitch.angle_deg", "stitch.length_mm", "underlay"]);
}

#[test]
fn a_column_goes_through_its_halfway_point() {
    let o = &objects(&design("2.0", &[satin(0)]))[0];
    let [left, right] = o.rails.as_ref().unwrap();
    assert_eq!(right, "M 0,4 L 10,4 L 20,5");
    let n: Vec<f64> = left.split([' ', ',']).filter_map(|v| v.parse().ok()).collect();
    assert!(((n[1] + 3.0 * n[3] + 3.0 * n[5] + n[7]) / 8.0 - 2.5).abs() < 1e-3, "{left}");
    assert_eq!(o.rungs, [[[0.0, 0.0], [0.0, 4.0]], [[10.0, 0.0], [10.0, 4.0]], [[20.0, 0.0], [20.0, 5.0]]]);
    assert_eq!(o.stitch.as_ref().unwrap().spacing_mm, Some(Size::Fixed(0.4)));
    assert_eq!(o.guessed, ["stitch.spacing_mm", "underlay"]);
}

#[test]
fn a_column_that_closes_is_a_ring() {
    let nodes = vec![
        node(3, 0, &[10.0, 10.0, 20.0, 10.0, 13.0, 12.0, 17.0, 12.0]),
        node(3, 0x0c, &[15.0, 20.0, 15.0, 16.0]),
        node(4, 0x0c, &[10.0, 10.0, 13.0, 12.0]),
    ];
    let o = &objects(&design("2.0", &[Built { nodes, ..satin(0) }]))[0];
    assert_eq!(o.rails.as_ref().unwrap()[0], "M 10,10 L 20,10 L 15,20 L 10,10 Z");
    assert_eq!(o.rungs.len(), 3);
}

#[test]
fn order_colors_and_lines() {
    let run = Built { kind: "run", color: 0, flags: 0, settings: vec![0, 0x1f, 5], nodes: vec![node(0x21, 0, &[1.0, 1.0, 5.0, 1.0])] };
    let by_hand = vec![node(0x2c, 0, &[1.0, 2.0, 3.0, 4.0]), node(0x2c, 8, &[5.0, 6.0])];
    let manual = Built { kind: "manual", color: 0, flags: 1, settings: vec![], nodes: by_hand };
    let o = objects(&design("2.0", &[run, filled(square(0.0)), manual]));
    let order: Vec<_> = o.iter().map(|o| (o.id.as_str(), o.kind, o.thread.as_deref().unwrap())).collect();
    assert_eq!(order, [("o1", ObjectKind::Run, "t0"), ("o2", ObjectKind::Fill, "t1"), ("o3", ObjectKind::Manual, "t0")]);
    assert_eq!((o[0].stitch.as_ref().unwrap().length_mm.clone(), o[0].guessed.len()), (Some(Size::Fixed(3.1)), 0));
    assert_eq!(o[2].points, [[1.0, 2.0], [3.0, 4.0], [5.0, 6.0]]);
}

#[test]
fn an_outline_is_a_line_and_says_so() {
    let nodes = vec![node(0x20, 0, &[1.0, 1.0, 5.0, 1.0]), node(0x20, 0, &[9.0, 9.0, 12.0, 9.0])];
    for (version, flags) in [("2.0", 3), ("3.1", 7)] {
        let doc = read(&design(version, &[Built { kind: "outline", color: 0, flags, settings: vec![], nodes: nodes.clone() }])).unwrap();
        assert_eq!(codes(&doc), [("outline-style-unknown", Some(1))]);
        // two pieces that don't touch are two lines
        let paths: Vec<_> = doc.objects.as_ref().unwrap().iter().map(|o| o.path.as_deref().unwrap()).collect();
        assert_eq!(paths, ["M 1,1 L 5,1", "M 9,9 L 12,9"]);
    }
}

#[test]
fn a_color_outside_the_table_is_black_and_says_so() {
    let doc = read(&design("2.0", &[satin(200)])).unwrap();
    assert_eq!((doc.palette[0].hex.as_str(), codes(&doc)), ("#000000", vec![("color-unknown", None)]));
}

/// The points of a node in version 26, changed the way Embird does it (see `plain` in `file.rs`).
fn new_node(number: u32, kind: u8, flags: u8, points: &[f32]) -> Vec<u8> {
    let mut b = vec![kind, flags, 0];
    for (i, v) in points.iter().enumerate() {
        for (k, byte) in (v * 10.0).to_le_bytes().into_iter().enumerate() {
            let place = number + 4 * (i as u32 % 2) + k as u32 + 1;
            let (low, high) = ((place % 256) as u8, (place / 256) as u8);
            b.push(byte.wrapping_add(low ^ high) ^ 0u8.wrapping_sub(low.wrapping_add(high)));
        }
    }
    b
}

type NewNode = (u8, u8, Vec<f32>);

/// kind, the same again, flags, settings, color, nodes
type New = (u8, u8, u8, Vec<u8>, [u8; 3], Vec<NewNode>);

fn new_design(objects: &[New]) -> Vec<u8> {
    sewn_design(objects, &vec![&[][..]; objects.len()])
}

/// The finished stitches, changed the way Embird does it (see `finished` in `file.rs`).
fn new_stitches(all: &[Point]) -> Vec<u8> {
    let mut all = all.to_vec();
    for four in all.chunks_mut(4) {
        if let [_, a, b, ..] = four {
            std::mem::swap(&mut a[0], &mut b[0]);
        }
        four[0].reverse();
    }
    for p in all.iter_mut().skip(2).step_by(53) {
        p[1] += 1.1382 * p[0];
    }
    all.iter().flat_map(|p| p.iter().flat_map(|v| ((v * 10.0) as f32).to_le_bytes()).chain([0]).collect::<Vec<_>>()).collect()
}

fn sewn_design(objects: &[New], sewn: &[&[Point]]) -> Vec<u8> {
    let sewn: Vec<&[Point]> = sewn.iter().map(|s| if s.is_empty() { &[[0.0; 2]; 7][..] } else { s }).collect();
    let all = sewn.concat();
    let mut first = 1;
    let nodes: usize = objects.iter().map(|o| o.5.len()).sum();
    let mut b = design("26.0", &[]);
    for (i, v) in [nodes, objects.len(), all.len()].iter().enumerate() {
        b[0x147 + 4 * i..0x14b + 4 * i].copy_from_slice(&(*v as u32).to_le_bytes());
    }
    let mut end = 0;
    for ((kind, again, flags, settings, rgb, nodes), sewn) in objects.iter().zip(sewn) {
        end += nodes.len() as u32;
        b.extend([first, sewn.len() as u32].iter().flat_map(|v| v.to_le_bytes()));
        first += sewn.len() as u32;
        b.extend([1, *kind, 0, 1]);
        b.extend(end.to_le_bytes());
        b.extend([0, *again, 0, rgb[0], rgb[1], rgb[2], 0xff]);
        b.resize(b.len() + 159, 0);
        b.push(*flags);
        b.extend(settings);
    }
    for (i, (kind, flags, points)) in objects.iter().flat_map(|o| &o.5).enumerate() {
        b.extend(new_node(i as u32, *kind, *flags, points));
    }
    b.extend(new_stitches(&all));
    b.extend(b"and more");
    b
}

/// A closed square; `last` is the type of its last node.
fn new_square(from: f32, to: f32, kind: u8, last: u8) -> Vec<NewNode> {
    vec![
        (kind, 0, vec![from, from, to, from]),
        (kind, 4, vec![to, to]),
        (kind, 4, vec![from, to]),
        (last, 4, vec![from, from]),
    ]
}

const BLUE: [u8; 3] = [0, 0, 255];
const GRAY: [u8; 3] = [0x77; 3];

#[test]
fn a_current_file() {
    let column = vec![(7, 1, vec![0.0, 0.0, 10.0, 0.0, 5.0, 2.5, 0.0, 4.0, 10.0, 4.0]), (8, 0x0c, vec![20.0, 0.0, 20.0, 5.0])];
    let doc = read(&new_design(&[
        (6, 9, 2, fill_settings(5, 30, [80, -20]), BLUE, new_square(10.0, 30.0, 0x23, 0x24)),
        (6, 10, 3, vec![], BLUE, new_square(15.0, 20.0, 0x27, 0x27)),
        (6, 10, 3, vec![], BLUE, new_square(22.0, 25.0, 0x27, 0x27)),
        (1, 6, 3, vec![], GRAY, column),
        (5, 11, 1, vec![], GRAY, vec![(0x21, 0, vec![1.5, 1.5, 5.0, 1.5])]),
    ]))
    .unwrap();
    assert_eq!((doc.source.format_version.as_deref(), codes(&doc)), (Some("26.0"), vec![("fill-pattern", None), ("satin-angles-unknown", Some(1))]));
    // the same color number, two colors
    let threads: Vec<_> = doc.palette.iter().map(|t| (t.id.as_str(), t.hex.as_str())).collect();
    assert_eq!(threads, [("t1-0000ff", "#0000ff"), ("t1-777777", "#777777")]);
    let [fill, satin, run] = doc.objects.as_deref().unwrap() else { panic!() };
    let [area] = fill.areas.as_slice() else { panic!() };
    assert_eq!(area.outline, "M 10,10 L 30,10 L 30,30 L 10,30 L 10,10 Z");
    assert_eq!(area.holes, ["M 15,15 L 20,15 L 20,20 L 15,20 L 15,15 Z", "M 22,22 L 25,22 L 25,25 L 22,25 L 22,22 Z"]);
    assert_eq!(fill.stitch.as_ref().unwrap().angle_deg, Some(30.0));
    assert_eq!((satin.kind, satin.rails.as_ref().unwrap()[1].as_str()), (ObjectKind::Satin, "M 0,4 L 10,4 L 20,5"));
    assert_eq!((satin.thread.as_deref(), run.path.as_deref()), (Some("t1-777777"), Some("M 1.5,1.5 L 5,1.5")));
}

/// Lines across with a step along the side in between.
fn across(from: Point, count: usize, wide: f64, slant: f64) -> Vec<Point> {
    let line = |i: usize| [0.0, wide].map(|x| [from[0] + x, from[1] + 0.4 * i as f64 + slant * x]);
    (0..count).flat_map(|i| if i % 2 == 0 { line(i) } else { let [a, b] = line(i); [b, a] }).collect()
}

#[test]
fn fills_that_are_sewn_as_satin() {
    let more = |satin| [&[0x64, 0, 1, 1, 1, 0, satin][..], &[0; 13]].concat();
    let fill = |flags, settings| (6, 9, flags, settings, BLUE, new_square(1.0, 9.0, 0x23, 0x24));
    let objects = [fill(1, more(1)), fill(1, more(0)), fill(0, [fill_settings(0, 0, [50, -50]), more(1)].concat()), fill(3, vec![])];
    // a line along the shape first, as underlay
    let sewn = [vec![[5.0, 1.0], [5.0, 4.0], [5.0, 8.0]], across([1.0, 1.0], 21, 8.0, 0.0)].concat();
    let mut file = sewn_design(&objects, &[&sewn, &[], &[], &[]]);
    let doc = read(&file).unwrap();
    let o = doc.objects.as_ref().unwrap();
    assert_eq!(o.iter().map(|o| o.kind).collect::<Vec<_>>(), [ObjectKind::Satin, ObjectKind::Fill, ObjectKind::Satin, ObjectKind::Fill]);
    // found in the stitches
    let [a, b] = o[0].rails.as_ref().unwrap();
    assert!((a.starts_with("M 1,1 L ") && b.starts_with("M 9,1 L ")) || (b.starts_with("M 1,1 L ") && a.starts_with("M 9,1 L ")), "{a} | {b}");
    assert!(a.ends_with(",9") && b.ends_with(",9"), "{a} | {b}");
    let s = o[0].stitch.as_ref().unwrap();
    assert_eq!((s.spacing_mm.clone(), s.pattern.as_deref()), (Some(Size::Fixed(0.4)), Some("parallel")));
    assert!(codes(&doc).contains(&("satin-from-stitches", Some(1))));
    // without stitches there is only the shape
    assert_eq!((o[2].rails.is_none(), o[2].outline.as_ref().unwrap().outline.as_str()), (true, "M 1,1 L 9,1 L 9,9 L 1,9 L 1,1 Z"));
    // the last one uses the design's defaults
    file[0x640 + 6] = 1;
    assert_eq!(read(&file).unwrap().objects.unwrap()[3].kind, ObjectKind::Satin);
}

#[test]
fn the_directions_in_a_column_come_from_its_stitches() {
    // two sides, 0 to 12 mm; the points on the right one are not across from those on the left one
    let nodes = || vec![(8, 0, vec![0.0, 0.0, 0.0, 8.0, 3.0, 0.0, 3.0, 2.0]), (8, 0x0c, vec![0.0, 12.0, 3.0, 12.0])];
    let column = |again| (u8::from(again == 6), again, 3, vec![], GRAY, nodes());
    let sewn = across([0.0, 1.0], 26, 3.0, 0.1);
    // wide ones go back the same way
    let twice: Vec<Point> = (0..26).map(|i| f64::from(i) * 0.4 + 1.0).flat_map(|y| [[0.0, y - 0.1], [3.0, y + 0.4]]).collect();
    let doc = read(&sewn_design(&[column(6), column(5), column(6), column(6)], &[&sewn, &sewn, &twice, &[]])).unwrap();
    let o = doc.objects.as_ref().unwrap();
    for o in &o[..3] {
        assert!(o.rungs.len() >= 2 && o.guessed.contains(&"rungs".to_string()));
        assert!(o.rungs.iter().all(|[a, b]| ((b[1] - a[1]) - 0.3).abs() < 0.05), "{:?}", o.rungs);
    }
    let patterns: Vec<_> = o.iter().map(|o| o.stitch.as_ref().unwrap().pattern.as_deref()).collect();
    assert_eq!(patterns[..3], [Some("parallel"), Some("parallel"), None]);
    // nothing to take them from: better none than wrong ones
    assert!(o[3].rungs.is_empty());
    assert_eq!(codes(&doc), [("satin-angles-unknown", Some(1))]);
}

#[test]
fn a_long_current_file() {
    // far enough for the counting to go past 255 and 511
    let line: Vec<_> = (0..700).map(|i| (0x20, 0, [i, 1, i + 1, 1].map(|v| v as f32 / 4.0).to_vec())).collect();
    let o = objects(&new_design(&[(4, 8, 7, vec![], GRAY, line)]));
    let path: Vec<f64> = o[0].path.as_ref().unwrap().split([' ', ',']).filter_map(|v| v.parse().ok()).collect();
    let right: Vec<f64> = (0..=700).flat_map(|i| [f64::from(i) / 4.0, 0.25]).collect();
    assert_eq!((o.len(), path), (1, right));
}

#[test]
fn an_opening_needs_a_fill() {
    let doc = read(&new_design(&[
        (6, 10, 3, vec![], BLUE, new_square(1.0, 2.0, 0x27, 0x27)),
        (5, 11, 1, vec![], GRAY, vec![(0x21, 0, vec![1.0, 1.0, 5.0, 1.0])]),
    ]))
    .unwrap();
    assert_eq!((doc.objects.as_ref().unwrap().len(), codes(&doc)), (1, vec![("opening-without-fill", Some(1))]));
}

#[test]
fn what_is_not_known_is_refused() {
    let e = read(&design("6.0", &[filled(square(0.0))])).unwrap_err();
    assert!(e.contains("version 6.0 can't be read"), "{e}");
    // points that were changed in some other way end up far away
    let mut odd = new_design(&[(5, 11, 1, vec![], GRAY, vec![(0x21, 0, vec![1.0, 1.0, 5.0, 1.0])])]);
    let high = odd.len() - b"and more".len() - 7 * 9 - 16 + 3;
    odd[high] ^= 0x20;
    let e = read(&odd).unwrap_err();
    assert!(e.contains("don't make sense"), "{e}");
}

#[test]
fn broken_and_strange_files() {
    let good = design("2.0", &[filled_its_own_way(square_with_a_hole()), satin(0)]);
    let more = [good.clone(), vec![0]].concat();
    let unknown = design("4.0", &[satin(0)]);
    for bad in [&b""[..], b"hello", &more, &unknown] {
        assert!(read(bad).is_err());
    }
    let opening = (6, 10, 3, vec![], BLUE, new_square(15.0, 20.0, 0x27, 0x27));
    let new = new_design(&[(6, 9, 2, fill_settings(5, 30, [80, -20]), BLUE, new_square(10.0, 30.0, 0x23, 0x24)), opening]);
    let needed = new.len() - b"and more".len();
    for good in [&good[..], &new[..needed]] {
        assert!(read(good).is_ok());
        for cut in 0..good.len() {
            assert!(read(&good[..cut]).is_err(), "cut at {cut}");
        }
        // whatever is in a file, it may be refused but never crash the reader
        for at in 0..good.len() {
            for value in [0, 1, 0x7f, 0xff] {
                let mut odd = good.to_vec();
                odd[at] = value;
                let _ = file::parse(&odd).map(|d| intent::document(&d));
            }
        }
    }
}

fn thing(kind: ObjectKind, o: Object) -> Object {
    Object { id: "a".into(), kind, thread: Some("t".into()), ..o }
}
fn drawn(objects: Vec<Object>) -> Document {
    let mut doc = Document::design("test");
    doc.palette = ["t", "u"].iter().map(|id| Thread { id: id.to_string(), hex: "#123456".into(), ..Default::default() }).collect();
    doc.objects = Some(objects);
    doc
}
fn spaced(mm: f64) -> Option<Stitch> {
    Some(Stitch { spacing_mm: Some(Size::Fixed(mm)), ..Default::default() })
}
/// Writes it, reads it again, and moves it back from the middle of the page to `corner`.
fn there_and_back(doc: &Document, corner: Point) -> (Document, Vec<Warning>) {
    let (data, warnings) = crate::write::write(doc).unwrap();
    let mut back = read(&data).unwrap();
    let shape = |o: &mut Object, f: &dyn Fn(Point) -> Point| {
        let again = |d: &mut String| {
            *d = d.split(' ').map(|w| match w.split_once(',') {
                Some((x, y)) => {
                    let p = f([x.parse().unwrap(), y.parse().unwrap()]);
                    format!("{},{}", p[0], p[1])
                }
                None => w.to_string(),
            }).collect::<Vec<_>>().join(" ");
        };
        o.rails.iter_mut().flatten().chain(&mut o.path).for_each(again);
        o.areas.iter_mut().flat_map(|a| std::iter::once(&mut a.outline).chain(&mut a.holes)).for_each(again);
        o.rungs.iter_mut().flatten().chain(&mut o.points).for_each(|p| *p = f(*p));
    };
    let low = std::cell::Cell::new([f64::MAX; 2]);
    let objects = back.objects.as_mut().unwrap();
    for o in objects.iter_mut() {
        shape(o, &|p| {
            low.set([0, 1].map(|i| low.get()[i].min(p[i])));
            p
        });
    }
    let by = [0, 1].map(|i| corner[i] - low.get()[i]);
    for o in objects.iter_mut() {
        shape(o, &|p| [0, 1].map(|i| ((p[i] + by[i]) * 20.0).round() / 20.0 + 0.0));
    }
    (back, warnings)
}
fn said(w: &[Warning]) -> Vec<&str> {
    w.iter().map(|w| w.code.as_str()).collect()
}

#[test]
fn a_fill_with_a_hole_is_written() {
    let area = Area { outline: "M -10,-10 L 10,-10 L 10,10 L -10,10 Z".into(), holes: vec!["M -5,-5 L 0,-5 L 0,0 Z".into()] };
    let stitch = Some(Stitch { angle_deg: Some(120.0), ..spaced(0.25).unwrap() });
    let (back, warnings) = there_and_back(&drawn(vec![thing(ObjectKind::Fill, Object { areas: vec![area], stitch, ..Default::default() })]), [-10.0; 2]);
    let o = &back.objects.unwrap()[0];
    assert_eq!(o.areas[0].outline, "M -10,-10 L 10,-10 L 10,10 L -10,10 L -10,-10 Z");
    // drawn in the same direction as the outline; Embird only leaves it out the other way round
    assert_eq!(o.areas[0].holes, ["M -5,-5 L 0,0 L 0,-5 L -5,-5 Z"]);
    let s = o.stitch.as_ref().unwrap();
    // rows run both ways: 120 degrees is -60
    assert_eq!((&s.spacing_mm, s.angle_deg), (&Some(Size::Fixed(0.25)), Some(-60.0)));
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn an_area_in_a_hole_is_not_another_hole() {
    let square = |r: f64| format!("M -{r},-{r} L {r},-{r} L {r},{r} L -{r},{r} Z");
    let areas = vec![Area { outline: square(20.0), holes: vec![square(10.0)] }, Area { outline: square(5.0), holes: vec![] }];
    let (back, _) = there_and_back(&drawn(vec![thing(ObjectKind::Fill, Object { areas, ..Default::default() })]), [-20.0; 2]);
    let all = back.objects.unwrap();
    assert_eq!(all[0].areas.iter().map(|a| a.holes.len()).collect::<Vec<_>>(), [1, 0]);
}

#[test]
fn a_satin_keeps_its_sides_and_its_thread() {
    let rails = Some(["M 0,0 L 30,0".to_string(), "M 0,4 L 10,4 L 30,8".to_string()]);
    let satin = |pattern: Option<&str>| {
        let stitch = Some(Stitch { pattern: pattern.map(Into::into), ..spaced(0.4).unwrap() });
        thing(ObjectKind::Satin, Object { rails: rails.clone(), rungs: vec![[[10.0, 0.0], [10.0, 4.0]]], stitch, ..Default::default() })
    };
    let (back, warnings) = there_and_back(&drawn(vec![satin(None), satin(Some("parallel"))]), [0.0; 2]);
    let all = back.objects.unwrap();
    let rails = all[0].rails.as_ref().unwrap();
    assert_eq!(*rails, ["M 0,0 L 10,0 L 30,0", "M 0,4 L 10,4 L 30,8"]);
    let how = |o: &Object| o.stitch.as_ref().map(|s| (s.spacing_mm.clone(), s.pattern.clone())).unwrap();
    assert_eq!(how(&all[0]), (Some(Size::Fixed(0.4)), None));
    // two lines across instead of one, so twice as far apart
    assert_eq!(how(&all[1]), (Some(Size::Fixed(0.8)), None));
    assert_eq!((said(&warnings), warnings[0].count), (vec!["parallel-became-zigzag"], Some(1)));
}

#[test]
fn underlay_and_pull_compensation_are_kept() {
    let layer = |kind, spacing: Option<f64>, repeats, angle_deg| Underlay { kind, spacing_mm: spacing.map(Size::Fixed), repeats, angle_deg, ..Default::default() };
    let rails = || Some(["M 0,0 L 30,0".to_string(), "M 0,4 L 30,4".to_string()]);
    let satin = |pull, layers| {
        let stitch = Some(Stitch { pull_mm: Some(pull), ..spaced(0.4).unwrap() });
        thing(ObjectKind::Satin, Object { rails: rails(), stitch, underlay: Some(Underlays::List(layers)), ..Default::default() })
    };
    use UnderlayKind::*;
    let layers = vec![layer(Center, None, None, None), layer(Zigzag, Some(3.0), Some(2), None)];
    let area = Area { outline: "M 0,10 L 30,10 L 30,30 L 0,30 Z".into(), holes: vec![] };
    let rows = vec![layer(Edge, None, None, None), layer(Rows, Some(2.5), None, Some(45.0))];
    let stitch = Some(Stitch { pull_mm: Some([0.3; 2]), ..spaced(0.4).unwrap() });
    let fill = thing(ObjectKind::Fill, Object { areas: vec![area], stitch, underlay: Some(Underlays::List(rows.clone())), ..Default::default() });
    let (back, warnings) = there_and_back(&drawn(vec![satin([0.2; 2], layers.clone()), satin([0.0; 2], vec![]), satin([0.5, 0.0], vec![]), fill]), [0.0, -0.5]);
    assert_eq!(said(&warnings), ["sides-moved"]);
    let all = back.objects.unwrap();
    let pull: Vec<_> = all.iter().map(|o| o.stitch.as_ref().unwrap().pull_mm).collect();
    assert_eq!(pull, [Some([0.2; 2]), None, None, Some([0.3; 2])]);
    let under: Vec<_> = all.iter().map(|o| o.underlay.clone().unwrap()).collect();
    assert_eq!(under, [layers, vec![], vec![], rows].map(Underlays::List));
    // on one side only: that is a part of the shape now
    assert_eq!((all[0].rails.clone(), all[2].rails.as_ref().unwrap()[0].as_str()), (rails(), "M 0,-0.5 L 30,-0.5"));
}

#[test]
fn every_way_to_draw_a_satin_becomes_a_column() {
    let line = thing(ObjectKind::Satin, Object { center: Some("M 0,0 L 20,0".into()), width_mm: Some(3.0), ..Default::default() });
    let bar = Area { outline: "M 0,0 L 20,0 L 20,3 L 0,3 Z".into(), holes: vec![] };
    let outline = thing(ObjectKind::Satin, Object { outline: Some(bar), ..Default::default() });
    let ring = thing(ObjectKind::Satin, Object { center: Some("M 0,0 L 20,0 L 20,20 L 0,20 Z".into()), width_mm: Some(2.0), closed: Some(true), ..Default::default() });
    for o in [line, outline, ring] {
        let (back, _) = there_and_back(&drawn(vec![o]), [0.0; 2]);
        assert_eq!(back.objects.unwrap()[0].kind, ObjectKind::Satin);
    }
    // a cross has no two sides; Embird finds columns in it
    let cross = "M 10,0 L 20,0 L 20,10 L 30,10 L 30,20 L 20,20 L 20,30 L 10,30 L 10,20 L 0,20 L 0,10 L 10,10 Z";
    let cross = thing(ObjectKind::Satin, Object { outline: Some(Area { outline: cross.into(), holes: vec![] }), ..Default::default() });
    let (back, warnings) = there_and_back(&drawn(vec![cross]), [0.0; 2]);
    assert_eq!((back.objects.unwrap()[0].kind, said(&warnings)), (ObjectKind::Satin, vec!["satin-directions"]));
}

#[test]
fn curves_stay_within_a_hair() {
    let d = "M 0,0 C 0,30 40,-30 40,20";
    let run = thing(ObjectKind::Run, Object { path: Some(d.into()), ..Default::default() });
    let (data, _) = crate::write::write(&drawn(vec![run])).unwrap();
    let new = read(&data).unwrap().objects.unwrap()[0].path.clone().unwrap();
    let one = |d: &str| plugin_common::geometry::parse(d, plugin_common::geometry::Matrix::scale(1.0, 1.0)).unwrap().remove(0);
    let old: Vec<Point> = (0..=400).map(|i| one(d).at(f64::from(i) / 400.0)).collect();
    let new: Vec<Point> = one(&new).pieces().iter().flat_map(|p| (0..=50).map(|i| p.at(f64::from(i) / 50.0)).collect::<Vec<_>>()).collect();
    let long = plugin_common::geometry::length;
    let by = [0, 1].map(|i| new[0][i] - old[0][i]);
    assert!((long(&old) - long(&new)).abs() < 0.1, "{} {}", long(&old), long(&new));
    for p in &old {
        let q = [p[0] + by[0], p[1] + by[1]];
        let near = plugin_common::geometry::at(plugin_common::geometry::along(q, &new), &new);
        assert!(long(&[near, q]) < 0.03, "{q:?} {near:?}");
    }
}

#[test]
fn passes_stops_and_manual_stitches() {
    let run = Object { path: Some("M 0,0 L 10,0".into()), stitch: Some(Stitch { bean: Some(1), length_mm: Some(Size::Fixed(3.0)), ..Default::default() }), after: Some(After::Stop), ..Default::default() };
    let manual = Object { points: vec![[0.0, 0.0], [3.0, 1.0], [0.0, 2.0]], ..Default::default() };
    let more = Object { path: Some("M 0,5 L 10,5".into()), stitch: Some(Stitch { bean: Some(2), ..Default::default() }), ..Default::default() };
    let (back, warnings) = there_and_back(&drawn(vec![thing(ObjectKind::Run, run), thing(ObjectKind::Manual, manual), thing(ObjectKind::Run, more)]), [0.0; 2]);
    // the machine stops for a change of color
    assert_eq!(back.palette.iter().map(|t| t.hex.as_str()).collect::<Vec<_>>(), ["#123456", "#123456"]);
    let all = back.objects.unwrap();
    assert_ne!(all[0].thread, all[1].thread);
    // Embird has a bean stitch that goes three times; more than that are passes
    let bean = |o: &Object| o.stitch.as_ref().unwrap().bean;
    assert_eq!((all[0].path.as_deref(), bean(&all[0])), (Some("M 0,0 L 10,0"), Some(1)));
    assert_eq!((all[2].path.as_deref(), bean(&all[2])), (Some("M 0,5 L 10,5 L 0,5 L 10,5 L 0,5 L 10,5"), None));
    assert_eq!(all[0].stitch.as_ref().unwrap().length_mm, Some(Size::Fixed(3.0)));
    assert_eq!(all[1].points, [[0.0, 0.0], [3.0, 1.0], [0.0, 2.0]]);
    assert_eq!(said(&warnings), ["bean-became-passes", "stop-became-color"]);
}

#[test]
fn what_does_not_fit_is_said_or_refused() {
    let run = |to: f64| thing(ObjectKind::Run, Object { path: Some(format!("M 0,0 L {to},0")), ..Default::default() });
    assert!(crate::write::write(&drawn(vec![run(600.0)])).unwrap_err().contains("room"));
    assert!(crate::write::write(&drawn(vec![])).unwrap_err().contains("nothing"));
    let (data, warnings) = crate::write::write(&drawn(vec![run(0.05), run(9.0)])).unwrap();
    assert_eq!((objects(&data).len(), said(&warnings)), (1, vec!["speck-left-out"]));
    let full = Object { after: Some(After::Trim), entry: Some([0.0; 2]), group: Some("g".into()), underlay: Some(Underlays::List(vec![])), ..run(10.0) };
    let (_, warnings) = crate::write::write(&drawn(vec![full.clone(), full])).unwrap();
    assert_eq!(said(&warnings), ["connection-left-out", "ends-left-out", "groups-left-out"]);
    assert!(warnings.iter().all(|w| w.count == Some(2)));
}

/// The page grows with the way from its middle. If it would be too large for the file, the design goes to the middle, and that is said.
#[test]
fn a_design_far_from_the_middle_gets_a_larger_page() {
    let line = |x: f64| {
        let mut doc = drawn(vec![thing(ObjectKind::Run, Object { path: Some("M 0,0 L 100,0 L 100,50".into()), ..Default::default() })]);
        doc.hoop_center = Some([50.0 - x, 25.0]);
        doc
    };
    let written = |x: f64| {
        let (data, warnings) = crate::write::write(&line(x)).unwrap();
        let design = file::parse(&data).unwrap();
        (design.page, intent::document(&design).hoop_center, warnings.iter().any(|w| w.code == PLACE_LOST))
    };
    assert_eq!(written(0.0), ([150.0, 150.0], None, false));
    assert_eq!(written(60.0), ([230.0, 150.0], Some([115.0, 75.0]), false));
    assert_eq!(written(-60.0), ([230.0, 150.0], Some([115.0, 75.0]), false));
    assert_eq!(written(300.0), ([150.0, 150.0], None, true));
}
