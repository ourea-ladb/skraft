# A bent part is listed laid flat

- Status: accepted (2026-12-30; built; amended 2026-12-31 by [0106](0106-a-bent-part-lies-by-its-axes-alone.md))
- Design: [Bent parts](../ui/parts-list.md#bent-parts)
- Follows [0102](0102-materials-have-a-core.md) (a bent sheet is read from its shape)

## Context

The parts list gave a bent panel the dimensions of its box: 435 × 81 × 500 for a panel 19 mm thick. It
fell in a group of its own, 81 or 500 mm thick and off standard, and could not be placed on a cutting diagram.

## Decision

- **A part bent in a sheet is listed with the dimensions of that sheet laid flat**, and a mark says so.
- **It is made of one sheet, whose middle keeps its length.** That is the default, and for now the only way.
- **Being bent is read from the shape**, never stored.
- **Only sheets are laid flat.** Solid wood keeps its box.
- **What cannot be laid flat keeps its box**, and the mark's tip says so.

## Alternatives considered

- **The box, with the developed length beside it**: the group, the totals and the diagram would still
  use the wrong dimensions.
- **Asking how each part is made** (one sheet, kerfed at the back, laminated on a mold): the length
  differs from one to the other, by about 15 mm for a quarter turn in 19 mm. It would be a choice stored in
  the part. It can come later without changing the default.
- **The exact surfaces of the record instead of the mesh**: one case per kind of surface, for a gain
  below what the list shows.

## Consequences

- A cutting diagram and its files need the part laid flat with its cutouts: [0105](0105-a-diagram-draws-all-of-a-part.md).
- A narrow, thick bent strip is read as a flat sheet, as for the core.
