# Drawing: the parts of a view on its sheet

- Status: accepted (2026-12-29; built; a view of several groups, within modules, since [0100](0100-drawing-what-a-view-shows-two-filters.md); what « Mettre en plan » makes, since [0101](0101-drawing-sheets-laid-out-ready-to-use.md))
- Design: [Drawing](../ui/drawing.md#the-parts-of-a-view), [Parts list](../ui/parts-list.md#laying-out)
- Follows [0097](0097-parts-list-options-in-the-document.md)

## Context

OpenCutList's « Layout » opens from the cut list. It shows the parts in 3D, exploded or not, with pins
carrying their numbers, and prints them. Skraft already has sheets, views and a numbered parts
list. What was missing is what ties them: marks on a view, its parts list beside it, an exploded
view, and a way to get there from the parts list.

## Decision

- **No separate layout.** « Mettre en plan… » in the parts list makes an ordinary sheet: an isometric
  view, its marks, its parts list. Everything on it is then changed as on any sheet.
- **Marks and parts lists are elements that hang on a view**, as dimensions do. They follow what
  the view shows, and can be added to any view.
- **The numbers are the parts list's**, for the whole model. A view of three parts does not number
  them again from A.
- **A group of the parts list is a live rule** (`Subject::Groups`): a part added to the group appears
  on the sheet. **Checked parts are a fixed list**, since the check boxes last for the session only.
- **The explode belongs to the view**, along each axis, with OpenCutList's rule.
- **A dimension between parts moved apart is refused**, and an existing one is hidden while the view
  is exploded.

## Alternatives considered

- **A layout of its own**, as in OpenCutList: a second place for sheets, without dimensions, title
  block or several views.
- **One object holding the view, its marks and its list**: simpler to move, but the list could not
  stand on its own, and a view could not have two. Outlining what is tied shows that they go together.
- **Numbers of the view's own**: two sheets of one project would call one part by two numbers.
- **The explode in the « Mettre en plan » box**: without a live preview its value means nothing. It
  is set on the sheet.

## Consequences

- Adding or resizing a part may still shift the numbers after it, on the sheets as in the list.
- Files with marks, a parts list, an exploded view or a view of a group do not open in an older
  version.
- Later: moving a part of an exploded view by hand, and showing the parts left out as ghosts.
