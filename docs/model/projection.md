---
status: under way (built, written as DXF and SVG, drawn on the cutting diagrams; nesting does not use it yet)
code: [crates/kernel/src/projection/, crates/kernel/src/clip.rs, crates/kernel/tests/kernel/projection.rs]
---

# Projection and machinings

A solid seen flat along a direction: its outline, the regions seen at each depth, and the
machinings read on them. For the [DXF and SVG files](../io/flat-export.md) of a CNC, nesting and a CAM later. Decision
records: [0094](../decisions/0094-a-part-projected-its-machinings-read-on-the-final-shape.md),
[0096](../decisions/0096-machinings-apart-from-the-outline.md),
[0105](../decisions/0105-a-diagram-draws-all-of-a-part.md).

`Task::Project { solid, projection }` gives an `Output::Projection`; `Solid::project` is the same
at once. The task holds a **frame** (seen from its Z, laid on its X and Y: a standard view's or a
picked face's alike), the **overflow** asked for, the part's **machining bodies**, if any, which of them are
**limited** to the part (linked ones), its **blank** when the contour is to be the blanks', and how
far a cut may **reach** past the part. It also says whether the solid is a sheet to be
[laid flat](#bent-sheets). A
solid that cannot be projected fails its own output, not the job.

## What is read

- **The final shape alone**: SolidCore's faces across the view (`parallel_faces`), as exact
  regions of lines, arcs, conics and splines (`Region2`), each with its level.
- **What a higher face hides is cut off it.** Polygons tell which faces are really under another
  (`clip`, facets within a micrometre of the arcs), and the higher of two is read at the centroid
  of what they share, a solid's faces never crossing; only those are cut, by SolidCore's exact
  boolean, or by the polygons themselves (a nanometre's grid) when every border is straight.
- **What the projection does not tell** is said (`Missed`): the faces it could not
  project (see [Curved faces](#curved-faces)); the area hidden (an undercut). With neither, nor a
  cross bore, the outline × the thickness less what both sides clear is the solid's
  volume.
- **The depths run from the solid's highest point**, a slope's or a curved face's edge as well as a
  flat face.
- **Cross bores**: the whole round holes not along the view (a dowel's in an edge), in the frame.
- **Undercuts** (`undercuts`): where a higher face hides one turned to the view, such as the floor of a
  groove in an edge, with its depth. A hidden wall is not one: a dovetail groove hides its walls from the
  other side, where nothing is to be made.

A solid with no face to project turned to the view is refused.

## Slanted faces

A slanted planar face is seen as a **slope** (`Slope`): its region, and its depth at each point (a
depth at the frame's origin, and what it gains along X and Y). Exact: the face is read in its own
plane and laid on the view's, an affine map, by its control points; an arc becomes conics, and a
conic that comes out round an arc again (a bore along the view through a slope, whose floor shares
the circle). A face of straight edges is laid by its corners, read from the record: a faceted
shape has thousands, each in its own plane.

A slope is no machining, having no depth of its own. Wholly deeper than a pocket's floor, it is in
the place that pocket clears; else the pocket's tool must spare it.

## Curved faces

A curved face **turned one way all over** covers, seen flat, exactly what its edges go round: its
region needs its edges alone. Its display mesh tells which way it is turned, and that it is not
folded over itself. Where facets are turned both ways, the surface's own normals under them decide:
a round tangent to a wall on a curved edge has facets folded along it that the surface has not.

- **One turned both ways is first cut where it turns** (`split_faces`): a cylinder not along the
  view, by the plane through its axis; a ball, a ring lying flat, by the plane of its middle. A
  half-rounded edge, a dowel lying down are then seen to their silhouette. The other surfaces (a
  cone or a ring askew, a free one) turn along no plane: those turned both ways are **missed**.
- **Its edges**: a line, a line; a circle about the view, an arc; one seen at a slant, conics; a
  curve traced by a boolean, by where it runs: on a bore's wall, the bore's circle; about the
  face's axis, a circle; in a plane along the view (the part's edge), a line. A free curve is
  projected by SolidCore, a segment for each of its spans as on a flat face, for the two faces'
  borders to pair; or, when it cannot (a rational one), by cubics through 33 of its points, of its
  tangents.
- **A surface held as a spline**, as many STEP files hold them, is the one SolidCore proves it is
  (`analytic_label`).

A **round** (`Round`) is any such face but a cone along the view: its region, its shallowest and
its deepest, those two by its mesh, so near. It is no machining, but **a bowl**, its rim its
highest all round, is the floor of the bore it ends (a ball-nosed cutter's).

**Why** not the silhouette by the mesh: its chords would stand in the outline, and their borders
would pair with no neighbour's.

**Cost**: a cut takes 2 to 900 ms, by the plane; a mechanical part of 200 to 300 faces with dozens
of rounds, 1 to 6 s a side.

## Cones

A face on a cone along the view is turned one way all over. It is a countersink, a chamfered
rim, a drill's tip, or standing, a pin's end (`Cone`: its region, its centre, the radii it runs
between, its depth by the radius).

Its depths are exact. Like a slope, it is **no machining**: a countersunk hole is a bore of its
own radius, the countersink told beside. But **a drill's tip**, a cone down to its apex, is the
floor of its bore, whose depth is where the tip starts.

## Side by side

The regions seen lie side by side: a wall between two is one border, run once each way. `Tiling`
cuts the borders at each other's corners, pairs the pieces lying on one another, and gives what
any set of regions covers as the pieces without a twin inside the set, chained: exact, and
**without a boolean**. A piece with no twin at all is the part's edge: a machining with one is
**open**. The holes are tiles too, less the pieces standing in them. One **runs through** only if no
face turned away lies under it: else something not projected is in it (a dish, a slanted bore),
and it is covered.

**Why**: a boolean of planar regions builds two B-reps; one against a board drilled 60 times
takes 80 ms, two discs 5. The board of the decision's trial took 2.4 s a side with them, 23 ms so;
on 1 234 parts of real files, a side takes 0.2 ms (median), 36 ms at the 99th percentile,
one file of mechanical parts apart (120 ms, median).

## Machinings

A **machining** is a place cleared to one depth, whatever is deeper inside it: a counterbore and
the hole at its bottom are two. A place with no floor of its own at a depth is a deeper
machining's. It is made of:

- **Bores**: round holes along the view, each running past the edge or not. One when its walls
  lie on one circle whose disc, cut by the outline, covers exactly the place; several, or one
  beside a pocket, when each was drawn as a body of its own.
- **Pocket**: any other, overlapping bores in one shape among them.

### Which bodies are machinings

**A positive body or group is a blank; the first negative met from the part is a machining.**
(`machinings` and `blank`, `export_flat.rs`.)

- A negative body standing alone in the part is a machining. Negatives grouped are one.
- A positive group is a blank as it is, the negatives inside it included: grouping a blank with a
  cut is how to keep that cut in the contour.
- **A round, a chamfer or a taper is looked through**: it is a node over the bodies it was put on,
  and putting one on must not turn the machinings under it into the blank's.

**Why** a rule on the tree and no setting on each body: a setting was tried, and
what it did depended on conditions nobody could guess (a machining not at the edge has nothing to
choose). Grouping says it, and is seen in the navigator.

### The blanks' contour

With a blank in the task, the projection has a second outline (`Projection::blank`, `contour()`): the
blanks', within the finished part's own length and width. What the machinings cut right through at
the edge is then no notch of the outline but a place of its own, open and through, with its cuts
(`blank.rs`, `cut_away`).

- **Within the part's box**: a blank longer than the part, cut to length by a machining, is not the
  contour: the part's length is.
- **What no machining takes away stays the contour's**: a corner rounded, an intersection.
- A blank that cannot be read gives the finished part's outline, and says so (`Missed::blank`).

### Its cuts

Beside its **trace** (what is missing in the part), a machining has its **cuts**, what its tool
runs over: **one for each body drawn**, one alone when no body tells. Each says where it comes from
(`ToolSource`).

**By the bodies**: those reaching from the top to its floor (or past), when their footprints, cut by
the outline, cover exactly the place. A body moved since, or cutting only a part of it, does not.
Those going deeper count in the comparison but are cuts of the deeper machining only. Each cut is:

1. its body's footprint (`Body`), its overflow the one drawn;
2. when it is drawn flush with the edge, the same with its sides along the edge moved out by the
   overflow asked for (`Walls`, below): the other bodies of the place stay as drawn;
3. for a **limited** body that runs past the edge, its footprint cut at the edge, then the same. **Why**: a
   linked body is another part (a shelf making its groove): its length says nothing of the tool's
   path. A bore stays whole.

A body is drawn flush or past against the blanks' real edge, not the contour's: one flush with a
blank longer than the part has no overflow drawn.

**Else by the shape**, the first of these that holds:

1. for a closed one, its own trace (`Trace`);
2. the whole discs of the circles its walls lie on, joined in one contour of exact arcs (`Arcs`);
3. for an overflow asked for, its trace with its open sides moved out by it (`Walls`).

Sides are moved out with the walls carried on along their line or circle
(`profile::offset_sides`); open all round, the whole outline is moved out, what stands in the
middle spared. Kept only if it runs over nothing more of the part: else the cut stays unmoved,
`Refused`.

**Over a deeper place, a cut runs by the overflow only** (`spare_deeper`), whether that place is through or
not, drawn in the same body or apart: the deeper machining clears its own from the top. The cut, by
the bodies or by the shape, loses what the deeper cuts cover, then its sides against them move over
them by the overflow, mitred at the corners (`run_over`); it may come out as a ring, or in several pieces.
A deeper cut lying within it is a hole made in the tiling, without a boolean: a pocket drilled sixty
times takes 0.25 s, against ten with one for each hole.
Without an overflow it stays whole, as OpenCutList does. A bore is never cut so: a counterbore stays a
circle.

**A cut may be stopped** at a distance past the part (`ProjectionTask::reach`, `stop`): on a sheet, where the next
part may lie. Bores excepted.

**Why** a contour a body: three overlapping bores (a Cabineo) are drilled one by one or milled in
one go, and only the one drawing knows which. Drawn as three bodies they are three circles; as one
body or grouped into a composition, or in a shape that lost its bodies (a STEP file, a part
flattened), one contour. Finding the circles again in one shape would leave no way to ask for the
other.

**Why** the bodies are compared with the final shape rather than trusted: the shape is what the
part is; a body may be shared, moved, or cut by another.

## What is not cut straight down

`Projection::shaped` lists every place that a tool going straight down does not clear to one depth, each
with its region and its shallowest and deepest points: slopes, cones, rounds, undercuts, cross bores, and
the machinings whose walls lean (`Machining::askew`). The files and the cutting diagrams both read this
list, so that neither leaves out something the other shows. A drill's tip is marked (`tip`), since its
bore is told already, and so is a face steeper than a floor (`steep`).

`Projection::machined_here` says whether something is to be made from the side seen. What runs through and
what is made from the edges do not count.

## Bent sheets

With `ProjectionTask::laid_flat`, a [bent sheet](../ui/parts-list.md#bent-parts) is seen as it was before
it was bent (`unbent.rs`). Its faces are laid flat, and everything above then reads them as those of a flat
part.

- **Its section** (`Mesh::section`) says where each point goes: how far along the middle of the
  thickness, how far along the bend, how deep under the outer side. The display mesh is read at a chord
  of 0.025 mm, and each point lands in one place, whichever face it belongs to.
  An end that goes past both skins (a tongue, an edge cut in two planes) is laid flat up to one
  thickness farther, and counts in the length listed.
- **A hole drilled square to the sheet**, within 2.5°, is its exact circle. Its flat bottom takes the
  depth of its middle.
- **A floor** is a face whose depth varies by half a millimeter at most. One that varies more is a round:
  the floor of a groove cut straight across the bend, for instance.
- **A wall leans** when its two edges are more than half a millimeter apart once laid flat. A window cut
  straight through a bent panel has such walls. A machining is askew when they make up a tenth of its
  border, and `borders` tells which stretches of the outline lean.
- **What the part fills anywhere in its thickness is kept.** A window with leaning walls comes out at its
  narrowest: there is some wood to trim after bending, and none missing.
- **The holes in its edges** are laid flat by their two ends. One that cannot be placed is missed.
- **An undercut** is told from 1 mm wide: a hole's bottom comes out some tenths wider than its mouth.
- **The machining bodies and the blanks are left out.** They are bent too, and their footprints say
  nothing of the sheet. The overflows are therefore read on the shape, and what is cut at the edge is a
  notch of the outline.
- **The side seen** is the one turned toward the axis of its thickness (`Flat::lie`,
  [Bent parts](../ui/parts-list.md#bent-parts)), or the other one from behind.

**Cost**: about 0.6 s for a panel with six machinings.

## Limits

- A bore leaving no wall is known by its body only; one through the edge is a notch of the
  outline, unless the blank is given and its body is a machining.
- Around a face missed, the outline and the machinings may be wrong: a hole through may be seen as
  wide as its rims (`Missed::faces` tells).
- A free curve shared by a slope and the floor under it (an oval pocket's in a slope) may be split
  differently on each: they are then not joined.
- A faceted shape's circles are polygons: its bores are pockets.
