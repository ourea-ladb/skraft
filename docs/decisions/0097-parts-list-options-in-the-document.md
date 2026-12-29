# The parts list's sort and numbering are the document's

- Status: accepted (2026-12-29; built)
- Design: [Parts list](../ui/parts-list.md#numbering)
- Amends [0081](0081-parts-list-sort-strategy.md) (where the sort strategy is kept)

## Context

The rows of the parts list were lettered from A in each group, in the order of the sort strategy.
Views on the drawing's sheets are to carry marks pointing at the parts, and a parts list beside them.
Two things stood in the way:

- A view showing two materials would show two parts marked A.
- The strategy was kept in `view.json`, outside the document. Sorting the list again would have
  changed the marks of a finished drawing, without modifying the document or being undoable.

OpenCutList lets the user choose between letters and numbers, and between a sequence per group and
a single one (`part_number_with_letters`, `part_number_sequence_by_group`).

## Decision

- **OpenCutList's two options, with its defaults**: letters or numbers; by group or continuous.
  Letters by group stay the default, so existing lists do not change.
- **One mark everywhere**: the list, its print, the cutting diagrams and their exports, then the
  drawing's marks, all write the same number.
- **The sort and the numbering are kept together in the document** (`PartsOptions`), changed by an
  operation. A change of sort is a change of what is printed, so it modifies the document and
  is undone like any other. Each validation is a step of its own.
- **Duplicates are allowed.** By group, two parts can have the same mark; the continuous
  sequence is the way out, not a rule.
- **The model sorts and numbers** (`cutlist::arrange`, `keep_numbers`), as the drawing needs
  the same numbers as the list.

## Alternatives considered

- **Only the numbering in the document**, the sort left in `view.json`: sorting again would still
  change the marks of a drawing, with nothing to undo.
- **Always continuous**: no duplicates, but far from OpenCutList's sheets, where each group's diagram
  starts at A.
- **The material's color as the way to tell duplicates apart**: a reading aid only. Two thicknesses
  of one material have the same color.

## Consequences

- An undo can bring back an older sort, which 0081 wanted to avoid.
- Files of revision 10 keep their sort: a step moves it into the document.
- A document whose options were never set follows each user's defaults, so its marks can differ
  from one machine to another. Placing marks on a sheet will have to set them.
- Adding or resizing a part can still shift the marks after it. Holding them, as OpenCutList's
  saved numbers do, comes later.
