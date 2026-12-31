# A bent part lies by its axes alone

- Status: accepted (2026-12-31; built)
- Design: [Bent parts](../ui/parts-list.md#bent-parts), [Reorient](../tools/reorient.md)
- Amends [0104](0104-a-bent-part-is-listed-laid-flat.md)

## Context

A part's red, green and blue axes give its length, its width and its thickness. A bent part laid flat broke
that rule in one case: when it stands on its edge, bent about its blue axis, its developed size replaced
the longer of the two others. Its length then depended on its proportions. « Réorienter » could not swap
length and width on such a part, and it still showed the box where the list showed the sheet.

## Decision

- **The axes alone decide**, whatever the sizes. The bend runs along one of the three axes. The sheet faces
  one of the two others, and that axis is its thickness's.
- **Its length is along red when the bend is**, and the developed size otherwise.
- **An even corner faces two axes alike.** Blue is taken first, then green.
- **One rule, one owner** (`Flat::lie`): the list, the cutting diagrams, their files and « Réorienter » all
  read it.

## Alternatives considered

- **The longer side is the length**, for parts on their edge only: it reads well at first, but resizing a
  part would turn its grain, and nothing the user does to the axes could change it.
- **Asking for the length in the part's box**: a second way to say what the axes already say.

## Consequences

- A part on its edge that is deeper than it is long may see its length and its width swapped in the list.
  « Réorienter » swaps them back.
