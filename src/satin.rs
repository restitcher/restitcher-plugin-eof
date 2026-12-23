//! How a satin runs, found from its finished stitches.
//!
//! Embird can sew a fill as satin: it finds the columns in the shape by itself, and the file only has the shape. In version 26 the finished
//! stitches are there too. A satin goes across, a small step along the side, back across, and so on; everything else is underlay or travel.
//!
//! The same goes for the directions in an automatic column: the file has its two sides, but the points on them are not pairs.

use embroidery_intent::Point;

/// One way across: from the first side to the second.
pub type Line = [Point; 2];

const STEP: f64 = 1.3; // the longest step along a side, in mm; more on the outside of a bend
const FEWEST: usize = 4;
const CLOSE: f64 = 0.03; // how far the sides may be off after leaving out lines
/// How much of the shape the columns have to cover. They overlap where they meet, so it can be more than all of it.
const COVERS: std::ops::Range<f64> = 0.85..1.4;

fn far(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Wide columns have needle points on the way across; without those, a line is one stitch.
fn without_splits(stitches: &[Point]) -> Vec<Point> {
    let mut out: Vec<Point> = vec![];
    for &p in stitches {
        if out.last().is_some_and(|l| far(*l, p) < 0.01) {
            continue;
        }
        if let [.., a, b] = out[..] {
            let (u, v) = ([b[0] - a[0], b[1] - a[1]], [p[0] - b[0], p[1] - b[1]]);
            let (along, across) = (u[0] * v[0] + u[1] * v[1], u[0] * v[1] - u[1] * v[0]);
            if along > 0.0 && across.abs() < 0.05 * along && far(a, b) > STEP && far(b, p) > STEP {
                out.pop();
            }
        }
        out.push(p);
    }
    out
}

/// The columns that were sewn, each as its lines. Nothing if they don't fill `area` (in mm²).
pub fn columns(stitches: &[Point], area: f64) -> Option<Vec<Vec<Line>>> {
    let s = without_splits(stitches);
    let mut out = vec![];
    let mut i = 0;
    while i + 1 < s.len() {
        let mut lines = vec![[s[i], s[i + 1]]];
        let mut at = i + 2;
        while at + 1 < s.len() {
            let [a, b] = lines[lines.len() - 1];
            // every second line was sewn the other way
            let back = lines.len() % 2 == 1;
            let next = if back { [s[at + 1], s[at]] } else { [s[at], s[at + 1]] };
            let (turn, other) = if back { (far(b, next[1]), far(a, next[0])) } else { (far(a, next[0]), far(b, next[1])) };
            let width = far(a, b).max(far(next[0], next[1]));
            if turn > STEP || other > STEP.max(width * 0.5) || turn + other > 1.5 * width {
                break;
            }
            lines.push(next);
            at += 2;
        }
        if lines.len() >= FEWEST {
            out.push(lines);
            i = at;
        } else {
            i += 1;
        }
    }
    let covered: f64 = out.iter().flat_map(|c| c.windows(2)).map(|w| ring_area(&[w[0][0], w[0][1], w[1][1], w[1][0]])).sum();
    COVERS.contains(&(covered / area)).then(|| out.iter().map(|c| fewer(c)).collect())
}

pub fn ring_area(points: &[Point]) -> f64 {
    let next = points.iter().cycle().skip(1);
    (points.iter().zip(next).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>() / 2.0).abs()
}

/// Only the lines that are needed to keep both sides where they are.
fn fewer(lines: &[Line]) -> Vec<Line> {
    let last = lines.len() - 1;
    let mut keep = vec![0];
    let mut todo = vec![(0, last)];
    while let Some((from, to)) = todo.pop() {
        let off = |k: usize| {
            [0, 1].iter().map(|&side| off_line(lines[k][side], lines[from][side], lines[to][side])).fold(0.0, f64::max)
        };
        match (from + 1..to).map(|k| (off(k), k)).max_by(|a, b| a.0.total_cmp(&b.0)) {
            Some((most, k)) if most > CLOSE => todo.extend([(k, to), (from, k)]),
            _ => keep.push(to),
        }
    }
    keep.into_iter().map(|k| lines[k]).collect()
}

fn off_line(p: Point, a: Point, b: Point) -> f64 {
    let (d, e) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
    let length = d[0] * d[0] + d[1] * d[1];
    let t = if length > 0.0 { ((e[0] * d[0] + e[1] * d[1]) / length).clamp(0.0, 1.0) } else { 0.0 };
    far(p, [a[0] + t * d[0], a[1] + t * d[1]])
}

/// How close to a side a stitch has to land, in mm.
const AT_SIDE: f64 = 0.3;
const SHORTEST: f64 = 0.8;
/// How far a line may land from where it would be without it, in mm.
const EVEN: f64 = 0.12;

/// The place on a side nearest to `p`: distance, and how far along.
fn nearest(p: Point, side: &[Point]) -> (f64, f64, Point) {
    let (mut best, mut gone) = ((f64::INFINITY, 0.0, p), 0.0);
    for w in side.windows(2) {
        let (d, e) = ([w[1][0] - w[0][0], w[1][1] - w[0][1]], [p[0] - w[0][0], p[1] - w[0][1]]);
        let length = d[0].hypot(d[1]);
        let t = if length > 0.0 { ((e[0] * d[0] + e[1] * d[1]) / (length * length)).clamp(0.0, 1.0) } else { 0.0 };
        let on = [w[0][0] + t * d[0], w[0][1] + t * d[1]];
        if far(p, on) < best.0 {
            best = (far(p, on), gone + t * length, on);
        }
        gone += length;
    }
    best
}

/// The point this far along a side.
fn place(mut along: f64, side: &[Point]) -> Point {
    for w in side.windows(2) {
        let length = far(w[0], w[1]);
        if along <= length && length > 0.0 {
            return [0, 1].map(|i| w[0][i] + along / length * (w[1][i] - w[0][i]));
        }
        along -= length;
    }
    side[side.len() - 1]
}

/// The lines that set the direction of the stitches between two known sides, from one end to the other, and how many times the thread crosses.
/// No lines if the stitches don't show it.
pub fn directions(stitches: &[Point], sides: [&[Point]; 2]) -> (Vec<Line>, usize) {
    // every way from one side to the other, with where it lands on both
    let mut found: Vec<([f64; 2], Line)> = vec![];
    let mut from: Option<(usize, usize)> = None;
    for (i, &p) in stitches.iter().enumerate() {
        let [a, b] = sides.map(|s| nearest(p, s).0);
        if a.min(b) > AT_SIDE {
            continue;
        }
        let side = usize::from(b < a);
        if let Some((start, before)) = from.filter(|f| f.1 != side) {
            let way: f64 = stitches[start..=i].windows(2).map(|w| far(w[0], w[1])).sum();
            let direct = far(stitches[start], p);
            if direct > SHORTEST && way < 1.15 * direct {
                let mut ends = [p; 2];
                ends[before] = stitches[start];
                let on = [0, 1].map(|k| nearest(ends[k], sides[k]));
                found.push((on.map(|o| o.1), on.map(|o| o.2)));
            }
        }
        from = Some((i, side));
    }
    let crossings = found.len();
    // a zigzag slants one way and then the other, so the direction is what two lines have in common
    let found: Vec<([f64; 2], Line)> = in_order(found)
        .windows(2)
        .map(|w| [0, 1].map(|i| (w[0].0[i] + w[1].0[i]) / 2.0))
        .map(|at| (at, [0, 1].map(|i| place(at[i], sides[i]))))
        .collect();
    if found.len() < FEWEST {
        return (vec![], crossings);
    }
    // both sides are walked evenly between two lines, so only the ones that change something are needed
    let mut keep = vec![0];
    let mut todo = vec![(0, found.len() - 1)];
    while let Some((a, b)) = todo.pop() {
        let (u, v) = (found[a].0, found[b].0);
        let off = |k: usize| {
            let part = (found[k].0[0] - u[0] + found[k].0[1] - u[1]) / (v[0] - u[0] + v[1] - u[1]).max(1e-9);
            (u[0] + part * (v[0] - u[0]) - found[k].0[0]).abs()
        };
        match (a + 1..b).map(|k| (off(k), k)).max_by(|x, y| x.0.total_cmp(&y.0)) {
            Some((most, k)) if most > EVEN => todo.extend([(k, b), (a, k)]),
            _ => keep.push(b),
        }
    }
    (keep.into_iter().map(|k| found[k].1).collect(), crossings)
}

/// The most lines that go forward on both sides. What is left out is underlay.
fn in_order(mut lines: Vec<([f64; 2], Line)>) -> Vec<([f64; 2], Line)> {
    lines.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]).then(a.0[1].total_cmp(&b.0[1])));
    let mut ends: Vec<usize> = vec![]; // the line with the lowest end for every length
    let mut before = vec![usize::MAX; lines.len()];
    for i in 0..lines.len() {
        let at = ends.partition_point(|&k| lines[k].0[1] <= lines[i].0[1]);
        if at > 0 {
            before[i] = ends[at - 1];
        }
        if at == ends.len() { ends.push(i) } else { ends[at] = i }
    }
    let mut out = vec![];
    let mut at = ends.last().copied().unwrap_or(usize::MAX);
    while let Some(line) = lines.get(at) {
        out.push(*line);
        at = before[at];
    }
    out.reverse();
    out
}
