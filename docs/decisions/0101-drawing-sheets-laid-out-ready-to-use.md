# Drawing: sheets laid out ready to use

- Status: accepted (2026-12-30; built; amended 2026-12-30 by
  [0102](0102-drawing-a-part-s-machinings-dimensioned.md))
- Design: [Parts list](../ui/parts-list.md#laying-out), [Drawing](../ui/drawing.md#overall-dimensions)
- Amends [0098](0098-drawing-a-view-adjusted-on-the-sheet.md) (which views can have projections) and
  [0099](0099-drawing-the-parts-of-a-view-on-its-sheet.md) (what « Mettre en plan » makes)

## Context

« Mettre en plan » made one isometric view with its marks and its parts list. For a single part, the
workshop needs something else: straight views with dimensions. Making them by hand for ten parts means
repeating the same dozen clicks ten times. The box also said nothing about the sheet itself: its
presentation, its paper, its title.

## Decision

- **The box asks what goes on the sheet, and what the sheet is.** What it proposes depends on what is
  laid out: an isometric view for several parts, three views and an isometric one for a single part.
- **One sheet per part**, on request: each part made gets a sheet with its name, its views, its
  dimensions and its row of the parts list. The quantity is the whole model's, because the sheet is what
  the workshop makes the part from. All the sheets are one step to undo.
- **Every part is seen from above in its own axes.** The sheets of a project must read alike.
- **What is made is ordinary**: views, projected views, dimensions, a text. Nothing on the sheet
  remembers the box.
- **Overall dimensions are true dimensions**, anchored to vertices or circular edges. A dimension that
  cannot be anchored to the farthest point is left out, never approximated.
- **Views can be projected only from a straight view**: front, back, left, right, top or bottom. A view
  that others are projected from stays straight.
- **Marks and parts lists keep groups of the parts list**, as views do, instead of a single material.

## Alternatives considered

- **The machined side in front**: useful for one part, but some parts would then be seen from above and
  others from below, and two sheets side by side could not be compared.
- **Projections from an isometric view**: the result is a view from a direction nobody would choose.
- **Overall dimensions as a property of the view**: they could be neither moved nor deleted one by one.
- **Page templates that lay out the views**: more general, but a rule that places things well has to
  exist first.

## Consequences

- The title, the marks and the table keep their size in millimeters whatever the paper, so they look small
  on an A0.
- The arrangement ignores what a title block covers.
- A part added later does not get a sheet by itself.
- Later: the dimensions of what is machined (holes, grooves), and page templates.
