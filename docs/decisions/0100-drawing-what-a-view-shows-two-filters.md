# Drawing: what a view shows, two filters

- Status: accepted (2026-12-30; built)
- Design: [Drawing](../ui/drawing.md#choosing-what-a-view-shows)
- Amends [0051](0051-drawing-views-chosen-and-framed-on-the-sheet.md) (the dialog's one list) and
  [0099](0099-drawing-the-parts-of-a-view-on-its-sheet.md) (`Subject::Group`)

## Context

The dialog had one list: the parts list's groups, then the model's tree. The two were ticked
differently: only one group at a time, and choosing it ticked its parts all over the tree. A group
could not be opened to take one of its parts, and « the 18 mm parts of the left cabinet » could not be
asked for, except by ticking them one by one, which gave a fixed list.

## Decision

- **Two lists side by side, each a filter**: where in the model (its tree), and which groups of the
  parts list. The view shows what passes both. Nothing ticked in a list filters nothing.
- **Both stay rules** (`Subject::Groups`): a part added to a ticked module or group joins the view.
  Parts ticked one by one are a fixed list.
- **A group opens to its parts**, and several groups can be ticked.
- **Unticking a part of a ticked module** leaves the others ticked. The module itself is then no longer
  ticked, so what is added to it later stays out.
- **The dialog says what it will show**: each line counts the parts that the other list lets through,
  and a sentence gives the result and says whether it follows the model. A choice that leaves nothing cannot
  be placed.
- **One occurrence alone** can be seen in its own axes, as before, or as it is placed. The choice was
  hidden: ticking a second part turned the first one.
- **The groups are the parts list's**, from the same computation (`cutlist::groups`). A generic
  material has no standard dimension, so it makes one group, here as in the parts list.

## Alternatives considered

- **Two tabs over one selection**: a group and a module could be added together, but any change by
  hand turns the group into a fixed list, and crossing them means unticking the rest by hand.
- **Groups of generic materials split by thickness**: a turned part or a block would make groups that
  mean nothing. Giving the material its type is the answer.

## Consequences

- « All the 18 mm parts, plus the whole drawer » takes two views, or ticks one by one.
- Files are converted when opened ([revision 12](../io/file-format.md#revisions)); a file saved since does not open
  in an older version.
- A part ticked by itself, then grouped into a module, is no longer found by the view: it is
  kept by its place in the tree.
