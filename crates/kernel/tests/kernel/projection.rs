//! A solid seen flat, and its machinings (docs/model/projection.md).

use std::f64::consts::{FRAC_PI_2, PI};
use std::sync::Arc;
use std::time::{Duration, Instant};

use glam::{DAffine3, DVec2, DVec3};
use skraft_kernel::drawing::part_lines;
use skraft_kernel::flat_file::{FlatDrawing, FlatFormat};
use skraft_kernel::names::{Blend, NodeOp, TreeBody, TreeNode};
use skraft_kernel::profile::{Corner, bulge_of, polygon, ring_triangles};
use skraft_kernel::projection::{Blank, Bore, Cone, Machining, Projection, ProjectionTask, Slope, ToolSource, loop_bounds, loop_points};
use skraft_kernel::record::{Loop2, Region2, Seg2};
use skraft_kernel::{BooleanOp, ExportBody, ExportProduct, Job, Output, Quality, Solid, StepExport, Task, run};

use solidcore_ops::prism::{extrude_planar_regions, segment_point};
use solidcore_record::{MAX_BEZIER_CTRL, Plane, Vec2};

use crate::common::board_box;

/// The board's thickness, a Cabineo's depth, its bores' radius and their distances to the edge:
/// the first runs over it.
const T: f64 = 18.0;
const DEEP: f64 = 11.0;
const R: f64 = 7.5;
const CENTRES: [f64; 3] = [3.6, 14.8, 26.0];

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn drill(x: f64, y: f64, r: f64, depth: f64) -> Solid {
    Solid::new_cylinder(DVec3::new(x, y, T - depth), r, depth + 5.0).unwrap()
}

fn router(profile: &[Corner], depth: f64) -> Solid {
    Solid::new_prism(DVec3::new(0.0, 0.0, T - depth), profile, depth + 5.0).unwrap()
}

fn cabineo(x: f64) -> Vec<Solid> {
    CENTRES.iter().map(|y| drill(x, *y, R, DEEP)).collect()
}

fn cut(tools: &[Solid]) -> Solid {
    tools.iter().fold(board_box(), |a, t| a.boolean(t, BooleanOp::Difference).unwrap())
}

fn above() -> ProjectionTask {
    ProjectionTask {
        frame: DAffine3::IDENTITY,
        overflow: Some(5.0),
        tools: vec![],
        limited: vec![],
        blank: None,
        reach: None,
        laid_flat: false,
    }
}

fn below() -> ProjectionTask {
    ProjectionTask { frame: DAffine3::from_rotation_y(PI), ..above() }
}

fn seen(s: &Solid) -> Projection {
    s.project(&above(), &[]).unwrap()
}

fn area(r: &[Region2]) -> f64 {
    r.iter().map(|r| solidcore_ops::prism::region_area(r).unwrap().value).sum()
}

/// The volume over a slope inside one of its loops, its curves in small steps.
fn under(l: &Loop2, s: &Slope) -> f64 {
    let steps = |s: &Seg2| if matches!(s, Seg2::Line { .. }) { 1 } else { 2000 };
    let at = |s: &Seg2, k: u32, n: u32| {
        let p = solidcore_ops::prism::segment_point(s, f64::from(k) / f64::from(n));
        v(p.x, p.y)
    };
    let points: Vec<DVec2> = l.segs.iter().flat_map(|s| (0..steps(s)).map(move |k| at(s, k, steps(s)))).collect();
    let o = points[0];
    let triangle = |a: DVec2, b: DVec2| (a - o).perp_dot(b - o) / 2.0 * s.depth_at((o + a + b) / 3.0);
    (0..points.len()).map(|i| triangle(points[i], points[(i + 1) % points.len()])).sum()
}

/// The solid's volume less what its two sides tell of it.
fn untold(s: &Solid) -> f64 {
    let (a, b) = (seen(s), s.project(&below(), &[]).unwrap());
    let flat = |p: &Projection| p.levels.iter().map(|l| l.depth * area(&l.regions)).sum::<f64>();
    // An affine depth's volume: over the region's polygon, by triangles.
    let slanted = |p: &Projection| p.slopes.iter().map(|s| s.region.loops().map(|l| under(l, s)).sum::<f64>()).sum::<f64>();
    // A whole cone's ring, its depth affine along its radius.
    let conical = |c: &Cone| {
        let [a, b] = c.radii;
        PI * (c.apex * (b * b - a * a) + c.grade * 2.0 / 3.0 * (b.powi(3) - a.powi(3)))
    };
    let cleared = |p: &Projection| flat(p) + slanted(p) + p.cones.iter().map(conical).sum::<f64>();
    area(&a.outline) * a.thickness - cleared(&a) - cleared(&b) - s.volume().unwrap()
}

#[track_caller]
fn only(p: &Projection) -> &Machining {
    assert_eq!(p.machinings.len(), 1, "{:?}", p.machinings);
    &p.machinings[0]
}

/// The round holes among a machining's cuts.
fn bores(m: &Machining) -> Vec<Bore> {
    m.cuts.iter().filter_map(|c| c.bore).collect()
}

fn sources(m: &Machining) -> Vec<ToolSource> {
    m.cuts.iter().map(|c| c.source.clone()).collect()
}

/// All that a machining's tool runs over.
fn cleared(m: &Machining) -> Vec<Region2> {
    m.cuts.iter().map(|c| c.region.clone()).collect()
}

/// What three discs in a row clear together.
fn cabineo_area() -> f64 {
    let lens = 2.0 * R * R * (11.2 / (2.0 * R)).acos() - 5.6 * (4.0 * R * R - 11.2 * 11.2).sqrt();
    3.0 * PI * R * R - 2.0 * lens
}

/// One contour of arcs, whole over the edge: nothing says that it was drawn in three.
#[track_caller]
fn assert_cabineo(p: &Projection, x: f64) {
    let m = only(p);
    assert!((m.depth - DEEP).abs() < 1e-6 && !m.through && m.open);
    assert_eq!((bores(m).len(), sources(m)), (0, vec![ToolSource::Arcs]));
    let tool = &m.cuts[0].region;
    // The middle one's two sides, the others' one arc each.
    assert!(tool.holes.is_empty() && tool.outer.segs.len() == 4, "{tool:?}");
    assert!((area(&cleared(m)) - cabineo_area()).abs() < 1e-3, "{}", area(&cleared(m)));
    let (lo, hi) = loop_bounds(&tool.outer);
    assert!(lo.distance(v(x - R, CENTRES[0] - R)) < 1e-6 && hi.distance(v(x + R, CENTRES[2] + R)) < 1e-6, "{lo} {hi}");
    assert_eq!(p.missed, Default::default());
}

#[test]
fn a_cabineo_in_one_shape_is_one_contour_whole_over_the_edge() {
    let s = cut(&cabineo(100.0));
    assert_cabineo(&seen(&s), 100.0);
    assert!(untold(&s).abs() < 1e-3);
}

/// Three bodies are three bores, one is one contour; within the part as over its edge.
#[test]
fn bores_are_as_many_as_drawn() {
    for up in [0.0, 50.0] {
        let up = DAffine3::from_translation(DVec3::new(0.0, up, 0.0));
        let three: Vec<Solid> = cabineo(100.0).iter().map(|t| t.transformed(&up).unwrap()).collect();
        let one = three[0].boolean(&three[1], BooleanOp::Union).unwrap().boolean(&three[2], BooleanOp::Union).unwrap();
        let part = cut(&three);
        let with = |tools: &[&Solid]| {
            let placed = (0..tools.len() as u32).map(|i| (i, DAffine3::IDENTITY)).collect();
            only(&part.project(&ProjectionTask { tools: placed, ..above() }, tools).unwrap()).clone()
        };
        let m = with(&three.iter().collect::<Vec<_>>());
        assert_eq!(sources(&m), [0, 1, 2].map(ToolSource::Body));
        let b = bores(&m);
        assert_eq!((b.len(), b.iter().filter(|b| b.over).count()), (3, usize::from(m.open)));
        let m = with(&[&one]);
        assert_eq!((bores(&m).len(), sources(&m)), (0, vec![ToolSource::Body(0)]));
        assert!((area(&cleared(&m)) - cabineo_area()).abs() < 1e-3);
        // None known, one contour too.
        assert_eq!((bores(&with(&[])).len(), with(&[]).cuts.len()), (0, 1));
    }
}

/// A groove drawn flush with the edge, a bore across its side at the same depth: the groove alone
/// is moved out, the bore stays a circle.
#[test]
fn a_flush_groove_leaves_the_bore_beside_it_whole() {
    let groove = router(&polygon(&[v(212.0, 0.0), v(224.0, 0.0), v(224.0, 300.0), v(212.0, 300.0)]), 6.0);
    let bore = drill(240.0, 120.0, 20.0, 6.0);
    let part = cut(&[groove.clone(), bore.clone()]);
    let task = ProjectionTask { tools: vec![(0, DAffine3::IDENTITY), (1, DAffine3::IDENTITY)], ..above() };
    let p = part.project(&task, &[&groove, &bore]).unwrap();
    let m = only(&p);
    assert_eq!((sources(m), bores(m).len()), (vec![ToolSource::Walls, ToolSource::Body(1)], 1));
    assert!((area(&cleared(m)[..1]) - 12.0 * 310.0).abs() < 1e-3, "{m:?}");
    // No overflow asked for: both as drawn.
    let p = part.project(&ProjectionTask { overflow: None, ..task }, &[&groove, &bore]).unwrap();
    assert_eq!(sources(only(&p)), [0, 1].map(ToolSource::Body));
}

/// A bore drawn across a shallower pocket's side: each written at its depth, the pocket over the
/// bore by the overflow only, as drawn without one.
#[test]
fn a_deeper_body_is_not_written_twice() {
    let pocket = router(&polygon(&[v(100.0, 100.0), v(160.0, 100.0), v(160.0, 140.0), v(100.0, 140.0)]), 6.0);
    let bore = drill(160.0, 120.0, 10.0, 12.0);
    let part = cut(&[pocket.clone(), bore.clone()]);
    let task = ProjectionTask { tools: vec![(0, DAffine3::IDENTITY), (1, DAffine3::IDENTITY)], ..above() };
    let p = part.project(&task, &[&pocket, &bore]).unwrap();
    let [a, b] = &p.machinings[..] else { panic!("{:?}", p.machinings) };
    let round = bores(b);
    assert!(sources(a) == [ToolSource::Walls] && round.len() == 1 && (round[0].radius - 10.0).abs() < 1e-6, "{a:?} {b:?}");
    assert!((area(&cleared(a)) - (60.0 * 40.0 - PI * 5.0 * 5.0 / 2.0)).abs() < 1e-3, "{}", area(&cleared(a)));
    let p = part.project(&ProjectionTask { overflow: None, ..task }, &[&pocket, &bore]).unwrap();
    assert_eq!(sources(&p.machinings[0]), [ToolSource::Body(0)]);
    assert!((area(&cleared(&p.machinings[0])) - 60.0 * 40.0).abs() < 1e-3);
}

/// The solid written to STEP and read back.
fn through_step(s: Solid) -> Solid {
    let body = ExportBody { name: "P".into(), solid: 0, mirrored: false, color: None, faces: vec![] };
    let export = StepExport {
        products: vec![ExportProduct { name: "P".into(), bodies: vec![body], children: vec![] }],
        root: 0,
        file_name: "p.step".into(),
        program: "Skraft".into(),
    };
    let job = Job { inputs: vec![Arc::new(s)], tasks: vec![Task::ExportStep { export: Box::new(export) }] };
    let Some(Output::StepFile(text)) = run(&job).unwrap().pop() else { panic!() };
    let read = run(&Job { inputs: vec![], tasks: vec![Task::ImportStep { bytes: text.into_bytes() }] }).unwrap().pop();
    let Some(Output::Step(read)) = read else { panic!() };
    read.products.iter().flat_map(|p| &p.bodies).next().unwrap().solid.clone()
}

#[test]
fn a_cabineo_read_back_from_step_is_the_same() {
    assert_cabineo(&seen(&through_step(cut(&cabineo(100.0)))), 100.0);
}

/// The machining body gives the trace, through the job; one moved since would bite the part: the
/// arcs are read instead.
#[test]
fn a_machining_body_gives_its_footprint_unless_it_bites() {
    let c = cabineo(100.0);
    let one = c[0].boolean(&c[1], BooleanOp::Union).unwrap().boolean(&c[2], BooleanOp::Union).unwrap();
    let part = Arc::new(cut(std::slice::from_ref(&one)));
    let one = Arc::new(one);
    let through_job = |placed: DAffine3| {
        let projection = Box::new(ProjectionTask { tools: vec![(1, placed)], ..above() });
        let job = Job { inputs: vec![part.clone(), one.clone()], tasks: vec![Task::Project { solid: 0, projection }] };
        match run(&job).unwrap().pop() {
            Some(Output::Projection(Ok(p))) => *p,
            o => panic!("{o:?}"),
        }
    };
    let p = through_job(DAffine3::IDENTITY);
    assert_eq!(sources(only(&p)), [ToolSource::Body(0)]);
    let p = through_job(DAffine3::from_translation(DVec3::new(2.0, 0.0, 0.0)));
    assert_cabineo(&p, 100.0);
}

/// How far a groove runs over the edge, its body tells, unless limited: then what is asked for.
#[test]
fn an_open_pocket_takes_its_body_s_overflow_unless_limited() {
    let groove = router(&polygon(&[v(200.0, -30.0), v(208.0, -30.0), v(208.0, 50.0), v(200.0, 50.0)]), 6.0);
    let part = cut(std::slice::from_ref(&groove));
    let task = ProjectionTask { tools: vec![(0, DAffine3::IDENTITY)], ..above() };
    let p = part.project(&task, &[&groove]).unwrap();
    assert_eq!(sources(only(&p)), [ToolSource::Body(0)]);
    assert!((area(&cleared(only(&p))) - 8.0 * 80.0).abs() < 1e-3);
    let p = part.project(&ProjectionTask { limited: vec![0], ..task }, &[&groove]).unwrap();
    assert_eq!(sources(only(&p)), [ToolSource::Walls]);
    assert!((area(&cleared(only(&p))) - 8.0 * 55.0).abs() < 1e-3);
}

#[test]
fn an_open_pocket_s_walls_are_carried_on() {
    let through = |x0: f64, x1: f64| polygon(&[v(x0, -10.0), v(x0 + 10.0, -10.0), v(x1 + 10.0, 310.0), v(x1, 310.0)]);
    let cases = [
        // Right through, straight then slanted; a corner's rebate, open on two sides.
        (through(200.0, 200.0), 10.0 * 300.0, 10.0 * 310.0),
        (through(195.0, 355.0), 10.0 * 300.0, 10.0 * 310.0),
        (polygon(&[v(-9.0, -9.0), v(20.0, -9.0), v(20.0, 100.0), v(-9.0, 100.0)]), 20.0 * 100.0, 25.0 * 105.0),
    ];
    for (profile, trace, tool) in cases {
        let s = cut(&[router(&profile, 6.0)]);
        let p = seen(&s);
        let m = only(&p);
        assert_eq!((bores(m).len(), sources(m)), (0, vec![ToolSource::Walls]));
        assert!((area(&m.trace) - trace).abs() < 1e-3);
        assert!((area(&cleared(m)) - tool).abs() < 1e-3, "{}", area(&cleared(m)));
        // None asked for: the part's trace.
        let p = s.project(&ProjectionTask { overflow: None, ..above() }, &[]).unwrap();
        assert!(sources(only(&p)) == [ToolSource::Trace] && only(&p).open);
    }
}

/// A tenon's shoulder, a raised panel: past the whole outline, the tenon spared.
#[test]
fn a_pocket_open_all_round_runs_over_the_whole_outline() {
    let tenon = Solid::new_box(DVec3::new(50.0, 40.0, 10.0), DVec3::new(300.0, 200.0, 8.0)).unwrap();
    let base = Solid::new_box(DVec3::ZERO, DVec3::new(600.0, 300.0, 10.0)).unwrap();
    let p = seen(&base.boolean(&tenon, BooleanOp::Union).unwrap());
    let m = only(&p);
    assert_eq!(sources(m), [ToolSource::Walls]);
    assert!((area(&cleared(m)) - (610.0 * 310.0 - 300.0 * 200.0)).abs() < 1e-3, "{}", area(&cleared(m)));
}

#[test]
fn rounded_pockets_and_slots_are_no_bores() {
    let arc = |x, y, b| Corner::arc(v(x, y), b);
    let quarter = bulge_of(FRAC_PI_2);
    let (x0, x1, y0, y1, r) = (100.0, 160.0, 100.0, 140.0, 6.0);
    let rounded = [
        arc(x0 + r, y0, 0.0),
        arc(x1 - r, y0, quarter),
        arc(x1, y0 + r, 0.0),
        arc(x1, y1 - r, quarter),
        arc(x1 - r, y1, 0.0),
        arc(x0 + r, y1, quarter),
        arc(x0, y1 - r, 0.0),
        arc(x0, y0 + r, quarter),
    ];
    let slot = [arc(300.0, 100.0, 0.0), arc(340.0, 100.0, 1.0), arc(340.0, 110.0, 0.0), arc(300.0, 110.0, 1.0)];
    let p = seen(&cut(&[router(&rounded, 5.0), router(&slot, 7.0)]));
    assert_eq!(p.machinings.len(), 2);
    assert!(p.machinings.iter().all(|m| bores(m).is_empty() && sources(m) == [ToolSource::Trace]));
}

/// A counterbore and its hole through are two machinings; a hole from below is the other side's,
/// a dowel's in the edge a cross bore.
#[test]
fn nested_opposite_and_cross_bores() {
    let from_below = Solid::new_cylinder(DVec3::new(400.0, 150.0, -5.0), 4.0, 15.0).unwrap();
    let into_edge = DAffine3::from_translation(DVec3::new(300.0, -5.0, 9.0)) * DAffine3::from_rotation_x(-FRAC_PI_2);
    let dowel = Solid::new_cylinder(DVec3::ZERO, 4.0, 35.0).unwrap().transformed(&into_edge).unwrap();
    let s = cut(&[drill(100.0, 100.0, 10.0, 5.0), drill(100.0, 100.0, 3.0, 20.0), from_below, dowel]);
    let p = seen(&s);
    let of = |p: &Projection| p.machinings.iter().map(|m| (m.depth.round(), m.through)).collect::<Vec<_>>();
    assert_eq!(of(&p), [(5.0, false), (18.0, true)]);
    assert!(p.machinings.iter().all(|m| matches!(bores(m)[..], [b] if !b.over)));
    assert_eq!(of(&s.project(&below(), &[]).unwrap()), [(10.0, false), (18.0, true)]);
    let [b] = p.cross_bores[..] else { panic!("{:?}", p.cross_bores) };
    assert!((b.radius - 4.0).abs() < 1e-9 && (b.length - 30.0).abs() < 1e-6 && b.axis.y.abs() > 1.0 - 1e-9);
    assert_eq!(p.missed, Default::default());
    // The two sides leave the dowel's hole untold: it is told apart.
    assert!((untold(&s) - PI * 16.0 * 30.0).abs() < 1e-3);
}

/// A groove in the edge hides its floor; a ring standing is not read: both told.
#[test]
fn what_is_missed_is_told() {
    let groove = Solid::new_box(DVec3::new(-5.0, -5.0, 6.0), DVec3::new(700.0, 15.0, 5.0)).unwrap();
    let p = seen(&cut(&[groove]));
    assert!((p.missed.hidden - 600.0 * 10.0).abs() < 0.1 && p.machinings.is_empty(), "{:?}", p.missed);
    assert!((area(&p.outline) - 600.0 * 300.0).abs() < 1e-3);
    // A ring standing on its edge turns from the view on no plane.
    let turn = DAffine3::from_translation(DVec3::new(300.0, 150.0, T)) * DAffine3::from_rotation_x(FRAC_PI_2);
    let ring = Solid::new_torus(DVec3::ZERO, 20.0, 5.0).unwrap().transformed(&turn).unwrap();
    let p = seen(&board_box().boolean(&ring, BooleanOp::Union).unwrap());
    assert!(!p.missed.faces.is_empty(), "{:?}", p.missed);
}

/// A piece standing in a hole through another: the outline is both's, the hole less the piece.
#[test]
fn a_piece_in_a_hole_is_kept() {
    let ring = drill(300.0, 150.0, 60.0, 20.0).boolean(&drill(300.0, 150.0, 20.0, 30.0), BooleanOp::Difference).unwrap();
    let s = cut(&[ring]);
    let p = seen(&s);
    let gone = PI * (60.0 * 60.0 - 20.0 * 20.0);
    assert_eq!(p.outline.len(), 2);
    assert!((area(&p.outline) - (600.0 * 300.0 - gone)).abs() < 1e-3);
    let m = only(&p);
    assert!(m.through && !m.open && (area(&m.trace) - gone).abs() < 1e-3, "{m:?}");
    assert!(untold(&s).abs() < 1e-3);
}

/// A board along Y of this section (x, z).
fn along_y(section: &[DVec2]) -> Solid {
    section_along_y(&polygon(section))
}

fn section_along_y(section: &[Corner]) -> Solid {
    // A quarter turn about X takes the prism's height to -Y, its profile's Y to Z.
    let turn = DAffine3::from_translation(DVec3::new(0.0, 300.0, 0.0)) * DAffine3::from_rotation_x(FRAC_PI_2);
    Solid::new_prism(DVec3::ZERO, section, 300.0).unwrap().transformed(&turn).unwrap()
}

/// A chamfer above and a mitre below: the outline is whole, each slope told on its side.
#[test]
fn slanted_faces_are_seen_exactly() {
    let s = along_y(&[v(0.0, 0.0), v(582.0, 0.0), v(600.0, 18.0), v(10.0, 18.0), v(0.0, 8.0)]);
    let p = seen(&s);
    assert_eq!(p.missed, Default::default());
    assert!((area(&p.outline) - 600.0 * 300.0).abs() < 1e-3 && p.machinings.is_empty());
    let [slope] = &p.slopes[..] else { panic!("{:?}", p.slopes) };
    assert!((area(std::slice::from_ref(&slope.region)) - 10.0 * 300.0).abs() < 1e-3);
    assert!((slope.depth_at(v(0.0, 50.0)) - 10.0).abs() < 1e-6 && slope.depth_at(v(10.0, 50.0)).abs() < 1e-6);
    assert!(untold(&s).abs() < 1e-3, "{}", untold(&s));
}

/// No flat face to the view: a ridge. The thickness runs to its top.
#[test]
fn a_ridge_has_two_slopes() {
    let s = along_y(&[v(0.0, 0.0), v(600.0, 0.0), v(300.0, 40.0)]);
    let p = seen(&s);
    assert!((p.thickness - 40.0).abs() < 1e-6 && p.slopes.len() == 2 && p.levels.is_empty());
    assert!((area(&p.outline) - 600.0 * 300.0).abs() < 1e-3 && untold(&s).abs() < 1e-3);
}

/// Bored along the view, a slope has a circle there, shared with the bore's floor; bored square to
/// itself, an ellipse.
#[test]
fn bores_in_a_slope() {
    let wedge = along_y(&[v(0.0, 0.0), v(600.0, 0.0), v(600.0, 40.0), v(400.0, 40.0), v(0.0, 10.0)]);
    let bore = Solid::new_cylinder(DVec3::new(200.0, 100.0, 5.0), 10.0, 100.0).unwrap();
    let through = Solid::new_cylinder(DVec3::new(200.0, 200.0, -5.0), 6.0, 100.0).unwrap();
    let s = wedge.boolean(&bore, BooleanOp::Difference).unwrap().boolean(&through, BooleanOp::Difference).unwrap();
    let p = seen(&s);
    assert_eq!((&p.missed, p.slopes.len(), p.machinings.len()), (&Default::default(), 1, 2));
    for (m, (y, r, depth)) in p.machinings.iter().zip([(100.0, 10.0, 35.0), (200.0, 6.0, 40.0)]) {
        let b = bores(m);
        assert!(b.len() == 1 && b[0].centre.distance(v(200.0, y)) < 1e-6 && (b[0].radius - r).abs() < 1e-6, "{b:?}");
        assert!((m.depth - depth).abs() < 1e-6 && !m.open);
    }
    assert!(untold(&s).abs() < 0.1, "{}", untold(&s));

    let slant = (30.0f64 / 400.0).atan();
    let t = DAffine3::from_translation(DVec3::new(200.0, 100.0, 25.0)) * DAffine3::from_rotation_y(-slant);
    let square = Solid::new_cylinder(DVec3::new(0.0, 0.0, -8.0), 10.0, 60.0).unwrap().transformed(&t).unwrap();
    let p = seen(&wedge.boolean(&square, BooleanOp::Difference).unwrap());
    assert_eq!((p.cross_bores.len(), p.missed.faces.len()), (1, 0));
    // Its floor is seen but where its wall hides it; nothing runs through.
    assert!(p.machinings.is_empty() && p.outline.len() == 1 && p.outline[0].holes.is_empty(), "{:?}", p.machinings);
    assert_eq!(p.slopes.len(), 2);
}

/// A pocket's floor, a pit with slanted sides in it, then a slope beside: the pit is in the place
/// cleared, the slope is not.
#[test]
fn slopes_in_and_beside_a_pocket() {
    let pit = Solid::new_box(DVec3::ZERO, DVec3::new(20.0, 20.0, 20.0)).unwrap();
    let pit = pit.transformed(&(DAffine3::from_translation(DVec3::new(300.0, 100.0, 5.0)) * DAffine3::from_rotation_y(-PI / 4.0))).unwrap();
    let pocket = Solid::new_box(DVec3::new(250.0, 80.0, 10.0), DVec3::new(100.0, 80.0, 20.0)).unwrap();
    let s = cut(&[pocket, pit]);
    let p = seen(&s);
    assert_eq!((&p.missed, p.slopes.len()), (&Default::default(), 2));
    let m = only(&p);
    assert!((m.depth - 8.0).abs() < 1e-6 && (area(&m.trace) - 8000.0).abs() < 1e-3);
    assert!(untold(&s).abs() < 1e-3);
}

/// A countersink from the top's `r` at `depth` down to its apex, as deep as it is wide.
fn countersink(x: f64, y: f64, r: f64, depth: f64) -> Solid {
    let up = 3.0;
    Solid::new_cone(DVec3::new(x, y, T - depth - r), 0.0, r + up, r + up).unwrap()
}

/// Countersunk, a hole through is a bore of its own radius, the countersink told beside; from
/// below, only the hole is seen.
#[test]
fn a_countersunk_hole_is_a_bore_and_a_cone() {
    let s = cut(&[drill(100.0, 100.0, 2.5, 20.0), countersink(100.0, 100.0, 6.0, 0.0)]);
    assert_countersunk(&s);
    // Its turned faces held as splines, as many STEP files hold them.
    let mut r = s.record().clone();
    let turned: Vec<usize> = (0..r.faces.len()).filter(|&f| s.face_turned(f as u32).is_some()).collect();
    for f in &turned {
        r.faces[*f].surface = r.faces[*f].nurbs.take().unwrap().into_inner();
    }
    let splined = Solid::from_record(r);
    assert!(turned.len() == 2 && turned.iter().all(|&f| splined.face_turned(f as u32).is_none()));
    assert_countersunk(&splined);
    assert_countersunk(&through_step(s));
}

#[track_caller]
fn assert_countersunk(s: &Solid) {
    let p = seen(s);
    assert_eq!(p.missed, Default::default());
    let m = only(&p);
    let b = bores(m);
    assert!(m.through && !m.open && b.len() == 1 && (b[0].radius - 2.5).abs() < 1e-6);
    let [c] = &p.cones[..] else { panic!("{:?}", p.cones) };
    assert!(c.grade < 0.0 && c.centre.distance(v(100.0, 100.0)) < 1e-6);
    assert!((c.radii[0] - 2.5).abs() < 1e-6 && (c.radii[1] - 6.0).abs() < 1e-6);
    assert!(c.depth_at(c.radii[1]).abs() < 1e-6 && (c.depth_at(c.radii[0]) - 3.5).abs() < 1e-6);
    assert!((area(&p.outline) - (600.0 * 300.0 - PI * 2.5 * 2.5)).abs() < 1e-3);
    let q = s.project(&below(), &[]).unwrap();
    assert!(q.cones.is_empty() && only(&q).through && q.missed == Default::default(), "{q:?}");
    assert!(untold(s).abs() < 1e-3, "{}", untold(s));
}

/// Under a counterbore, the countersink starts at its floor and stays in its place.
#[test]
fn a_countersink_in_a_counterbore() {
    let s = cut(&[drill(100.0, 100.0, 12.0, 5.0), drill(100.0, 100.0, 2.0, 20.0), countersink(100.0, 100.0, 6.0, 5.0)]);
    let p = seen(&s);
    let of: Vec<_> = p.machinings.iter().map(|m| (m.depth.round(), m.through, bores(m))).collect();
    let [(5.0, false, a), (18.0, true, b)] = &of[..] else { panic!("{of:?}") };
    assert!((a[0].radius - 12.0).abs() < 1e-6 && (b[0].radius - 2.0).abs() < 1e-6);
    assert!((p.cones[0].depth_at(6.0) - 5.0).abs() < 1e-6 && untold(&s).abs() < 1e-3);
}

/// A blind bore with a drill's tip is as deep as its full width.
#[test]
fn a_drill_s_tip_ends_a_bore() {
    let bore = drill(100.0, 100.0, 4.0, 8.0);
    let tip = Solid::new_cone(DVec3::new(100.0, 100.0, T - 10.0), 0.0, 4.0, 2.0).unwrap();
    let s = cut(&[bore.boolean(&tip, BooleanOp::Union).unwrap()]);
    let p = seen(&s);
    let m = only(&p);
    assert!((m.depth - 8.0).abs() < 1e-6 && !m.through && bores(m).len() == 1, "{m:?}");
    assert!(p.cones[0].radii[0] == 0.0 && (p.cones[0].apex - 10.0).abs() < 1e-6);
    assert!(p.missed == Default::default() && untold(&s).abs() < 1e-3);
}

/// Cut by the part's edge, a countersink is seen to it; standing, a cone hides nothing.
#[test]
fn cones_cut_and_standing() {
    let s = cut(&[drill(100.0, 4.0, 2.0, 20.0), countersink(100.0, 4.0, 6.0, 0.0)]);
    let p = seen(&s);
    assert_eq!(p.missed, Default::default());
    assert!(p.cones.len() == 1 && only(&p).through && !only(&p).open);
    assert!((area(&p.outline) - (600.0 * 300.0 - PI * 4.0)).abs() < 1e-3, "{}", area(&p.outline));
    let pin = Solid::new_cone(DVec3::new(300.0, 150.0, T), 10.0, 6.0, 4.0).unwrap();
    let s = board_box().boolean(&pin, BooleanOp::Union).unwrap();
    let p = seen(&s);
    assert!(p.cones.len() == 1 && p.cones[0].grade > 0.0 && p.missed == Default::default());
    assert!((p.thickness - 22.0).abs() < 1e-6 && untold(&s).abs() < 1e-3);
}

/// One region of this area, between these depths.
#[track_caller]
fn assert_round(p: &Projection, covers: f64, depths: [f64; 2]) {
    let [r] = &p.rounds[..] else { panic!("{:?}", p.rounds) };
    assert!((area(std::slice::from_ref(&r.region)) - covers).abs() < 1e-3, "{}", area(std::slice::from_ref(&r.region)));
    assert!(r.depths.iter().zip(depths).all(|(a, b)| (a - b).abs() < 0.02), "{:?}", r.depths);
}

/// An edge rounded, a quarter turn, is seen on its width; a half round, on both sides.
#[test]
fn rounded_edges_are_seen_to_their_silhouette() {
    let quarter = [
        Corner::new(v(0.0, 0.0)),
        Corner::new(v(600.0, 0.0)),
        Corner::arc(v(600.0, 12.0), bulge_of(FRAC_PI_2)),
        Corner::new(v(594.0, 18.0)),
        Corner::new(v(0.0, 18.0)),
    ];
    let half = [Corner::new(v(0.0, 0.0)), Corner::arc(v(591.0, 0.0), 1.0), Corner::new(v(591.0, 18.0)), Corner::new(v(0.0, 18.0))];
    for (profile, r, below_too) in [(&quarter[..], 6.0, false), (&half[..], 9.0, true)] {
        let s = section_along_y(profile);
        let p = seen(&s);
        assert_eq!(p.missed, Default::default());
        assert_round(&p, r * 300.0, [0.0, r]);
        assert!((area(&p.outline) - 600.0 * 300.0).abs() < 1e-3 && p.outline.len() == 1 && p.machinings.is_empty());
        let q = s.project(&below(), &[]).unwrap();
        assert!(q.missed == Default::default() && q.rounds.len() == usize::from(below_too));
        assert!((area(&q.outline) - 600.0 * 300.0).abs() < 1e-3);
    }
}

/// A dowel lying down, straight or askew, and a ball: their outlines are exact.
#[test]
fn round_solids_are_seen_whole() {
    for turn in [DAffine3::from_rotation_y(FRAC_PI_2), DAffine3::from_rotation_z(0.4) * DAffine3::from_rotation_y(FRAC_PI_2)] {
        let p = seen(&Solid::new_cylinder(DVec3::ZERO, 5.0, 40.0).unwrap().transformed(&turn).unwrap());
        assert_eq!(p.missed, Default::default());
        assert_round(&p, 400.0, [0.0, 5.0]);
        assert!((area(&p.outline) - 400.0).abs() < 1e-3 && (p.thickness - 10.0).abs() < 1e-6);
    }
    let p = seen(&Solid::new_sphere(DVec3::new(10.0, 0.0, 0.0), 8.0).unwrap());
    assert_eq!(p.missed, Default::default());
    assert_round(&p, PI * 64.0, [0.0, 8.0]);
    assert!((area(&p.outline) - PI * 64.0).abs() < 1e-3);
}

/// A hole's rims rounded on both sides leave its own radius.
#[test]
fn a_hole_with_rounded_rims_keeps_its_radius() {
    let quarter = bulge_of(FRAC_PI_2);
    let c = |x, y| Corner::new(v(x, y));
    // The tool's half section, (radius, height): it swells to 8 round the rims of a bore of 5.
    let profile = [
        c(0.0, -1.0),
        c(8.0, -1.0),
        Corner::arc(v(8.0, 0.0), -quarter),
        c(5.0, 3.0),
        Corner::arc(v(5.0, 15.0), -quarter),
        c(8.0, 18.0),
        c(8.0, 19.0),
        c(0.0, 19.0),
    ];
    let s = cut(&[Solid::new_revolution(DVec3::new(100.0, 100.0, 0.0), &profile).unwrap()]);
    for s in [&s, &through_step(s.clone())] {
        let p = seen(s);
        assert_eq!(p.missed, Default::default());
        assert_round(&p, PI * (64.0 - 25.0), [0.0, 3.0]);
        let m = only(&p);
        assert!(m.through && matches!(bores(m)[..], [b] if (b.radius - 5.0).abs() < 1e-6), "{m:?}");
    }
}

/// A dish from the top is no machining; a ball-nosed bore is one, as deep as its full width.
#[test]
fn bowls() {
    let ball = |z: f64, r: f64| Solid::new_sphere(DVec3::new(300.0, 150.0, z), r).unwrap();
    let p = seen(&cut(&[ball(T, 12.0)]));
    assert_eq!(p.missed, Default::default());
    assert_round(&p, PI * 144.0, [0.0, 12.0]);
    // The bottom is under the dish: no hole through.
    assert!(p.machinings.is_empty() && (area(&p.outline) - 600.0 * 300.0).abs() < 1e-3);
    let nose = drill(300.0, 150.0, 5.0, 8.0).boolean(&ball(T - 8.0, 5.0), BooleanOp::Union).unwrap();
    let p = seen(&cut(&[nose]));
    assert_eq!(p.missed, Default::default());
    let m = only(&p);
    assert!((m.depth - 8.0).abs() < 0.01 && !m.through && bores(m).len() == 1, "{m:?}");
}

/// Cabineos at places, angles and overflows drawn at random, the board placed anywhere.
fn at_random(mut seed: u64) {
    let mut rnd = |a: f64, b: f64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        a + (b - a) * ((seed >> 33) as f64 / (1u64 << 31) as f64)
    };
    for i in 0..8 {
        let (x, turn, over) = (rnd(50.0, 550.0), rnd(-0.5, 0.5), rnd(0.5, 6.5));
        let centres: Vec<DVec2> = (0..3).map(|k| v(x, R - over) + v(turn.sin(), turn.cos()) * 11.2 * f64::from(k)).collect();
        let tools: Vec<Solid> = centres.iter().map(|c| drill(c.x, c.y, R, DEEP)).collect();
        let t = DAffine3::from_translation(DVec3::new(rnd(-3e3, 3e3), rnd(-3e3, 3e3), rnd(-1e3, 1e3)))
            * DAffine3::from_rotation_z(rnd(0.0, 6.0))
            * DAffine3::from_rotation_x(rnd(0.0, 3.0));
        let s = cut(&tools).transformed(&t).unwrap();
        let p = s.project(&ProjectionTask { frame: t, ..above() }, &[]).unwrap();
        let m = only(&p);
        assert!(m.open && sources(m) == [ToolSource::Arcs] && m.cuts[0].region.outer.segs.len() == 4, "{i}: {m:?}");
        assert!((area(&cleared(m)) - cabineo_area()).abs() < 1e-3, "{i}");
        // Whole: round each centre, to the radius.
        let points = loop_points(&m.cuts[0].region.outer, 1e-3);
        let near = |c: DVec2| points.iter().map(|p| p.distance(c)).fold(f64::INFINITY, f64::min);
        assert!(centres.iter().all(|c| (near(*c) - R).abs() < 2e-3), "{i}");
    }
}

#[test]
fn cabineos_at_random_1() {
    at_random(1);
}

#[test]
fn cabineos_at_random_2() {
    at_random(777);
}

/// A board drilled 60 times with 6 Cabineos: the time decision 0094 asks for, with room for a busy
/// machine.
#[test]
fn a_drilled_board_is_quick() {
    let mut tools: Vec<Solid> = (0..60).map(|i| drill(37.0, 20.0 + 4.3 * f64::from(i), 1.5, 12.0)).collect();
    tools.extend((0..6).flat_map(|i| cabineo(80.0 + 80.0 * f64::from(i))));
    let s = cut(&tools);
    let start = Instant::now();
    let p = seen(&s);
    let spent = start.elapsed();
    println!("a drilled board: {spent:?}");
    assert_eq!(p.machinings.len(), 66);
    assert!(spent < Duration::from_millis(500), "{spent:?}");
}

/// A part placed mirrored is seen as it stands: its Cabineo on the other side.
#[test]
fn a_mirrored_part_is_seen_as_it_stands() {
    let s = cut(&cabineo(100.0));
    let mirror = DAffine3::from_scale(DVec3::new(-1.0, 1.0, 1.0));
    let p = s.project(&ProjectionTask { frame: mirror, ..above() }, &[]).unwrap();
    assert_cabineo(&p, -100.0);
    assert!((area(&p.outline) - area(&seen(&s).outline)).abs() < 1e-6);
}

/// What is drawn of a loop stays on it: a slanted bore's ellipse, closed.
#[test]
fn a_loop_is_drawn_along_its_curves() {
    let p = seen(&Solid::new_cylinder(DVec3::ZERO, 5.0, 40.0).unwrap().transformed(&DAffine3::from_rotation_x(0.5)).unwrap());
    for l in p.outline.iter().chain(&p.levels.iter().flat_map(|l| l.regions.clone()).collect::<Vec<_>>()).flat_map(|r| r.loops()) {
        let points = loop_points(l, 0.01);
        assert!(points.len() > 8);
        let exact: Vec<DVec2> = (l.segs.iter())
            .flat_map(|s| (0..200).map(move |k| solidcore_ops::prism::segment_point(s, f64::from(k) / 200.0)))
            .map(|p| v(p.x, p.y))
            .collect();
        assert!(points.iter().all(|p| exact.iter().any(|q| q.distance(*p) < 0.2)));
        let near = |q: &DVec2| (0..points.len()).any(|i| off(*q, points[i], points[(i + 1) % points.len()]) < 0.02);
        assert!(exact.iter().all(near));
    }
}

fn off(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let t = ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
    p.distance(a.lerp(b, t))
}

/// A machining body without a flat face turned to the view tells nothing; the part is seen all
/// the same.
#[test]
fn a_round_machining_body_does_not_stop_the_view() {
    let board = Solid::new_box(DVec3::ZERO, DVec3::new(100.0, 100.0, 40.0)).unwrap();
    let bore = Solid::new_cylinder(DVec3::ZERO, 5.0, 200.0).unwrap();
    let across = DAffine3::from_translation(DVec3::new(50.0, -20.0, 20.0)) * DAffine3::from_rotation_x(-FRAC_PI_2);
    let drilled = board.boolean(&bore.transformed(&across).unwrap(), BooleanOp::Difference).unwrap();
    let p = drilled.project(&ProjectionTask { tools: vec![(1, across)], ..above() }, &[&bore]).unwrap();
    assert_eq!((p.cross_bores.len(), p.machinings.len()), (1, 0));
}

/// A grille seen askew: its bars' borders, on the same lines, fall a grid step apart.
#[test]
fn a_grille_seen_askew_does_not_hang() {
    let mut grille = Solid::new_box(DVec3::ZERO, DVec3::new(300.0, 200.0, 5.0)).unwrap();
    for (i, j) in (0..8).flat_map(|i| (0..5).map(move |j| (f64::from(i), f64::from(j)))) {
        let slot = Solid::new_box(DVec3::new(12.0 + i * 35.0, 11.0 + j * 37.0, 2.0), DVec3::new(27.0, 29.0, 10.0)).unwrap();
        grille = grille.boolean(&slot, BooleanOp::Difference).unwrap();
    }
    let started = Instant::now();
    let p = grille.project(&ProjectionTask { frame: DAffine3::from_rotation_z(33f64.to_radians()), ..above() }, &[]).unwrap();
    assert_eq!(p.machinings.len(), 40);
    assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
}

/// A bore some STEP files hold as a cone without an angle is a bore across the view all the same.
#[test]
fn a_straight_cone_is_a_cross_bore() {
    let bore = Solid::new_cylinder(DVec3::new(50.0, 50.0, -5.0), 5.0, 60.0).unwrap();
    let drilled = Solid::new_box(DVec3::ZERO, DVec3::new(100.0, 100.0, 40.0)).unwrap().boolean(&bore, BooleanOp::Difference).unwrap();
    let mut json = serde_json::to_value(&drilled).unwrap();
    let mut held = 0;
    for face in json["faces"].as_array_mut().unwrap() {
        let surface = face["surface"].as_object_mut().unwrap();
        if surface["kind"] == "cylinder" {
            let radius = surface.remove("radius").unwrap();
            surface.insert("kind".into(), "cone".into());
            surface.insert("radius_at_origin".into(), radius);
            surface.insert("half_angle".into(), 0.0.into());
            held += 1;
        }
    }
    assert!(held > 0, "{}", json["faces"]);
    let solid: Solid = serde_json::from_value(json).unwrap();
    let front = DAffine3::from_rotation_x(FRAC_PI_2);
    let p = solid.project(&ProjectionTask { frame: front, ..above() }, &[]).unwrap();
    assert_eq!((p.cross_bores.len(), p.missed.faces.len()), (1, 0));
}

/// A groove drawn as a body flush with the edges tells no overflow: the one asked for is computed.
/// Drawn past them, its own is taken, whatever is asked for.
#[test]
fn a_body_flush_with_the_edge_leaves_the_overflow_to_compute() {
    let board = Solid::new_box(DVec3::ZERO, DVec3::new(100.0, 100.0, T)).unwrap();
    let width = |past: f64| {
        let groove = Solid::new_box(DVec3::new(-past, 40.0, T - 5.0), DVec3::new(100.0 + 2.0 * past, 10.0, 5.0)).unwrap();
        let s = board.boolean(&groove, BooleanOp::Difference).unwrap();
        let task = ProjectionTask { overflow: Some(8.0), tools: vec![(1, DAffine3::IDENTITY)], ..above() };
        let p = s.project(&task, &[&groove]).unwrap();
        let m = only(&p);
        (m.cuts[0].source.clone(), area(&cleared(m)) / 10.0)
    };
    let (source, long) = width(0.0);
    assert!(source == ToolSource::Walls && (long - 116.0).abs() < 1e-6, "{source:?} {long}");
    let (source, long) = width(3.0);
    assert!(source == ToolSource::Body(0) && (long - 106.0).abs() < 1e-6, "{source:?} {long}");
}

/// The board (600 × 300) less `tools`, limited at its edge, seen with its blank.
fn of_blank(blank: &Solid, part: &Solid, tools: &[&Solid], overflow: Option<f64>) -> Projection {
    let n = tools.len() as u32;
    let task = ProjectionTask {
        overflow,
        tools: (0..n).map(|i| (i, DAffine3::IDENTITY)).collect(),
        limited: (0..n).collect(),
        blank: Some(Blank { positives: vec![(n, DAffine3::IDENTITY)], ..Blank::default() }),
        ..above()
    };
    let bodies: Vec<&Solid> = tools.iter().copied().chain([blank]).collect();
    part.project(&task, &bodies).unwrap()
}

fn block(from: [f64; 2], size: [f64; 2]) -> Solid {
    Solid::new_box(DVec3::new(from[0], from[1], -5.0), DVec3::new(size[0], size[1], T + 10.0)).unwrap()
}

/// A notch and a bore cut right through at the edge are machinings, the contour the blank's.
#[test]
fn what_is_cut_through_at_the_edge_is_apart_from_the_contour() {
    // The notch's body goes 2 m past the board, as a shelf's would.
    let (notch, bore) = (block([200.0, -2000.0], [18.0, 2050.0]), drill(400.0, 4.0, 10.0, T + 2.0));
    let part = cut(&[notch.clone(), bore.clone()]);
    let p = of_blank(&board_box(), &part, &[&notch, &bore], Some(5.0));
    assert!(!p.missed.blank);
    assert!((area(p.contour()) - 600.0 * 300.0).abs() < 1e-3 && area(&p.outline) < area(p.contour()) - 900.0);
    assert_eq!(p.machinings.len(), 2);
    assert!(p.machinings.iter().all(|m| m.through && m.open && m.cuts.len() == 1), "{:?}", p.machinings);
    let bored = p.machinings.iter().find(|m| m.cuts[0].bore.is_some()).unwrap();
    assert!(bored.cuts[0].source == ToolSource::Body(1) && (area(&cleared(bored)) - 100.0 * PI).abs() < 1e-3);
    let notched = p.machinings.iter().find(|m| m.cuts[0].bore.is_none()).unwrap();
    assert!((area(&cleared(notched)) - 18.0 * 55.0).abs() < 1e-3, "{notched:?}");
    // No overflow: up to the edge.
    let p = of_blank(&board_box(), &part, &[&notch, &bore], None);
    assert!(p.machinings.iter().any(|m| (area(&cleared(m)) - 18.0 * 50.0).abs() < 1e-3));
    // Not asked for: the finished part's contour.
    let p = seen(&part);
    assert!(p.machinings.is_empty() && p.blank.is_empty());
}

/// A blank cut to length has the part's; a notch at the end cut stays a machining.
#[test]
fn a_blank_cut_to_length_is_no_machining() {
    let blank = Solid::new_box(DVec3::ZERO, DVec3::new(620.0, 300.0, T)).unwrap();
    let (end, notch) = (block([600.0, -10.0], [50.0, 320.0]), block([560.0, -10.0], [100.0, 60.0]));
    let less = |s: &Solid, t: &Solid| s.boolean(t, BooleanOp::Difference).unwrap();
    let p = of_blank(&blank, &less(&blank, &end), &[&end], Some(5.0));
    assert!(!p.missed.blank && p.machinings.is_empty());
    assert!((area(p.contour()) - 600.0 * 300.0).abs() < 1e-3);
    let p = of_blank(&blank, &less(&less(&blank, &end), &notch), &[&end, &notch], Some(5.0));
    assert!((area(p.contour()) - 600.0 * 300.0).abs() < 1e-3);
    assert!((area(&cleared(only(&p))) - 45.0 * 55.0).abs() < 1e-3, "{:?}", p.machinings);
}

/// Halved from both sides, no body right through; the blanks limited by an intersection.
#[test]
fn a_notch_no_body_cuts_alone_is_told_by_the_shape() {
    let at = |z: f64| Solid::new_box(DVec3::new(100.0, -10.0, z), DVec3::new(40.0, 60.0, 10.0)).unwrap();
    let (top, under) = (at(T - 9.0), at(-1.0));
    let part = cut(&[top.clone(), under.clone()]);
    let p = of_blank(&board_box(), &part, &[&top, &under], Some(5.0));
    let m = p.machinings.iter().find(|m| m.through).unwrap();
    assert!((area(&cleared(m)) - 40.0 * 55.0).abs() < 1e-3, "{:?}", p.machinings);

    let round = Solid::new_cylinder(DVec3::new(300.0, 150.0, -5.0), 140.0, T + 10.0).unwrap();
    // Off the disc's lowest point: there, it would narrow the part.
    let notch = block([190.0, 40.0], [30.0, 30.0]);
    let part = board_box().boolean(&round, BooleanOp::Intersection).unwrap().boolean(&notch, BooleanOp::Difference).unwrap();
    let task = ProjectionTask {
        tools: vec![(0, DAffine3::IDENTITY)],
        limited: vec![0],
        blank: Some(Blank { positives: vec![(1, DAffine3::IDENTITY)], intersects: vec![(2, DAffine3::IDENTITY)], ..Blank::default() }),
        ..above()
    };
    for frame in [DAffine3::IDENTITY, below().frame, DAffine3::from_rotation_z(0.6)] {
        let p = part.project(&ProjectionTask { frame, ..task.clone() }, &[&notch, &board_box(), &round]).unwrap();
        assert!(!p.missed.blank && (area(p.contour()) - 140.0 * 140.0 * PI).abs() < 1e-2, "{}", area(p.contour()));
        assert!(only(&p).through && only(&p).cuts[0].source == ToolSource::Walls, "{:?}", p.machinings);
    }
}

/// A cutter's path drawn round a corner, most of it outside, to round it: written whole.
#[test]
fn a_path_drawn_round_a_corner_is_whole() {
    // Its inner side rounds the board's corner (600, 0), its outer one 50 mm away.
    let quarter = bulge_of(FRAC_PI_2);
    let path = [
        Corner::new(v(500.0, 0.0)),
        Corner::new(v(500.0, -50.0)),
        Corner::arc(v(570.0, -50.0), quarter),
        Corner::new(v(650.0, 30.0)),
        Corner::new(v(650.0, 100.0)),
        Corner::new(v(600.0, 100.0)),
        Corner::arc(v(600.0, 30.0), -quarter),
        Corner::new(v(570.0, 0.0)),
    ];
    let path = Solid::new_prism(DVec3::new(0.0, 0.0, -5.0), &path, T + 10.0).unwrap();
    let part = cut(std::slice::from_ref(&path));
    let task = ProjectionTask {
        tools: vec![(0, DAffine3::IDENTITY)],
        blank: Some(Blank { positives: vec![(1, DAffine3::IDENTITY)], ..Blank::default() }),
        ..above()
    };
    let p = part.project(&task, &[&path, &board_box()]).unwrap();
    assert!((area(p.contour()) - 600.0 * 300.0).abs() < 1e-3);
    let m = only(&p);
    let whole = 2.0 * 70.0 * 50.0 + PI / 4.0 * (80.0 * 80.0 - 30.0 * 30.0);
    assert_eq!(sources(m), [ToolSource::Body(0)]);
    assert!(m.through && (area(&cleared(m)) - whole).abs() < 1e-3, "{} {whole}", area(&cleared(m)));
}

/// A blank already cut keeps its cuts in the contour, and so does what no machining takes away: a
/// corner rounded, a notch's mouth.
#[test]
fn the_contour_follows_what_no_machining_cuts() {
    let (with, apart) = (block([100.0, -10.0], [40.0, 60.0]), block([300.0, -10.0], [40.0, 60.0]));
    let at = |i| (i, DAffine3::IDENTITY);
    let task = ProjectionTask { tools: vec![at(0)], blank: Some(Blank { positives: vec![at(1)], ..Blank::default() }), ..above() };
    let own = cut(std::slice::from_ref(&with));
    let p = cut(&[with, apart.clone()]).project(&task, &[&apart, &own]).unwrap();
    assert!((area(p.contour()) - (600.0 * 300.0 - 40.0 * 50.0)).abs() < 1e-3);
    assert_eq!(sources(only(&p)), [ToolSource::Body(0)]);

    // Rounded once cut: 20 mm at two corners, one of them the notch's mouth.
    let quarter = bulge_of(FRAC_PI_2);
    let rounded = [
        Corner::new(v(0.0, 0.0)),
        Corner::arc(v(280.0, 0.0), quarter),
        Corner::new(v(300.0, 20.0)),
        Corner::new(v(300.0, 50.0)),
        Corner::new(v(340.0, 50.0)),
        Corner::new(v(340.0, 0.0)),
        Corner::arc(v(580.0, 0.0), quarter),
        Corner::new(v(600.0, 20.0)),
        Corner::new(v(600.0, 300.0)),
        Corner::new(v(0.0, 300.0)),
    ];
    let part = Solid::new_prism(DVec3::ZERO, &rounded, T).unwrap();
    let node = Blank { positives: vec![at(1)], ..Blank::default() };
    let task = ProjectionTask { blank: Some(Blank { nodes: vec![node], ..Blank::default() }), ..task };
    let p = part.project(&task, &[&apart, &board_box()]).unwrap();
    let corner = (1.0 - PI / 4.0) * 20.0 * 20.0;
    assert!(!p.missed.blank && (area(p.contour()) - (600.0 * 300.0 - 2.0 * corner)).abs() < 1e-2, "{}", area(p.contour()));
    let m = only(&p);
    assert!(m.through && sources(m) == [ToolSource::Body(0)] && (area(&cleared(m)) - 40.0 * 60.0).abs() < 1e-3, "{m:?}");
}

/// Relief bores in the corners of a notch the contour follows: whole, though the notch leaves two
/// pieces of each; alone or in one body, right through or not.
#[test]
fn a_bore_round_a_notch_s_corner_is_whole() {
    let notch = block([200.0, -10.0], [60.0, 60.0]);
    let own = cut(std::slice::from_ref(&notch));
    // The corners (200, 50) and (260, 50) stand 0.24 mm out of their circles.
    for depth in [T + 2.0, 8.0] {
        let (left, right) = (drill(203.0, 47.0, 4.0, depth), drill(257.0, 47.0, 4.0, depth));
        let both = left.boolean(&right, BooleanOp::Union).unwrap();
        let at = |i| (i, DAffine3::IDENTITY);
        for tools in [vec![&left, &right], vec![&both]] {
            let n = tools.len() as u32;
            let part = tools.iter().fold(own.clone(), |s, t| s.boolean(t, BooleanOp::Difference).unwrap());
            let blank = Some(Blank { positives: vec![at(n)], ..Blank::default() });
            let task = ProjectionTask { tools: (0..n).map(at).collect(), blank, ..above() };
            let p = part.project(&task, &tools.iter().copied().chain([&own]).collect::<Vec<_>>()).unwrap();
            assert!(!p.missed.blank && (area(p.contour()) - (600.0 * 300.0 - 60.0 * 50.0)).abs() < 1e-2);
            assert_eq!(p.machinings.len(), 2, "{:?}", p.machinings);
            for m in &p.machinings {
                assert!(m.open && m.trace.len() == 2 && m.cuts.len() == 1, "{m:?}");
                assert!(m.cuts[0].bore.is_some_and(|b| (b.radius - 4.0).abs() < 1e-6));
                assert!((area(&cleared(m)) - 16.0 * PI).abs() < 1e-3);
            }
        }
    }
}

/// Flared bodies tell no cutter's run, but what they cut at the edge is no contour either.
#[test]
fn a_flared_cut_at_the_edge_is_apart_from_the_contour() {
    let flared = Solid::new_cone(DVec3::new(400.0, 4.0, -5.0), 8.0, 14.0, T + 10.0).unwrap();
    let p = of_blank(&board_box(), &cut(std::slice::from_ref(&flared)), &[&flared], Some(5.0));
    assert!(!p.missed.blank && (area(p.contour()) - 600.0 * 300.0).abs() < 1e-2, "{}", area(p.contour()));
    assert!(p.machinings.iter().any(|m| m.through && m.open));
}

/// A notch taking the blank's tip away, its body flush with the blank: past the contour, which
/// stops at the part's length, but not past the blank's edge: its overflow is computed.
#[test]
fn a_body_flush_with_a_tip_cut_away_runs_over_as_asked() {
    let tip = [v(0.0, 0.0), v(300.0, 0.0), v(400.0, 100.0), v(300.0, 200.0), v(0.0, 200.0)].map(Corner::new);
    let square = |by: f64| {
        let corners = [v(370.0, 100.0), v(385.0 + by / 2.0, 85.0 - by / 2.0), v(400.0 + by, 100.0), v(385.0 + by / 2.0, 115.0 + by / 2.0)];
        Solid::new_prism(DVec3::ZERO, &corners.map(Corner::new), T).unwrap()
    };
    let blank = Solid::new_prism(DVec3::ZERO, &tip, T).unwrap();
    let at = |i| (i, DAffine3::IDENTITY);
    let task = ProjectionTask { tools: vec![at(0)], blank: Some(Blank { positives: vec![at(1)], ..Blank::default() }), ..above() };
    let side = 15.0 * 2.0_f64.sqrt();
    for (by, source, cleared_side) in [(0.0, ToolSource::Walls, side + 5.0), (6.0, ToolSource::Body(0), side + 3.0 * 2.0_f64.sqrt())] {
        let notch = square(by);
        let p = blank.boolean(&notch, BooleanOp::Difference).unwrap().project(&task, &[&notch, &blank]).unwrap();
        assert!(!p.missed.blank && (p.bounds().unwrap().1.x - 385.0).abs() < 4.0);
        assert_eq!(sources(only(&p)), [source]);
        assert!((area(&cleared(only(&p))) - cleared_side * cleared_side).abs() < 1e-2, "{} {p:?}", area(&cleared(only(&p))));
    }
}

/// Beside another part, what is drawn past the spacing is left out, straight or round; a bore
/// stays whole, and so does what stops before it.
#[test]
fn a_cut_stops_where_the_next_part_may_lie() {
    let block = |x: f64, y: f64, w: f64, h: f64, z: f64| Solid::new_box(DVec3::new(x, y, z), DVec3::new(w, h, T)).unwrap();
    let arch = {
        let outer = Solid::new_cylinder(DVec3::new(300.0, 0.0, 10.0), 80.0, T).unwrap();
        outer.boolean(&Solid::new_cylinder(DVec3::new(300.0, 0.0, 0.0), 60.0, 3.0 * T).unwrap(), BooleanOp::Difference).unwrap()
    };
    let bore = Solid::new_cylinder(DVec3::new(0.0, 50.0, 10.0), 10.0, T).unwrap();
    let board = block(0.0, 0.0, 400.0, 200.0, 0.0);
    let at = |i| (i, DAffine3::IDENTITY);
    // Both sides; just short of it; a ring coming back outside.
    for (tool, reach, size, stopped) in [
        (&block(100.0, -100.0, 20.0, 400.0, 10.0), 4.0, Some(20.0 * 208.0), true),
        (&block(100.0, -100.0, 20.0, 400.0, 10.0), 0.0, Some(20.0 * 200.0), true),
        (&block(100.0, -4.0, 20.0, 208.0, 10.0), 4.0, Some(20.0 * 208.0), false),
        (&arch, 4.0, None, true),
        (&bore, 4.0, Some(100.0 * PI), false),
    ] {
        let task = ProjectionTask {
            tools: vec![at(0)],
            blank: Some(Blank { positives: vec![at(1)], ..Blank::default() }),
            reach: Some(reach),
            ..above()
        };
        let p = board.boolean(tool, BooleanOp::Difference).unwrap().project(&task, &[tool, &board]).unwrap();
        let m = only(&p);
        assert_eq!(m.stopped, stopped, "{m:?}");
        let (lo, _) = m
            .cuts
            .iter()
            .map(|c| loop_bounds(&c.region.outer))
            .fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |a, b| (a.0.min(b.0), a.1.max(b.1)));
        assert!(m.cuts[0].bore.is_some() || lo.y >= -reach - 1e-6, "{lo}");
        if let Some(size) = size {
            assert!((area(&cleared(m)) - size).abs() < 1e-2, "{}", area(&cleared(m)));
        }
    }
}

/// Drawn as one body, a pocket beside a hole through: with an overflow it runs over the hole by as
/// much, whole over it without. The same round it, beside a narrower one, and for a round hole.
#[test]
fn a_pocket_runs_over_a_deeper_place_by_the_overflow() {
    let rectangle = |x0: f64, y0: f64, x1: f64, y1: f64, depth| router(&polygon(&[v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)]), depth);
    let pocket = rectangle(100.0, 100.0, 200.0, 160.0, 6.0);
    let through = |s: Solid| {
        s.boolean(&Solid::new_box(DVec3::new(0.0, 0.0, -50.0), DVec3::new(600.0, 300.0, 50.0)).unwrap(), BooleanOp::Difference).unwrap()
    };
    let hole = |x0, y0, x1, y1| through(rectangle(x0, y0, x1, y1, T));
    let whole = 100.0 * 60.0;
    for (hole, over_it) in [
        (hole(60.0, 100.0, 100.0, 160.0), [whole + 5.0 * 60.0, whole + 40.0 * 60.0]),
        (hole(60.0, 120.0, 100.0, 140.0), [whole + 5.0 * 20.0, whole + 40.0 * 20.0]),
        // In its midst: a ring; an L about a corner of it, mitred.
        (hole(130.0, 110.0, 170.0, 150.0), [whole - 30.0 * 30.0, whole]),
        (hole(150.0, 130.0, 200.0, 160.0), [whole - 45.0 * 25.0, whole]),
        (through(drill(150.0, 130.0, 20.0, T)), [whole - PI * 15.0 * 15.0, whole]),
        // Too small for one not to reach the other side.
        (hole(150.0, 130.0, 156.0, 136.0), [whole, whole]),
        // From side to side: two.
        (hole(140.0, 100.0, 160.0, 160.0), [whole - 10.0 * 60.0, whole]),
    ] {
        let one = pocket.boolean(&hole, BooleanOp::Union).unwrap();
        let part = cut(std::slice::from_ref(&one));
        for (overflow, expected) in [Some(5.0), None].into_iter().zip(over_it) {
            let task = ProjectionTask { overflow, tools: vec![(0, DAffine3::IDENTITY)], ..above() };
            let p = part.project(&task, &[&one]).unwrap();
            let m = p.machinings.iter().find(|m| !m.through).unwrap();
            assert!((area(&cleared(m)) - expected).abs() < 1e-2, "{overflow:?} {} {expected}", area(&cleared(m)));
        }
    }
}

/// Bodies apart, a deeper one not through: the pocket runs over it by the overflow, whether drawn
/// over it or flush with it; what it is drawn past the part's edge stays; a counterbore is whole.
#[test]
fn a_body_runs_over_a_deeper_one_by_the_overflow() {
    let rectangle = |x0: f64, y0: f64, x1: f64, y1: f64, depth| router(&polygon(&[v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)]), depth);
    let shallow = |bodies: &[Solid], overflow| {
        let board = board_box();
        let placed = (0..bodies.len() as u32).map(|i| (i, DAffine3::IDENTITY)).collect();
        // The blank asked for: a place cut through at the edge is a machining.
        let blank = Some(Blank { positives: vec![(bodies.len() as u32, DAffine3::IDENTITY)], ..Default::default() });
        let all: Vec<&Solid> = bodies.iter().chain([&board]).collect();
        let p = cut(bodies).project(&ProjectionTask { overflow, tools: placed, blank, ..above() }, &all).unwrap();
        area(&cleared(&p.machinings[0]))
    };
    let pocket = rectangle(100.0, 100.0, 200.0, 160.0, 6.0);
    let whole = 100.0 * 60.0;
    for depth in [12.0, T] {
        for (deeper, with, without) in [
            // Over half of it, flush with its side, in its midst.
            (rectangle(100.0, 100.0, 150.0, 160.0, depth), 55.0 * 60.0, whole),
            (rectangle(60.0, 100.0, 100.0, 160.0, depth), 105.0 * 60.0, whole),
            (rectangle(130.0, 110.0, 170.0, 150.0, depth), whole - 30.0 * 30.0, whole),
        ] {
            let both = [pocket.clone(), deeper];
            for (overflow, expected) in [(Some(5.0), with), (None, without), (Some(0.0), without)] {
                let got = shallow(&both, overflow);
                assert!((got - expected).abs() < 1e-2, "{depth} {overflow:?} {got} {expected}");
            }
        }
        // Drawn 30 past the edge, over a deeper one drawn as far.
        let got = shallow(&[rectangle(100.0, -30.0, 200.0, 50.0, 6.0), rectangle(100.0, -30.0, 140.0, 50.0, depth)], Some(5.0));
        assert!((got - 65.0 * 80.0).abs() < 1e-2, "{depth} {got}");
        let got = shallow(&[drill(100.0, 100.0, 20.0, 5.0), drill(100.0, 100.0, 10.0, depth)], Some(5.0));
        assert!((got - PI * 400.0).abs() < 1e-2, "{depth} {got}");
    }
    // Three depths, nested: each over the next.
    let three = [pocket, rectangle(110.0, 110.0, 190.0, 150.0, 10.0), rectangle(125.0, 120.0, 175.0, 140.0, 14.0)];
    let got = shallow(&three, Some(5.0));
    assert!((got - (whole - 70.0 * 30.0)).abs() < 1e-2, "{got}");
}

/// Drilled sixty times, a pocket keeps a ring of its floor round each hole: without a boolean for
/// each, which took ten seconds.
#[test]
fn a_pocket_drilled_all_over_spares_each_hole() {
    let mut bodies = vec![router(&polygon(&[v(20.0, 20.0), v(580.0, 20.0), v(580.0, 280.0), v(20.0, 280.0)]), 6.0)];
    bodies.extend((0..60).map(|i| drill(50.0 + 50.0 * f64::from(i % 10), 50.0 + 40.0 * f64::from(i / 10), 8.0, T)));
    let tools = (0..61).map(|i| (i, DAffine3::IDENTITY)).collect();
    let task = ProjectionTask { overflow: Some(3.0), tools, ..above() };
    let p = cut(&bodies).project(&task, &bodies.iter().collect::<Vec<_>>()).unwrap();
    let [cut] = &p.machinings[0].cuts[..] else { panic!("{:?}", p.machinings[0]) };
    assert_eq!(cut.region.holes.len(), 60);
    assert!((area(&cleared(&p.machinings[0])) - (560.0 * 260.0 - 60.0 * PI * 25.0)).abs() < 1e-2);
}

/// A board 22 thick, one side of which is a Bézier curve of `degree` (3 or 8), `length` long and
/// bowed out, its rims there rounded by `r` above and below; and its outline.
fn rounded_on_a_curve(degree: usize, length: f64, bow: f64, r: f64) -> (Solid, Region2) {
    let at = |p: DVec2| Vec2 { x: p.x, y: p.y };
    let (from, to) = (v(400.0, 0.0), v(390.0, length));
    let mut p = [at(DVec2::ZERO); MAX_BEZIER_CTRL];
    for (k, q) in p.iter_mut().take(degree + 1).enumerate() {
        let t = k as f64 / degree as f64;
        *q = at(from.lerp(to, t) + v(4.0 * bow * t * (1.0 - t), 0.0));
    }
    let curve = match degree {
        3 => Seg2::Cubic { p0: p[0], p1: p[1], p2: p[2], p3: p[3] },
        _ => Seg2::Bezier { n: degree as u8, p },
    };
    let line = |a: DVec2, b: DVec2| Seg2::Line { a: at(a), b: at(b) };
    let (o, back) = (DVec2::ZERO, v(0.0, length));
    let region = Region2 { outer: Loop2 { segs: vec![line(o, from), curve, line(to, back), line(back, o)] }, holes: vec![] };
    let body = extrude_planar_regions(&Plane::XY, std::slice::from_ref(&region), 0.0, 22.0).unwrap();
    let board = Arc::new(Solid::from_record(body.to_record().unwrap().0));
    let middle = segment_point(&curve, 0.5);
    let leaf = TreeNode::Leaf { solid: 0, recipe: None };
    let child = TreeBody { id: 1, negative: false, intersect: false, placement: DAffine3::IDENTITY, node: leaf };
    let picks = [0.0, 22.0].map(|z| [middle.x, middle.y, z]).to_vec();
    let op = NodeOp::blend_of(Blend::Round, r, Vec::new());
    let job = Job { inputs: vec![board], tasks: vec![Task::Node { children: vec![child], op, picks }] };
    match run(&job).unwrap().pop() {
        Some(Output::Node { solid, refusal: None, failed, .. }) if failed.is_empty() => (solid, region),
        o => panic!("the node: {o:?}"),
    }
}

/// A drawing's exact lines refuse a part with a free surface: they would leave its outline
/// uncertain (docs/ui/drawing.md#lines). A round along straight edges is drawn.
#[test]
fn exact_lines_refuse_a_free_surface() {
    let lines = |s: &Solid| part_lines(s, &DAffine3::IDENTITY, DVec3::X, DVec3::Y, DVec3::NEG_Z);
    assert!(lines(&rounded_on_a_curve(3, 100.0, 10.0, 3.0).0).is_err());
    let quarter = [
        Corner::new(v(0.0, 0.0)),
        Corner::new(v(600.0, 0.0)),
        Corner::arc(v(600.0, 12.0), bulge_of(FRAC_PI_2)),
        Corner::new(v(594.0, 18.0)),
        Corner::new(v(0.0, 18.0)),
    ];
    assert!(!lines(&section_along_y(&quarter)).unwrap().visible.is_empty());
}

/// A round on a curved side is read though its mesh folds along the wall (the short one's), and
/// its border is the flat face's: the outline runs once, and can be filled.
#[test]
fn a_rounded_edge_on_a_free_curve_joins_its_face() {
    for (degree, length, bow) in [(3, 100.0, 10.0), (8, 600.0, 40.0)] {
        let (solid, region) = rounded_on_a_curve(degree, length, bow, 3.0);
        for task in [above(), below()] {
            let p = solid.project(&task, &[]).unwrap();
            assert_eq!(p.missed, Default::default(), "degree {degree}");
            assert!(p.rounds.len() == 1 && p.outline.len() == 1 && p.machinings.is_empty());
            assert!((area(&p.outline) - area(std::slice::from_ref(&region))).abs() < 0.01, "{}", area(&p.outline));
            // As the cutting diagrams draw it.
            let ring = loop_points(&p.outline[0].outer, 0.01);
            assert!(!ring_triangles(&ring, &[ring.len()]).is_empty(), "degree {degree}");
        }
    }
}

/// A sheet bent about Z, from the angle `from` to `to`, 400 outside and 19 thick, 500 high.
fn bent(from: f64, to: f64) -> Solid {
    let at = |r: f64, a: f64| DVec2::from_angle(a) * r;
    let b = bulge_of(to - from);
    let p = [Corner::arc(at(400.0, from), b), Corner::new(at(400.0, to)), Corner::arc(at(381.0, to), -b), Corner::new(at(381.0, from))];
    Solid::new_prism(DVec3::ZERO, &p, 500.0).unwrap()
}

/// Seen from the part's top or from under it, laid flat, its open pockets run 5 past its edge.
fn laid_flat(s: &Solid, back: bool) -> Projection {
    let frame = if back { DAffine3::from_rotation_x(PI) } else { DAffine3::IDENTITY };
    s.project(&ProjectionTask { frame, laid_flat: true, ..above() }, &[]).unwrap()
}

/// A hole drilled square to the sheet is its circle at its place, a groove along the bend has its
/// depth and width, a groove across it runs from edge to edge; seen from the other side, turned
/// over in its width.
#[test]
fn a_bent_sheet_is_seen_laid_flat() {
    let start = Instant::now();
    // About Y's direction: its length develops along X, backwards as the angle grows.
    let s = bent(FRAC_PI_2 - 0.85, FRAC_PI_2 + 0.85);
    let long = 390.5 * 1.7;
    let p = laid_flat(&s, false);
    let (lo, hi) = p.bounds().unwrap();
    assert!((hi - lo).abs_diff_eq(v(long, 500.0), 0.02), "{lo} {hi}");
    assert!((p.thickness - 19.0).abs() < 1e-3 && p.machinings.is_empty() && p.outline.len() == 1);
    assert_eq!(p.outline[0].outer.segs.len(), 4, "a rectangle");

    // Seen from Y, X to the right, Z goes down. Drilled at the angle 0.3 clockwise from Y: 0.3 of
    // the middle's radius from it.
    let turned = |s: Solid, a: f64| s.transformed(&DAffine3::from_rotation_z(-a)).unwrap();
    let bore = |r: f64, from: f64, z: f64| {
        let along = DAffine3::from_translation(DVec3::new(0.0, from, z)) * DAffine3::from_rotation_x(-FRAC_PI_2);
        Solid::new_cylinder(DVec3::ZERO, r, 500.0 - from).unwrap().transformed(&along).unwrap()
    };
    let ring = |r: f64| Solid::new_cylinder(DVec3::new(0.0, 0.0, -50.0), r, 700.0).unwrap();
    let slot = |lo: DVec3, size: DVec3, r: f64| Solid::new_box(lo, size).unwrap().boolean(&ring(r), BooleanOp::Difference).unwrap();
    let cuts = [
        turned(bore(17.5, 387.0, 100.0), 0.3),
        turned(bore(4.0, 300.0, 400.0), -0.4),
        // Along the bend's lines, 8 deep, 8 wide; and across, all along it.
        slot(DVec3::new(-4.0, 300.0, -20.0), DVec3::new(8.0, 200.0, 600.0), 392.0),
        slot(DVec3::new(-500.0, 0.0, 250.0), DVec3::new(1000.0, 500.0, 10.0), 395.0),
    ];
    let s = cuts.iter().fold(s, |s, c| s.boolean(c, BooleanOp::Difference).unwrap());
    let p = laid_flat(&s, false);
    let (lo, hi) = p.bounds().unwrap();
    assert!((hi - lo).abs_diff_eq(v(long, 500.0), 0.02), "{lo} {hi}");
    let middle = lo.midpoint(hi);
    let bores: Vec<(f64, bool, Bore)> =
        p.machinings.iter().flat_map(|m| m.cuts.iter().filter_map(|c| Some((m.depth, m.through, c.bore?)))).collect();
    let at = |r: f64| *bores.iter().find(|b| (b.2.radius - r).abs() < 1e-6).unwrap_or_else(|| panic!("{r}: {bores:?}"));
    let cup = at(17.5);
    assert!((cup.0 - 13.0).abs() < 0.01 && !cup.1, "{cup:?}");
    assert!((cup.2.centre - middle).abs_diff_eq(v(0.3 * 390.5, 250.0 - 100.0), 0.02), "{:?}", cup.2.centre - middle);
    let hole = at(4.0);
    assert!(hole.1 && (hole.2.centre - middle).abs_diff_eq(v(-0.4 * 390.5, 250.0 - 400.0), 0.02), "{hole:?} {middle}");
    let pocket = |depth: f64| p.machinings.iter().find(|m| (m.depth - depth).abs() < 0.05 && m.cuts[0].bore.is_none()).expect("a groove");
    assert!(p.undercuts.is_empty(), "the cup's bottom is wider than its mouth: {:?}", p.undercuts);
    let along = pocket(8.0);
    assert!(along.open && (area(&along.trace) / 500.0 - 8.0).abs() < 0.1, "{}", area(&along.trace) / 500.0);
    let across = pocket(5.0);
    assert!(across.open && (area(&cleared(across)) - 10.0 * (long + 10.0)).abs() < 120.0, "{}", area(&cleared(across)));

    // Written as any flat part: its bores are circles.
    let written = FlatDrawing::new(&p, lo, &crate::flat_file::layout(FlatFormat::Dxf), "").to_file();
    let written = String::from_utf8(written).unwrap();
    assert_eq!(written.lines().filter(|l| *l == "CIRCLE").count(), 2);
    assert!(["AGE_35.0_13.0", "PERCAGE_8.0_TRAVERSANT", "POCHE_8.0", "POCHE_5.0"].iter().all(|l| written.contains(l)), "{written}");

    let back = laid_flat(&s, true);
    let (lo, hi) = back.bounds().unwrap();
    let (m, bore) = back.machinings.iter().find_map(|m| Some((m, m.cuts[0].bore?))).expect("the hole through");
    assert!(back.machinings.len() == 1 && m.through, "{:?}", back.machinings);
    assert!((bore.centre - lo.midpoint(hi)).abs_diff_eq(v(-0.4 * 390.5, 400.0 - 250.0), 0.02), "{:?}", bore.centre - lo.midpoint(hi));
    println!("bent sheet: {:?}", start.elapsed());
}

/// What a bent sheet has cut straight in it, or bored in its edge, is told apart from what is cut
/// square to it.
#[test]
fn what_leans_in_a_bent_sheet_is_told_apart() {
    let s = bent(FRAC_PI_2 - 0.85, FRAC_PI_2 + 0.85);
    let block = |lo: DVec3, size: DVec3| Solid::new_box(lo, size).unwrap();
    // Straight along Y: a window 100 wide, off the middle (one wall seen from above), a groove 60 wide of a flat bottom, a slit of 6.
    let window = block(DVec3::new(40.0, 300.0, 100.0), DVec3::new(100.0, 200.0, 80.0));
    let groove = block(DVec3::new(-30.0, 392.0, 300.0), DVec3::new(100.0, 100.0, 40.0));
    let slit = block(DVec3::new(-3.0, 300.0, 400.0), DVec3::new(6.0, 200.0, 30.0));
    // A dowel's bore along the bend's lines, from the edge, in the middle of the thickness.
    let bore = Solid::new_cylinder(DVec3::new(-150.0, (390.5_f64.powi(2) - 150.0_f64.powi(2)).sqrt(), -10.0), 4.0, 40.0).unwrap();
    let s = [window, groove, slit, bore].iter().fold(s, |s, c| s.boolean(c, BooleanOp::Difference).unwrap());
    for back in [false, true] {
        let p = laid_flat(&s, back);
        assert!(p.missed.faces.is_empty(), "{:?}", p.missed);
        assert_eq!(p.machined_here(), !back, "the window's walls, the dowel are no machining of the back");
        let through: Vec<_> = p.machinings.iter().filter(|m| m.through).collect();
        let is = |wide: f64, high: f64| {
            let of = through.iter().find(|m| (area(&m.trace) - wide * high).abs() < 0.05 * wide * high);
            of.unwrap_or_else(|| panic!("{wide} {high}: {:?}", through.iter().map(|m| area(&m.trace)).collect::<Vec<_>>())).askew
        };
        assert!(through.len() == 2 && is(100.0 * 390.5 / 400.0, 80.0) && !is(6.0, 30.0), "back {back}");
        // The window's two sides along the bend's lines, not the two others.
        let askew = p.borders.iter().filter(|b| b.askew).flat_map(|b| b.points.windows(2)).map(|w| w[0].distance(w[1])).sum::<f64>();
        assert!((askew - 160.0).abs() < 1.0, "{askew}");
        let [dowel] = &p.cross_bores[..] else { panic!("{:?}", p.cross_bores) };
        assert!((dowel.length - 30.0).abs() < 0.05 && dowel.axis.y.abs() > 0.999 && (p.top - dowel.from.z - 9.5).abs() < 0.05, "{dowel:?}");
        assert!(p.shaped().len() >= if back { 2 } else { 3 }, "{:?}", p.shaped().iter().map(|s| s.depths).collect::<Vec<_>>());
        assert!(p.undercuts.is_empty(), "the groove's walls are none: {:?}", p.undercuts);
        // None of them is written as something to cut.
        let written = FlatDrawing::new(&p, DVec2::ZERO, &crate::flat_file::layout(FlatFormat::Dxf), "");
        let areas = |name: &str| written.layers.iter().filter(|l| l.name == name).map(|l| l.areas.len()).sum::<usize>();
        assert_eq!((areas("DECOUPE"), areas("RELIEF")), (1, p.shaped().len()));
    }
}

/// A dovetail groove hides its walls from the other side, where nothing is to be made.
#[test]
fn a_dovetail_is_told_from_its_side_only() {
    let s = Solid::new_box(DVec3::ZERO, DVec3::new(600.0, 400.0, 18.0)).unwrap();
    // Its section across X, 14 wide at the bottom face, 20 at its floor 8 up: drawn upright.
    let section = [(293.0, 0.0), (307.0, 0.0), (310.0, 8.0), (290.0, 8.0)].map(|(x, y)| Corner::new(v(x, y)));
    let tail = Solid::new_prism(DVec3::new(0.0, 0.0, -410.0), &section, 420.0).unwrap();
    let tail = tail.transformed(&DAffine3::from_rotation_x(FRAC_PI_2)).unwrap();
    let p = seen(&s.boolean(&tail, BooleanOp::Difference).unwrap());
    assert!(p.undercuts.is_empty() && p.shaped().is_empty() && !p.machined_here(), "{:?}", p.undercuts);
}

/// In a flat board: a groove in its edge and a dowel's bore, hidden from its face, are told where
/// they are, and how deep.
#[test]
fn what_the_edges_hold_is_told_from_the_face() {
    let s = Solid::new_box(DVec3::ZERO, DVec3::new(600.0, 400.0, 18.0)).unwrap();
    let groove = Solid::new_box(DVec3::new(-5.0, -5.0, 6.0), DVec3::new(610.0, 15.0, 6.0)).unwrap();
    let bore = Solid::new_cylinder(DVec3::ZERO, 4.0, 35.0).unwrap();
    let bore =
        bore.transformed(&(DAffine3::from_translation(DVec3::new(-5.0, 200.0, 9.0)) * DAffine3::from_rotation_y(FRAC_PI_2))).unwrap();
    let p = seen(&[groove, bore].iter().fold(s, |s, c| s.boolean(c, BooleanOp::Difference).unwrap()));
    let [hidden] = &p.undercuts[..] else { panic!("{:?}", p.undercuts) };
    assert!((area(std::slice::from_ref(&hidden.region)) - 6000.0).abs() < 0.1 && hidden.depths == [12.0, 12.0], "{hidden:?}");
    let shaped = p.shaped();
    assert_eq!(shaped.len(), 2);
    let (lo, hi) = skraft_kernel::projection::loop_bounds(&shaped[1].region.outer);
    assert!(lo.abs_diff_eq(v(0.0, 196.0), 1e-6) && hi.abs_diff_eq(v(30.0, 204.0), 1e-6), "{lo} {hi}");
    assert!(shaped[1].depths.iter().zip([5.0, 13.0]).all(|(a, b)| (a - b).abs() < 1e-6) && p.machinings.is_empty() && p.borders.is_empty());
}

/// Ends going past both skins, cut in two planes or with a tongue, are laid flat too, and count in the
/// part's length.
#[test]
fn a_bent_sheet_s_ends_go_past_its_skins() {
    let ring = bent(0.1, PI - 0.1);
    let block = |lo: DVec3, size: DVec3| Solid::new_box(lo, size).unwrap();
    // Cut by X = ±300 and Y = 240: the corner between them stands 384 from the axis.
    let cut = ring.boolean(&block(DVec3::new(-300.0, 240.0, -10.0), DVec3::new(600.0, 200.0, 520.0)), BooleanOp::Intersection).unwrap();
    // A tongue 6 thick, 8 long, along X at the end that stands on it.
    let half = bent(FRAC_PI_2, PI);
    let tongue = half.boolean(&block(DVec3::new(-1.0, 387.5, 0.0), DVec3::new(9.0, 6.0, 500.0)), BooleanOp::Union).unwrap();
    for (s, long) in [(cut, 2.0 * 390.5 * (300.0_f64 / 240.0).atan()), (tongue, 390.5 * (FRAC_PI_2 + (8.0_f64 / 387.5).atan()))] {
        let mesh = s.display_at(Quality::Tier(0)).unwrap().mesh;
        let listed = mesh.bent().unwrap().flat.unwrap().developed;
        assert!((listed - long).abs() < 0.05, "{listed} for {long}");
        for back in [false, true] {
            let (lo, hi) = laid_flat(&s, back).bounds().unwrap();
            assert!((hi - lo).abs_diff_eq(v(long, 500.0), 0.05), "{lo} {hi} for {long}");
        }
    }
}
