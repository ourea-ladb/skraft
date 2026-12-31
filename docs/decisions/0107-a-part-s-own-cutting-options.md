# A part has cutting options of its own: allowances and layers

- Status: accepted (2026-12-31; built)
- Design: [Allowances](../ui/parts-list.md#allowances), [Layers](../ui/parts-list.md#layers)
- Follows [0064](0064-material-standards-and-parts-list-groups.md) and [0104](0104-a-bent-part-is-listed-laid-flat.md)

## Context

A material's allowances apply to every part cut from it. Some parts need more: a panel trimmed after it is
bent, a leg turned from an oversized blank. Other parts are drawn at their finished thickness and glued up
from several pieces: two 18 mm panels for a 36 mm top, thin plies on a mold for a bent panel. OpenCutList
has both options on the part.

## Decision

- **A part's allowances add to its material's**, along the same dimensions. Where the material takes none (a
  sheet's thickness, a profile's section), the part's has no effect and its field is not shown.
- **A part in layers counts as the pieces to cut**: as many for each part as it has layers, each as thick as
  the drawn part divided by their number, with the allowances added to each. Quantities, totals and cutting
  diagrams all count these pieces.
- **Every layer of a bent part has the length of the outermost one.** Each is trimmed after gluing.
- **What does not run through the part is not drawn on a layer**: a pocket's depth in the whole part is not a
  depth in one layer. The diagram and its files say that something is left out.
- **Both are kept with the part, never applied to the model.**

## Alternatives considered

- **Layers at the length of the middle one**, as for a single sheet: half of them would be too short.
- **Each layer at its own length**: exact, but a six-ply panel would be six rows that differ by a few
  millimeters, for pieces that are trimmed anyway.
- **The outline of a bent part drawn on its layers**: laid flat, it is shorter than the layer. A machine
  cutting along it would make the layer too short. A plain rectangle is drawn instead.
- **Machinings shared out between the layers they go through**: a pocket 25 mm deep would run through the
  first layer and end in the second. The layers would no longer be alike, and machining before gluing asks for
  an accuracy the glue-up does not give.

## Consequences

- The quantity of a part in layers is computed. The list marks it with an asterisk, and its tip gives the
  sum.
- The mass follows what is cut, as for every part, not the finished part.
- The allowances and layers set per part in OpenCutList come with a `.skp` file
  ([SketchUp import](../io/skp-import.md#parts-cutting-options)).
