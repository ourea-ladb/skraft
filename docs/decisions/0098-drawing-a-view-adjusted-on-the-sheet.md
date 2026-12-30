# Drawing: a view adjusted where it is on the sheet

- Status: accepted (2026-12-29; built; a view others are projected from stays straight since [0101](0101-drawing-sheets-laid-out-ready-to-use.md); [amended](#amendment) the same day)
- Design: [Drawing](../ui/drawing.md#adjusting-a-view)
- Amends [0051](0051-drawing-views-chosen-and-framed-on-the-sheet.md) (the framing screen, the focal
  length) and [0052](0052-drawing-a-view-frames-what-it-shows.md) (the frame that never moves, the
  standard scales)

## Context

« Cadrer la vue » opened another screen, in another style, with its own Validate and Cancel. Turning
a view a little meant leaving the sheet, its marks and its neighbors, and coming back to see the
result. OpenCutList's layout turns and zooms the drawing directly on its page.

In parallel, the scale settled on the nearest standard one when the wheel stopped, so a view could
not be given the size the sheet called for.

## Decision

- **A double click activates the view in place.** The gestures over its frame are the 3D view's; the
  rest of the sheet stays in sight. There is no separate screen.
- **The view keeps its style during the gesture**, its marks and dimensions following. A model too
  large for its lines to be computed at each frame shows a close stand-in until the gesture ends.
- **Each gesture is one step to undo**, and there is nothing to validate.
- **An automatic frame follows its subject** while the view is turned, zoomed or exploded, its middle
  staying in place on the sheet. Cropping it or sliding its content makes it a fixed window.
- **The scale runs freely**, rounded to three significant digits so that the scale written is exact. Any
  scale can be typed, and the standard ones are listed.
- **A perspective has the 3D view's opening.** The focal length is no longer a setting.

## Alternatives considered

- **Keeping the separate screen**, only faster to open: the context is still lost.
- **A fixed frame at all times**, as 0052 had it: a view turned was cut by its frame, and « Ajuster le
  cadre » was needed after almost every gesture. 0052 rejected the following frame because the same
  gesture acted differently before and after the first slide. The entity info now says which of the
  two the frame is.
- **Zooming an automatic frame at the pointer**: the view would drift on the sheet.
- **Snapping the wheel to the standard scales**: this is what kept a view from the size wanted.
- **The focal length in the entity info**: the 3D view has no such setting, and the two would differ.

## Consequences

- 0051 found orbiting inside the frame cramped on a small view. The board can be zoomed in first, as
  the wheel outside the view stays the board's.
- A sheet may carry a scale such as 1:7.32. It is exact, but a scale to be measured with a ruler has to
  be chosen from the list or typed.
- Views already in perspective keep the opening they were made with.

## Amendment

2026-12-30, after trying it: the double click was hard to guess, and only the bar showed that the mouse now
turned the view.

- **The bar appears as soon as a view is selected.** Most changes are one click away, without entering a
  mode. « Orienter », first in the bar, enters it; the double click is its shortcut.
- **The mode shows on the sheet itself**: a veil over what the gestures do not change, « Orienter » lit, an
  orbit cursor.
- **The margin belongs to the automatic frame**, and a view's border is drawn on the frame. A border with a
  margin of its own stood outside the frame, which could already be made larger by hand.
