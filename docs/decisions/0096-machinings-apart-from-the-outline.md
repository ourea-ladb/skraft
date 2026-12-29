# Machinings that cut the outline are written apart from it, by the tree of bodies

- Status: accepted (2026-12-29; built)
- Design: [Projection and machinings](../model/projection.md#which-bodies-are-machinings),
  [DXF and SVG files of a part](../io/flat-export.md), [Export Flat](../tools/export-flat.md)
- Amends [0094](0094-a-part-projected-its-machinings-read-on-the-final-shape.md): point 2, the outline is
  the blanks' by default; point 4, a cut runs over a deeper place by the overflow only
- Amends [0095](0095-flat-files-laid-out-line-by-line.md): point 7, the origin and the overflow are in
  the layout too; point 9, the box holds every option

## Context

A machining inside a part had its own contour, but one cutting the part's edge right through was a
notch of the outline. A CNC needs it apart: another tool, another pass, an overflow. The final shape
alone cannot tell a notch that was machined from the shape of the blank.

## Decision

1. **The outline is computed from the blanks**, within the finished part's length and width. What
   the machinings cut through at the edge is written as machinings, on the same layers as the others.
2. **The tree of bodies says which is which**: a positive body or group is a blank, the first
   negative met is a machining. Rounds, chamfers and tapers are looked through. Nothing is added to
   the file format.
3. **A machining is written as drawn**, past the edge too. A linked body is cut at the edge,
   then given the overflow asked for.
4. **« Tracé du contour »** chooses for the whole file: « Avant usinage », the default, or « Pièce finie »,
   for a laser that cuts the part in one go.
5. **With an overflow, a shallower cut runs over a deeper place by that overflow**, instead of
   covering it, as OpenCutList. This holds for bodies grouped or not.
6. **On a sheet, a cut stops at the spacing between parts**, a bore excepted.
7. **One set of options per format**, shown in the tool's bar and in the box, as OpenCutList.

## Alternatives considered

- **Every machining cut at the finished part's edge**, then given the overflow asked for: a path drawn outside
  the part on purpose (to round a corner) could not be exported.
- **Two options of the export** (which machinings are in the outline, which are cut at the edge): hard to
  understand, and one part may need both answers.
- **A setting on each negative body** (« Dans le contour », « Comme dessiné »…): it did nothing for a
  machining away from the edge, and its default depended on conditions that were not shown.
- **Only the bodies at the first level of the tree**: adding a round made a new level and hid every
  machining under it.
- **A colour for each kind of overflow**: orange and magenta dashes did not read. The part's edge is drawn in
  white and black dashes across the cut.

## Consequences

- A part modelled in one body, or imported, has no blank: its outline is the finished part's.
- A cut to keep in the outline is grouped with its blank.
- A cut drawn far past the edge is written so in a part's file, and shortened on a sheet, with a
  warning.
