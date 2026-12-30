# Drawing: a part's machinings dimensioned

- Status: accepted (2026-12-30; built)
- Design: [Drawing](../ui/drawing.md#machining-dimensions), [Parts list](../ui/parts-list.md#laying-out)
- Amends [0101](0101-drawing-sheets-laid-out-ready-to-use.md) (what « Mettre en plan » dimensions)

## Context

A part's sheet gave its length, width and thickness. To drill it, the workshop also needs to know where
the holes, grooves and notches are, their diameter and their depth. A panel with two rows of shelf pins has
dozens of them.

## Decision

- **Running dimensions from one corner**, across and up, rather than a chain from hole to hole: errors do
  not add up when marking out, and the values are the ones a machine's stop or a CNC takes.
- **Holes at an equal step are one series**, « 7 × 32 = 224 », instead of eight values.
- **One note for each sort of machining**, with its count: « 16 × Ø5 prof. 12 ».
- **What is dimensioned is read from the final solid**, whatever made it, so an imported part is
  dimensioned like one drawn here.
- **The result is ordinary**: the runs and notes « Mettre en plan » makes are the ones « Cotes cumulées » and
  « Annotation » make by hand. They can be moved, edited and deleted one by one.
- **A note follows the model until someone writes over it.**
- **What is not recognized is left out**, never approximated.

## Alternatives considered

- **A chain of dimensions**: each value is short, but the workshop has to add them up, and tolerances add up too.
- **A hole table** with letters: suited to dozens of different holes, but it takes room and makes the reader go
  back and forth. It may come later as an element of its own.
- **An arrow and a note on a notch**, as on a groove: a notch is part of the outline, so dimensioning its sides
  already says everything.
- **The machinings of the flat export**: they depend on how the part's bodies were made, and an imported part has none.
- **Signed values** when a run goes down or left: the sign says nothing as long as all the points are on one side.

## Consequences

- Only rectangular notches are read, and only on the sheet of a single part.
- A hole added later changes its note's count but does not join the run.
