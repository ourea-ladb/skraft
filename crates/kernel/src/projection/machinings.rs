//! The machinings read on a solid's levels (docs/model/projection.md#machinings).

use std::f64::consts::TAU;

use glam::DVec2;
use solidcore_ops::boolean::BooleanOp;
use solidcore_record::{Loop2, Region2, Seg2};

use super::flat::{at, loop_bounds, point, side, v};
use super::read::{LEVEL, combined};
use super::tiling::{Cover, SLIVER, Tiling, area, backwards, bounds, covers, polygons, slack};
use super::{Bore, Cut, Machining, ToolSource};
use crate::Result;
use crate::clip::{self, Fill, Paths};
use crate::profile::{self, Corner, Side};

/// A machining body along the view, or one of its pieces so seen: its footprint and its levels.
#[derive(Clone)]
pub(super) struct Tool {
    pub rank: u32,
    pub top: f64,
    pub bottom: f64,
    pub footprint: Region2,
    /// Does its length past the part's edge tell nothing ([`ProjectionTask::limited`](super::ProjectionTask::limited))?
    pub limited: bool,
    /// Is it straight along the view, its footprint all it clears?
    pub prism: bool,
}

/// How deep a tile is.
#[derive(Clone, Copy)]
pub(super) struct Depth {
    /// Its shallowest point's.
    pub from: f64,
    /// Is it all at that depth? A slope is not: never a machining's floor, but part of the place
    /// cleared above it.
    pub floor: bool,
}

/// The machinings of the tiles `tiling`, each at its depth; none when a border does not close.
/// `filled` is what they all cover, `bodies` gives the machining bodies, asked for only if a machining is no lone bore.
pub(super) fn machinings(
    tiling: &Tiling,
    filled: &Filled,
    depths: &[Depth],
    thickness: f64,
    top: f64,
    overflow: Option<f64>,
    bodies: impl Fn() -> Result<Vec<Tool>>,
) -> Result<Option<Vec<Machining>>> {
    let mut each: Vec<f64> = depths.iter().filter(|d| d.floor && d.from > LEVEL).map(|d| d.from).collect();
    each.sort_by(f64::total_cmp);
    each.dedup_by(|b, a| *b - *a <= LEVEL);
    let mut tools: Option<Vec<Tool>> = None;
    let mut out = Vec::new();
    for depth in each {
        let through = depth >= thickness - LEVEL;
        let mut told: Vec<Told> = Vec::new();
        for among in places(tiling, depths, depth) {
            let Some(covers) = tiling.cover(&among) else { return Ok(None) };
            told.extend(covers.into_iter().map(|cover| {
                let open = cover.open.iter().any(|o| *o);
                let bores = bores(&cover, &filled.paths, open);
                // One round hole within the part: no body tells more.
                let known = !open && bores.as_ref().is_some_and(|b| b.len() == 1);
                Told { seen: polygons([&cover.region]), cover, open, bores, known }
            }));
        }
        if tools.is_none() && told.iter().any(|t| !t.known) {
            tools = Some(bodies()?);
        }
        let place = |of: &[&Told]| Place {
            open: of.iter().any(|t| t.open),
            seen: of.iter().flat_map(|t| t.seen.iter().cloned()).collect(),
            through,
            floor: top - depth,
            top,
        };
        let machining = |of: &[&Told], cuts: Vec<Cut>| {
            let trace = of.iter().map(|t| t.cover.region.clone()).collect();
            Machining { depth, through, open: of.iter().any(|t| t.open), trace, cuts, stopped: false, askew: false }
        };
        let tools = tools.as_deref().unwrap_or(&[]);
        for of in cleared_together(&told, tools, |tool| place(&[]).owns(tool)) {
            if of.len() > 1
                && let Some(cuts) = place(&of).bodies(filled, tools, overflow)
            {
                out.push(machining(&of, cuts));
                continue;
            }
            for one in of {
                let cuts = place(&[one]).cuts(one, filled, if one.known { &[] } else { tools }, overflow);
                out.push(machining(&[one], cuts));
            }
        }
    }
    if let Some(by) = overflow.filter(|by| *by > 0.0) {
        spare_deeper(&mut out, by);
    }
    Ok(Some(out))
}

/// Leaves to the deeper of `machinings` what they clear from the top: the cuts of a shallower one,
/// drawn or computed, run over them by `by` only. A bore stays whole: a disc cut is none.
fn spare_deeper(machinings: &mut [Machining], by: f64) {
    for i in 0..machinings.len() {
        // The deeper ones follow, still whole.
        let (upto, after) = machinings.split_at_mut(i + 1);
        let m = &mut upto[i];
        let trace = polygons(&m.trace);
        let within = |of: &[Region2]| area(&clip::intersection(Fill::NonZero, &polygons(of), &trace)) > SLIVER;
        let deeper = after.iter().filter(|d| d.depth > m.depth + LEVEL && within(&d.trace));
        let deeper: Vec<&Region2> = deeper.flat_map(|d| &d.cuts).map(|c| &c.region).collect();
        // As they are when it cannot be told.
        let Some(below) = (!deeper.is_empty()).then(|| united(&deeper)).flatten() else { continue };
        for cut in std::mem::take(&mut m.cuts) {
            match cut.bore.is_none().then(|| run_over(&cut.region, &below, by)).flatten() {
                Some(regions) => {
                    let kept = regions.into_iter().filter(|r| within(std::slice::from_ref(r)));
                    m.cuts.extend(kept.map(|region| Cut { region, bore: None, source: ToolSource::Walls }));
                }
                None => m.cuts.push(cut),
            }
        }
    }
}

/// The regions, those over one another made one.
fn united(regions: &[&Region2]) -> Option<Vec<Region2>> {
    let mut out: Vec<Region2> = Vec::new();
    for r in regions {
        let one = polygons([*r]);
        let (over, mut apart): (Vec<_>, Vec<_>) =
            out.into_iter().partition(|o| area(&clip::intersection(Fill::NonZero, &polygons([o]), &one)) > SLIVER);
        if over.is_empty() {
            apart.push((*r).clone());
        } else {
            apart.extend(combined(&over, std::slice::from_ref(*r), BooleanOp::Union).ok()?);
        }
        out = apart;
    }
    Some(out)
}

/// Stops the cuts of `machinings` at `reach` past the rectangle from `lo` to `hi`, but for the
/// bores: a disc cut short is none. A piece left apart from the part clears nothing, and goes.
pub(super) fn stop(machinings: &mut [Machining], (lo, hi): (DVec2, DVec2), reach: f64) {
    let (lo, hi) = (lo - DVec2::splat(reach), hi + DVec2::splat(reach));
    let within = super::polygon(&[lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y)]);
    let within = [Region2 { outer: within, holes: vec![] }];
    for m in machinings {
        let trace = polygons(&m.trace);
        for cut in std::mem::take(&mut m.cuts) {
            let (a, b) = loop_bounds(&cut.region.outer);
            let past = (lo - a).max(b - hi).max_element() > LEVEL;
            // As drawn when it cannot be cut there.
            let Some(kept) = (past && cut.bore.is_none())
                .then(|| combined(std::slice::from_ref(&cut.region), &within, BooleanOp::Intersect).ok())
                .flatten()
                .filter(|kept| !kept.is_empty())
            else {
                m.cuts.push(cut);
                continue;
            };
            m.stopped = true;
            let clears = |r: &Region2| area(&clip::intersection(Fill::NonZero, &polygons([r]), &trace)) > 0.0;
            m.cuts.extend(kept.into_iter().filter(clears).map(|region| Cut { region, ..cut.clone() }));
        }
    }
}

/// The places cleared at `depth`, whatever is deeper in them, by their tiles: each with a floor of
/// its own there (the others are a deeper machining's).
fn places(tiling: &Tiling, depths: &[Depth], depth: f64) -> Vec<Vec<bool>> {
    let deep: Vec<bool> = depths.iter().map(|d| d.from >= depth - LEVEL).collect();
    let mut joined = tiling.joined(&deep);
    let mut places: Vec<usize> =
        (0..depths.len()).filter(|&i| deep[i] && depths[i].floor && depths[i].from <= depth + LEVEL).map(|i| joined.find(i)).collect();
    places.sort_unstable();
    places.dedup();
    places.into_iter().map(|place| (0..depths.len()).map(|i| deep[i] && joined.find(i) == place).collect()).collect()
}

/// `region` less what is `below`, run `by` over it; none when they do not meet, or when it cannot
/// be told, for a border neither straight nor circular first.
fn run_over(region: &Region2, below: &[Region2], by: f64) -> Option<Vec<Region2>> {
    let mut pieces = less_within(region, below)?;
    pieces.retain(|r| area(&polygons([r])) > SLIVER);
    if pieces.is_empty() {
        return Some(pieces);
    }
    let tiles: Vec<Region2> = pieces.iter().chain(below).cloned().collect();
    let own: Vec<bool> = (0..tiles.len()).map(|i| i < pieces.len()).collect();
    let deeper: Vec<bool> = own.iter().map(|o| !o).collect();
    let borders = Tiling::new(&tiles).shared(&own, &deeper);
    if borders.is_empty() {
        return None;
    }
    let mut strips = borders.iter().map(|(s, _)| strip(s, by)).collect::<Option<Vec<_>>>()?;
    strips.extend(
        borders
            .iter()
            .flat_map(|(a, [_, end])| borders.iter().filter(move |(_, [start, _])| start == end).filter_map(move |(b, _)| mitre(a, b, by))),
    );
    let kept = pieces.len();
    for s in strips {
        // A boolean only for those that cross: a pocket may be drilled sixty times.
        let one = polygons([&s]);
        let under: Vec<Region2> = crossing(below, &one).cloned().collect();
        let within = area(&clip::difference(Fill::NonZero, &one, &polygons(&under))) <= slack(&one).min(area(&one) / 2.0);
        let mut over = if within { vec![s] } else { combined(&[s], &under, BooleanOp::Intersect).ok()? };
        let there: Vec<Region2> = crossing(&pieces[kept..], &one).cloned().collect();
        if !there.is_empty() && !over.is_empty() {
            over = combined(&over, &there, BooleanOp::Subtract).ok()?;
        }
        pieces.extend(over.into_iter().filter(|r| area(&polygons([r])) > SLIVER));
    }
    let whole = Tiling::new(&pieces);
    let whole: Vec<Region2> = whole.cover(&vec![true; whole.regions])?.into_iter().map(|c| c.region).collect();
    // Side by side, their borders found: else some of it is lost, or twice there.
    let sum = |r: &[Region2]| area(&polygons(r));
    ((sum(&whole) - sum(&pieces)).abs() <= slack(&polygons(&pieces))).then_some(whole)
}

/// Those of `regions` sharing an area with `one`.
fn crossing<'a>(regions: &'a [Region2], one: &Paths) -> impl Iterator<Item = &'a Region2> {
    let (lo, hi) = bounds(one);
    regions.iter().filter(move |r| {
        let theirs = polygons([*r]);
        let (a, b) = bounds(&theirs);
        a.cmplt(hi).all() && b.cmpgt(lo).all() && area(&clip::intersection(Fill::NonZero, &theirs, one)) > SLIVER
    })
}

/// `region` less `below`, none of them over another: those within it are holes in it, without a
/// boolean.
fn less_within(region: &Region2, below: &[Region2]) -> Option<Vec<Region2>> {
    let whole = polygons([region]);
    let within = |b: &&Region2| {
        let b = polygons([*b]);
        area(&clip::difference(Fill::NonZero, &b, &whole)) <= slack(&b).min(area(&b) / 2.0)
    };
    let (holes, across): (Vec<&Region2>, Vec<&Region2>) = crossing(below, &whole).partition(within);
    let loops = region.loops().cloned().chain(holes.iter().flat_map(|h| h.loops()).map(turned)).collect();
    let left = area(&whole) - area(&polygons(holes.iter().copied()));
    let drilled = Tiling::sorted(loops).filter(|d| (area(&polygons(d)) - left).abs() <= slack(&whole));
    let (drilled, across) = match drilled {
        Some(d) => (d, across),
        None => (vec![region.clone()], crossing(below, &whole).collect()),
    };
    if across.is_empty() || drilled.is_empty() {
        return Some(drilled);
    }
    combined(&drilled, &across.into_iter().cloned().collect::<Vec<_>>(), BooleanOp::Subtract).ok()
}

/// What lies within `by` of a side, on its right, square at its ends.
fn strip(s: &Seg2, by: f64) -> Option<Region2> {
    let line = |a: DVec2, b: DVec2| Seg2::Line { a: at(a), b: at(b) };
    let region = |segs| Region2 { outer: Loop2 { segs }, holes: vec![] };
    let (a, b) = (point(s, 0.0), point(s, 1.0));
    match side(s)? {
        Side::Line { .. } => {
            let out = -(b - a).normalize_or_zero().perp() * by;
            Some(region(vec![line(b, a), line(a, a + out), line(a + out, b + out), line(b + out, b)]))
        }
        Side::Arc { c, r, start, sweep, .. } => {
            let far = r + by * sweep.signum();
            if sweep.abs() > TAU - 1e-9 {
                let ring = |r: f64| Loop2::circle(at(c), r);
                let hole = |r: f64| turned(&ring(r));
                let (inner, outer) = (r.min(far), r.max(far));
                return Some(Region2 { outer: ring(outer), holes: if inner > LEVEL { vec![hole(inner)] } else { vec![] } });
            }
            if far <= LEVEL {
                return Some(region(vec![backwards(s), line(a, c), line(c, b)]));
            }
            let moved = Seg2::Arc { center: at(c), radius: far, start, sweep };
            let (p, q) = (point(&moved, 0.0), point(&moved, 1.0));
            Some(region(vec![backwards(s), line(a, p), moved, line(q, b)]))
        }
    }
}

/// What the strips of two sides following one another leave between them, at a corner turning
/// left: up to where their far sides meet, but for a sharp one.
fn mitre(a: &Seg2, b: &Seg2, by: f64) -> Option<Region2> {
    let corner = point(b, 0.0);
    let (into, out) = (corner - point(a, 0.999), point(b, 0.001) - corner);
    let [m, n] = [into, out].map(|u| -u.normalize_or_zero().perp());
    if m.perp_dot(n) < 1e-3 || m.dot(n) < -0.7 {
        return None;
    }
    let tip = corner + (m + n) * by / (1.0 + m.dot(n));
    let outer = super::polygon(&[corner, corner + m * by, tip, corner + n * by]);
    Some(Region2 { outer, holes: vec![] })
}

/// A place cleared to one depth, in one piece.
struct Told {
    cover: Cover,
    seen: Paths,
    open: bool,
    /// The bores its walls tell, when it is made of them alone.
    bores: Option<Vec<Bore>>,
    /// Told by its walls: no body is looked for.
    known: bool,
}

/// The places by which of `tools`, those `own` says, clear them in one go: the part's edge may
/// leave several pieces of a bore (one round a notch's corner).
fn cleared_together<'a>(told: &'a [Told], tools: &[Tool], own: impl Fn(&Tool) -> bool) -> Vec<Vec<&'a Told>> {
    let mut group: Vec<usize> = (0..told.len()).collect();
    for tool in tools.iter().filter(|t| own(t)) {
        let mut theirs = (0..told.len()).filter(|&i| !told[i].known && over(tool, &told[i].seen)).map(|i| group[i]).collect::<Vec<_>>();
        theirs.sort_unstable();
        if let Some(&first) = theirs.first() {
            group.iter_mut().filter(|g| theirs.contains(g)).for_each(|g| *g = first);
        }
    }
    let of = |g: usize| told.iter().zip(&group).filter(move |(_, of)| **of == g).map(|(t, _)| t).collect::<Vec<_>>();
    (0..told.len()).map(of).filter(|g| !g.is_empty()).collect()
}

/// Does the body clear some of what is `seen`?
fn over(tool: &Tool, seen: &Paths) -> bool {
    let shared = area(&clip::intersection(Fill::NonZero, &polygons([&tool.footprint]), seen));
    shared > slack(seen).min(area(seen) / 2.0)
}

/// How far off a side the part is looked for (mm): more than the facets of its curves are.
const EDGE: f64 = 0.05;

/// The part with what is cut in it: its contour's inside.
pub(super) struct Filled<'a> {
    regions: &'a [Region2],
    paths: Paths,
    /// With what of its blanks its length leaves out: a body flush with them is not drawn past
    /// their edge, though it is past the contour.
    blank: Paths,
}

impl<'a> Filled<'a> {
    /// What all the tiles cover, and the blanks' outline when it is asked for.
    pub fn new(regions: &'a [Region2], blank: &[Region2]) -> Self {
        let paths = polygons(regions);
        let blank = clip::union(Fill::NonZero, &paths.iter().cloned().chain(polygons(blank)).collect());
        Filled { regions, paths, blank }
    }
}

/// What is cleared to one depth in one go, in one piece or several.
struct Place {
    seen: Paths,
    open: bool,
    through: bool,
    floor: f64,
    top: f64,
}

impl Place {
    /// Is this body's floor there? The deeper ones are a deeper machining's.
    fn owns(&self, tool: &Tool) -> bool {
        self.reached(tool) && (self.through || tool.bottom >= self.floor - LEVEL)
    }

    /// Does it go from the top to this floor?
    fn reached(&self, tool: &Tool) -> bool {
        tool.top >= self.top - LEVEL && tool.bottom <= self.floor + LEVEL
    }

    /// What clears it, `told` its one piece: one cut for each body drawn, one alone when none
    /// tells: what was drawn in one piece stays so.
    fn cuts(&self, told: &Told, filled: &Filled, tools: &[Tool], overflow: Option<f64>) -> Vec<Cut> {
        if let Some(theirs) = self.bodies(filled, tools, overflow) {
            return theirs;
        }
        let source = if self.open { ToolSource::Arcs } else { ToolSource::Trace };
        match told.bores.as_deref() {
            Some([b]) => return vec![Cut { region: disc(b), bore: Some(*b), source }],
            Some(several) if self.open => {
                if let Some(region) = joined(several) {
                    return vec![Cut { region, bore: None, source }];
                }
            }
            _ => {}
        }
        let (region, source) = self.moved_out(&told.cover, &filled.paths, overflow, ToolSource::Trace);
        vec![Cut { region, bore: None, source }]
    }

    /// As the machining bodies cut it, when they cover it exactly: each its own footprint.
    fn bodies(&self, filled: &Filled, tools: &[Tool], overflow: Option<f64>) -> Option<Vec<Cut>> {
        let theirs: Vec<&Tool> = tools.iter().filter(|t| self.reached(t) && over(t, &self.seen)).collect();
        let footprint = polygons(theirs.iter().map(|t| &t.footprint));
        if !alike(&clip::intersection(Fill::NonZero, &footprint, &filled.paths), &self.seen) {
            return None;
        }
        let own = theirs.into_iter().filter(|t| self.owns(t));
        let cuts: Vec<Cut> = own.flat_map(|t| self.body(t, filled, overflow)).collect();
        (!cuts.is_empty()).then_some(cuts)
    }

    /// What the body `tool` clears: as drawn past the edge (a cutter's path
    /// round a corner); flush with it, its overflow is computed. Of a limited one (a shelf making
    /// its own groove) only the walls within the part tell, but for bores, whole.
    fn body(&self, tool: &Tool, filled: &Filled, overflow: Option<f64>) -> Vec<Cut> {
        let region = &tool.footprint;
        let drawn = ToolSource::Body(tool.rank);
        let closed = Cover { region: region.clone(), open: vec![false; region.outer.segs.len()] };
        if let Some([bore]) = bores(&closed, &filled.paths, true).as_deref() {
            return vec![Cut { region: region.clone(), bore: Some(*bore), source: drawn }];
        }
        if !self.open {
            return vec![Cut { region: region.clone(), bore: None, source: drawn }];
        }
        let whole = polygons([region]);
        let edge = if tool.limited { &filled.paths } else { &filled.blank };
        let past = area(&clip::difference(Fill::NonZero, &whole, edge)) > slack(&whole);
        if past && !tool.limited {
            return vec![Cut { region: region.clone(), bore: None, source: drawn }];
        }
        let within = if past {
            // As drawn when it cannot be cut at the edge.
            combined(std::slice::from_ref(region), filled.regions, BooleanOp::Intersect).unwrap_or_else(|_| vec![region.clone()])
        } else {
            vec![region.clone()]
        };
        let cut = |region: Region2| {
            let open = region.outer.segs.iter().map(|s| along_edge(s, edge)).collect();
            let cover = Cover { region, open };
            if past
                && let Some(several) = bores(&cover, &filled.paths, true)
                && let Some(region) = if let [b] = &several[..] { Some(disc(b)) } else { joined(&several) }
            {
                return Cut { region, bore: None, source: drawn.clone() };
            }
            let (region, source) = self.moved_out(&cover, &filled.paths, overflow, drawn.clone());
            Cut { region, bore: None, source }
        };
        within.into_iter().map(cut).collect()
    }

    /// The region of `cover` with its open sides moved out by `overflow`, and where it comes from:
    /// `drawn` when there is nothing to move.
    fn moved_out(&self, cover: &Cover, filled: &Paths, overflow: Option<f64>, drawn: ToolSource) -> (Region2, ToolSource) {
        let Some(by) = overflow.filter(|d| *d > 0.0 && cover.open.contains(&true)) else {
            return (cover.region.clone(), drawn);
        };
        match carried_on(cover, by).filter(|t| spares(t, &self.seen, filled)) {
            Some(t) => (t, ToolSource::Walls),
            None => (cover.region.clone(), ToolSource::Refused),
        }
    }
}

/// Does the side `s` of a region, its inside on the left, run along the edge of `filled`: nothing
/// of it on its right?
fn along_edge(s: &Seg2, filled: &Paths) -> bool {
    let Some(s) = side(s) else { return false };
    [0.1, 0.3, 0.5, 0.7, 0.9].into_iter().all(|t| {
        let ahead = (s.at(t + 1e-3) - s.at(t - 1e-3)).normalize_or_zero();
        !covers(filled, s.at(t) - ahead.perp() * EDGE)
    })
}

/// What overlapping bores clear together, in one contour of exact arcs; none when it does not
/// close (two that only touch).
fn joined(bores: &[Bore]) -> Option<Region2> {
    let mut arcs: Vec<(Seg2, DVec2, DVec2)> = Vec::new();
    for (i, b) in bores.iter().enumerate() {
        let others = || bores.iter().enumerate().filter(move |(j, _)| *j != i).map(|(_, o)| o);
        // Where the other circles cross it, as angles.
        let mut cuts: Vec<f64> = Vec::new();
        for o in others() {
            let (to, d) = (o.centre - b.centre, o.centre.distance(b.centre));
            let cos = (d * d + b.radius * b.radius - o.radius * o.radius) / (2.0 * d * b.radius);
            if cos.abs() < 1.0 {
                cuts.extend([-cos.acos(), cos.acos()].map(|a| (to.to_angle() + a).rem_euclid(TAU)));
            }
        }
        cuts.sort_by(f64::total_cmp);
        for (k, &start) in cuts.iter().enumerate() {
            let end = cuts.get(k + 1).copied().unwrap_or(cuts[0] + TAU);
            let on = |a: f64| b.centre + DVec2::from_angle(a) * b.radius;
            if end - start > 1e-9 && others().all(|o| o.centre.distance(on((start + end) / 2.0)) > o.radius) {
                arcs.push((Seg2::Arc { center: at(b.centre), radius: b.radius, start, sweep: end - start }, on(start), on(end)));
            }
        }
    }
    let mut loops: Vec<Loop2> = Vec::new();
    while let Some((first, from, mut at)) = arcs.pop() {
        let mut segs = vec![first];
        while at.distance(from) > LEVEL {
            let next = arcs.iter().position(|a| a.1.distance(at) <= LEVEL)?;
            let (seg, _, to) = arcs.swap_remove(next);
            segs.push(seg);
            at = to;
        }
        loops.push(Loop2 { segs });
    }
    // The one round all the others, which are the gaps between the bores.
    let wide = |l: &Loop2| area(&polygons([&Region2 { outer: l.clone(), holes: vec![] }]));
    let outer = (0..loops.len()).max_by(|&a, &b| wide(&loops[a]).total_cmp(&wide(&loops[b])))?;
    let outer = loops.swap_remove(outer);
    Some(Region2 { outer, holes: loops })
}

/// The loop the other way round.
fn turned(l: &Loop2) -> Loop2 {
    Loop2 { segs: l.segs.iter().rev().map(backwards).collect() }
}

/// Do two sets of polygons cover the same, but for their facets?
fn alike(a: &Paths, b: &Paths) -> bool {
    let differ = area(&clip::difference(Fill::NonZero, a, b)) + area(&clip::difference(Fill::NonZero, b, a));
    differ < slack(a).min(slack(b))
}

/// Does the tool run over nothing of the part (`filled`) but the place already cleared?
fn spares(tool: &Region2, cleared: &Paths, filled: &Paths) -> bool {
    let tool = polygons([tool]);
    let past = clip::difference(Fill::NonZero, &tool, cleared);
    area(&clip::intersection(Fill::NonZero, &past, filled)) < slack(cleared)
}

fn disc(b: &Bore) -> Region2 {
    Region2 { outer: Loop2::circle(at(b.centre), b.radius), holes: vec![] }
}

/// The bores a place is made of: the circles the arcs of its walls lie on, when their discs
/// cover it exactly, `filled` cutting them.
fn bores(cover: &Cover, filled: &Paths, over: bool) -> Option<Vec<Bore>> {
    if !cover.region.holes.is_empty() {
        return None;
    }
    let mut out: Vec<Bore> = Vec::new();
    for (s, open) in cover.region.outer.segs.iter().zip(&cover.open) {
        if *open {
            continue;
        }
        let Seg2::Arc { center, radius, sweep, .. } = *s else { return None };
        // A wall bulging into the place is no bore's.
        if sweep <= 0.0 {
            return None;
        }
        let centre = v(center);
        if !out.iter().any(|b| b.centre.distance(centre) <= LEVEL && (b.radius - radius).abs() <= LEVEL) {
            out.push(Bore { centre, radius, over: false });
        }
    }
    if out.is_empty() {
        return None;
    }
    // One circle all round: nothing to compare.
    let round = cover.region.outer.segs.len() == 1 && !cover.open[0];
    if !round {
        let discs: Vec<Region2> = out.iter().map(disc).collect();
        let mut discs = clip::union(Fill::NonZero, &polygons(&discs));
        if cover.open.iter().any(|o| *o) {
            discs = clip::intersection(Fill::NonZero, &discs, filled);
        }
        if !alike(&discs, &polygons([&cover.region])) {
            return None;
        }
    }
    if over {
        for b in &mut out {
            let d = polygons([&disc(b)]);
            b.over = area(&clip::difference(Fill::NonZero, &d, filled)) > slack(&d);
        }
    }
    Some(out)
}

/// The place with its open sides moved out by `by`, its walls carried on to them; none when they
/// no longer meet, or for a border neither straight nor circular.
fn carried_on(cover: &Cover, by: f64) -> Option<Region2> {
    let sides: Vec<Side> = cover.region.outer.segs.iter().map(side).collect::<Option<_>>()?;
    // A whole circle, open all round.
    if let [Side::Arc { c, r, .. }] = sides[..] {
        let outer = Loop2::circle(at(c), r + by);
        return Some(Region2 { outer, holes: cover.region.holes.clone() });
    }
    let corners: Vec<Corner> = sides
        .iter()
        .map(|s| match *s {
            Side::Line { a, .. } => Corner::new(a),
            Side::Arc { a, sweep, .. } => Corner::arc(a, profile::bulge_of(sweep)),
        })
        .collect();
    let by: Vec<f64> = cover.open.iter().map(|o| if *o { by } else { 0.0 }).collect();
    let moved = profile::offset_sides(&corners, &by).ok()?;
    let segs = profile::sides(&moved)
        .into_iter()
        .map(|s| match s {
            Side::Line { a, b } => Seg2::Line { a: at(a), b: at(b) },
            Side::Arc { c, r, start, sweep, .. } => Seg2::Arc { center: at(c), radius: r, start, sweep },
        })
        .collect();
    Some(Region2 { outer: Loop2 { segs }, holes: cover.region.holes.clone() })
}
