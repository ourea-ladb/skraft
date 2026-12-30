# A diagram draws all of a part, and tells what is not cut flat

- Status: accepted (2026-12-30; built)
- Design: [Bent sheets](../model/projection.md#bent-sheets), [The parts' shapes](../ui/parts-list.md#the-parts-shapes)
- Follows [0104](0104-a-bent-part-is-listed-laid-flat.md) and [0095](0095-flat-files-laid-out-line-by-line.md)

## Context

A bent part was a plain rectangle on the cutting diagrams and in their DXF and SVG files. Laid flat with
its cutouts, it showed some machinings and not others: a drilled hole was there, a groove cut straight
across the bend was not, because its depth varies. Flat parts had the same gap with slopes, and with the
grooves and bores in their edges. A drawing with some of the machinings looks as if it had them all.

## Decision

- **A bent part is laid flat with everything cut in it**, by the same code as a flat part.
- **Every machining is drawn, in one of two ways.** What can be cut in the flat sheet is drawn plainly.
  What cannot is hatched and dashed: no single depth, hidden, in an edge, or to be made or trimmed after
  bending.
- **In the files, what is hatched goes to the `RELIEF` layer**, away from the layers a machine cuts.
- **What the drawing cannot show is said**: a mark for a shape partly unread, a line in the tip and on
  paper for machinings on the other side.
- **The rule is the same for flat parts.**

## Alternatives considered

- **Only what can be cut flat**: the drawing is then exact for the machine, but nobody can tell what is
  missing.
- **The rectangle alone for bent parts**: honest, but it loses the holes drilled before bending.
- **A window cut straight through a bent part written as a cutout**: a machine would cut it flat, and its
  walls would be wrong once the sheet is bent.
- **A layer of its own for what is made after bending**: `RELIEF` already means "to look at, not to
  machine".

## Consequences

- The grooves and bores in the edges now appear in the files of flat parts too, on `RELIEF`.
- The tolerances (half a millimeter for a floor or a wall, 2.5° for a drilled hole) decide which way a
  machining is drawn.
- Each part of a diagram is projected from both sides.
