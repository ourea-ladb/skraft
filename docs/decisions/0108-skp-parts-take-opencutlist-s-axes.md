# Parts of a SketchUp file take the axes OpenCutList reads them along

- Status: accepted (2026-12-31; built)
- Design: [SketchUp import](../io/skp-import.md#axes)
- Amends [0054](0054-changing-a-components-axes.md), for `.skp` files only

## Context

Here a part's red, green and blue axes are its length, its width and its thickness. OpenCutList reads a
part by its sizes unless its axes are locked, so its users rarely care how a component's axes lie. In a
workbench drawn that way, 17 parts out of 21 came in with their length or thickness under another
name than in OpenCutList's list. The layers set in OpenCutList had no meaning on a part whose thickness was
not along blue.

0054 left every import in the file's axes. Orienting imports had been built and dropped: it went by the
largest faces, which gives oblique axes, and each part cost a transform by the kernel.

## Decision

- **A part takes the axes OpenCutList would read it along**: by the sizes of its box, always a quarter turn.
- **OpenCutList's lock is respected**: a part locked keeps the file's axes.
- **Every part of the file follows the rule.** OpenCutList lists by its sizes a component it has no data on.
  It does not list a group, but a group is a part here, and one rule for all is easier to foresee.
- **The kernel builds the solid in these axes.** The import takes no longer.

## Alternatives considered

- **Keeping the axes and moving the allowances only** (built first): the two lists still named the
  dimensions differently, and layers were lost on some parts, with a warning.
- **Largest faces and longest edges**, as the drawing tools do: oblique axes on a slanted part, and not what
  OpenCutList lists.
- **An option at import**: one more question, when « Réorienter » and the lock already answer it.

## Consequences

- A component's axes may differ from those in SketchUp.
- A texture's grain follows the part's length, which may now run another way.
- A part exported from Skraft to `.skp` and imported again is read by its sizes too: one whose length was
  deliberately along a shorter side comes back turned.
- A STEP file still comes in its own axes.
