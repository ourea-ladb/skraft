//! A solid seen flat along a direction, exactly (docs/model/projection.md): its outline, the
//! regions seen at each depth, and the machinings read on them, each with what is missing in the
//! part and what a tool runs over. Computed by [`Task::Project`](crate::Task::Project).

use glam::{DAffine3, DVec2, DVec3};
use serde::{Deserialize, Serialize};
pub use solidcore_record::Region2;

#[cfg(feature = "engine")]
pub(crate) use flat::point;
pub(crate) use flat::side;
pub use flat::{across, loop_bounds, loop_points, parted, polygon};

#[cfg(feature = "engine")]
mod blank;
#[cfg(feature = "engine")]
mod curved;
mod flat;
#[cfg(feature = "engine")]
mod machinings;
#[cfg(feature = "engine")]
mod read;
#[cfg(feature = "engine")]
mod slanted;
#[cfg(feature = "engine")]
mod tiling;
#[cfg(feature = "engine")]
mod unbent;

/// A face covering less than this share of its own area, seen flat, is nearer a wall than a floor.
const STEEP: f64 = 0.5;
/// How near the points a depth is read at follow a curved border (mm).
const SHAPED_SAG: f64 = 0.1;

/// How to project a solid.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProjectionTask {
    /// Seen from its Z, laid on its X and Y (a frame of unit axes square to one another, in the
    /// solid's axes; left-handed when the solid is placed mirrored: seen so).
    pub frame: DAffine3,
    /// How far an open pocket's tool runs past the part's edge, mm; none: not at all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overflow: Option<f64>,
    /// The part's machining bodies (the job's inputs, placed in the solid's axes): what an open
    /// machining runs over is read on them first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<(u32, DAffine3)>,
    /// Those of `tools`, by rank, whose length past the part's edge tells nothing: another part's
    /// shape most often. Only their walls within the part are read, their overflow computed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub limited: Vec<u32>,
    /// The part's blanks, for what is cut at its edge to be told apart from its contour
    /// ([`Projection::blank`]); none: the contour is the finished part's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blank: Option<Blank>,
    /// The farthest a cut may run past the rectangle the part is cut in, mm: what is drawn beyond
    /// is left out, another part being there. None: as drawn. A bore stays whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reach: Option<f64>,
    /// A sheet bent about parallel lines, seen as it was before it was bent
    /// (docs/model/projection.md#bent-sheets): from the frame's Z, its length and width as the
    /// parts list has them. Its bodies, bent too, tell nothing: `tools` and `blank` are left out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub laid_flat: bool,
}

/// What a part is before its machinings: its blanks joined, limited by its intersections (the
/// job's inputs, placed in the solid's axes).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Blank {
    pub positives: Vec<(u32, DAffine3)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub intersects: Vec<(u32, DAffine3)>,
    /// The blanks under a round, a chamfer or a taper, joined to `positives`: their
    /// intersections limit them alone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<Blank>,
}

impl Blank {
    /// The bodies it names, in the order they are taken: its nodes', its own blanks, its intersections.
    fn bodies(&self) -> Vec<&(u32, DAffine3)> {
        let nodes = self.nodes.iter().flat_map(Blank::bodies);
        nodes.chain(&self.positives).chain(&self.intersects).collect()
    }
}

impl ProjectionTask {
    /// The bodies it names, in the order [`Solid::project`](crate::Solid::project) takes them: its
    /// tools, then its blank's.
    pub fn bodies(&self) -> impl Iterator<Item = &(u32, DAffine3)> {
        self.tools.iter().chain(self.blank.iter().flat_map(Blank::bodies))
    }
}

/// A solid seen flat, in its frame's X and Y.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Projection {
    /// What it covers, its holes through left out.
    pub outline: Vec<Region2>,
    /// What it covers with the places cut right through at its edge, told as machinings: its
    /// blanks' outline within its own length and width. Empty when there are none, or not asked for.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blank: Vec<Region2>,
    /// Its highest point, along the frame's Z.
    pub top: f64,
    /// From its highest point to its lowest.
    pub thickness: f64,
    /// What is seen, flat across the view, by depth under the highest point, the shallowest first.
    pub levels: Vec<Level>,
    /// The slanted planar faces seen, each at a depth of its own at each point.
    pub slopes: Vec<Slope>,
    /// The cones along the view seen: countersinks, chamfered rims, drills' tips.
    pub cones: Vec<Cone>,
    /// The other curved faces seen, rounds most often.
    pub rounds: Vec<Round>,
    /// The shallowest first, those through last.
    pub machinings: Vec<Machining>,
    /// Its whole round holes that do not run along the view.
    pub cross_bores: Vec<CrossBore>,
    /// The faces turned to the view that others hide: what an undercut, or a groove in an edge, clears.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub undercuts: Vec<Shaped>,
    /// The outline's borders, holes included, parted by whether their walls stand square to the
    /// sheet; empty when all do. Told of a sheet laid flat only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub borders: Vec<Border>,
    pub missed: Missed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Level {
    pub depth: f64,
    pub regions: Vec<Region2>,
}

/// A slanted planar face seen flat: no machining of one depth.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Slope {
    pub region: Region2,
    /// Its plane's depth at the frame's origin.
    pub depth: f64,
    /// How much deeper it gets along X and Y, mm for a mm.
    pub grade: DVec2,
}

impl Slope {
    pub fn depth_at(&self, p: DVec2) -> f64 {
        self.depth + self.grade.dot(p)
    }
}

/// A face on a cone along the view, seen flat.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cone {
    pub region: Region2,
    pub centre: DVec2,
    /// The nearest and the farthest it gets from its axis: none at a drill's tip.
    pub radii: [f64; 2],
    /// Its cone's depth at the axis.
    pub apex: f64,
    /// How much deeper it gets away from the axis, mm for a mm: negative for a hollow one.
    pub grade: f64,
}

impl Cone {
    /// Its depth at `radius` from its axis.
    pub fn depth_at(&self, radius: f64) -> f64 {
        self.apex + self.grade * radius
    }
}

/// A curved face on no cone along the view, seen flat.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Round {
    pub region: Region2,
    /// Its shallowest and its deepest, by its mesh ([`DISPLAY_CHORD`](crate::DISPLAY_CHORD)).
    pub depths: [f64; 2],
    /// That mesh, seen flat: its Z the depth.
    pub mesh: Vec<[DVec3; 3]>,
}

impl Round {
    fn steep(&self) -> bool {
        steep(&self.mesh)
    }

    /// Its depth at `p`, by its mesh.
    pub fn depth_at(&self, p: DVec2) -> f64 {
        flat::on_mesh(&self.mesh, p).map_or(self.depths[0], |d| d.clamp(self.depths[0], self.depths[1]))
    }
}

/// What the projection does not tell of the solid: nothing when all are zero, the solid's volume
/// then being its outline's less what both sides take away.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Missed {
    /// The faces not along the view that could not be projected, by their rank in the solid (a
    /// curved one turned both ways that no plane cuts where it turns), the cross bores' apart.
    pub faces: Vec<u32>,
    /// The area of the faces turned to the view that others hide (an undercut), mm².
    pub hidden: f64,
    /// The blanks were asked for and could not be read: the contour is the finished part's.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub blank: bool,
}

/// A place that no tool going straight down clears to one depth, seen flat.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shaped {
    pub region: Region2,
    /// Its shallowest and its deepest.
    pub depths: [f64; 2],
    /// Is it a drill's tip, told with its bore already?
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tip: bool,
    /// Is it nearer a wall than a floor: its depths are those of the place beside it?
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub steep: bool,
}

/// A stretch of the outline, open.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Border {
    pub points: Vec<DVec2>,
    /// Do its walls lean once the sheet is laid flat? It is then to be trimmed after the bend.
    pub askew: bool,
}

impl Projection {
    /// Is something to be made from the side seen: more than what runs through, whose walls may
    /// show, and what is made from the edges?
    pub fn machined_here(&self) -> bool {
        let curved = self.rounds.iter().any(|r| !r.steep());
        self.machinings.iter().any(|m| !m.through) || !(self.slopes.is_empty() && self.cones.is_empty()) || curved
    }

    /// Is there something in it that does not go right through, from this side or its edges?
    pub fn has_depths(&self) -> bool {
        self.machined_here() || !(self.cross_bores.is_empty() && self.undercuts.is_empty())
    }

    /// What goes right through alone: a part glued up in layers is machined once it is, and no
    /// depth in it is one layer's.
    pub fn through_only(&self) -> Projection {
        Projection {
            machinings: self.machinings.iter().filter(|m| m.through).cloned().collect(),
            slopes: Vec::new(),
            cones: Vec::new(),
            rounds: Vec::new(),
            cross_bores: Vec::new(),
            undercuts: Vec::new(),
            ..self.clone()
        }
    }

    /// All that is no machining of one depth cut square from the view: slopes, countersinks,
    /// rounds, undercuts, bores in the edges, and the machinings whose walls lean.
    pub fn shaped(&self) -> Vec<Shaped> {
        let corners = |r: &Region2| loop_points(&r.outer, SHAPED_SAG);
        let range = |depths: Vec<f64>| depths.into_iter().fold([f64::INFINITY, 0.0_f64], |[lo, hi], d| [lo.min(d.max(0.0)), hi.max(d)]);
        let slopes = self.slopes.iter().map(|s| Shaped {
            region: s.region.clone(),
            depths: range(corners(&s.region).into_iter().map(|p| s.depth_at(p)).collect()),
            tip: false,
            steep: false,
        });
        let cones = self.cones.iter().map(|c| Shaped {
            region: c.region.clone(),
            depths: range(c.radii.map(|r| c.depth_at(r)).to_vec()),
            tip: c.radii[0] == 0.0 && c.grade < 0.0,
            steep: false,
        });
        let rounds = self.rounds.iter().map(|r| Shaped { region: r.region.clone(), depths: r.depths, tip: false, steep: r.steep() });
        let bores = self.cross_bores.iter().filter_map(|b| b.seen(self.top));
        let askew = self.machinings.iter().filter(|m| m.askew).flat_map(|m| {
            let depth = if m.through { self.thickness } else { m.depth };
            m.trace.iter().map(move |r| Shaped { region: r.clone(), depths: [depth; 2], tip: false, steep: false })
        });
        slopes.chain(cones).chain(rounds).chain(self.undercuts.iter().cloned()).chain(bores).chain(askew).collect()
    }

    /// The contour to cut: the blanks' when it is told, the finished part's otherwise.
    pub fn contour(&self) -> &[Region2] {
        if self.blank.is_empty() { &self.outline } else { &self.blank }
    }
}

/// A place cleared to one depth, whatever is deeper inside it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Machining {
    pub depth: f64,
    /// Right through the solid.
    pub through: bool,
    /// Does it reach the part's edge?
    pub open: bool,
    /// What is missing in the solid: several pieces when its edge parts what one tool clears.
    pub trace: Vec<Region2>,
    /// What clears it: one for each body drawn, one alone when none tells. They may overlap.
    pub cuts: Vec<Cut>,
    /// Were some drawn farther than [`ProjectionTask::reach`], and stopped there?
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stopped: bool,
    /// Do its walls lean once the sheet is laid flat (cut straight in it, bent)? It is then to be
    /// made, or trimmed, after the bend.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub askew: bool,
}

/// One go of a machining's tool.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cut {
    /// What the tool runs over: never what the solid keeps at that depth.
    pub region: Region2,
    /// The round hole it is, a pocket otherwise.
    pub bore: Option<Bore>,
    pub source: ToolSource,
}

/// A round hole along the view.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bore {
    pub centre: DVec2,
    pub radius: f64,
    /// Does it run past the part's edge?
    pub over: bool,
}

/// Where a cut's region comes from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolSource {
    /// The part's own trace.
    Trace,
    /// The footprint of the machining body that makes it (by rank in [`ProjectionTask::tools`]).
    Body(u32),
    /// The circles its arcs lie on.
    Arcs,
    /// Its open sides moved past the edge, its walls carried on, or stopped a little over a
    /// deeper machining.
    Walls,
    /// An overflow was asked for, none could be made without biting the part: its own trace.
    Refused,
}

/// A round hole across the view, or at a slant (a dowel's in an edge), in the frame.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CrossBore {
    pub from: DVec3,
    pub axis: DVec3,
    pub radius: f64,
    pub length: f64,
}

impl CrossBore {
    /// What it covers seen flat, under a part whose top is at `top`; none along the view.
    pub fn seen(&self, top: f64) -> Option<Shaped> {
        let (from, to) = (self.from, self.from + self.axis.normalize_or_zero() * self.length);
        let side = (to - from).truncate().try_normalize()?.perp() * self.radius;
        let [a, b] = [from, to].map(DVec3::truncate);
        let region = Region2 { outer: polygon(&[a - side, b - side, b + side, a + side]), holes: vec![] };
        let deep = [top - from.z.max(to.z) - self.radius, top - from.z.min(to.z) + self.radius];
        Some(Shaped { region, depths: deep.map(|d| d.max(0.0)), tip: false, steep: false })
    }
}

/// Is a face of this mesh nearer a wall than a floor?
fn steep(mesh: &[[DVec3; 3]]) -> bool {
    let sides = mesh.iter().map(|[a, b, c]| (*b - *a).cross(*c - *a));
    let [flat, whole] = sides.fold([0.0; 2], |[flat, whole], n| [flat + n.z.abs(), whole + n.length()]);
    flat < STEEP * whole
}
