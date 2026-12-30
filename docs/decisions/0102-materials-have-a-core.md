# Materials have a core, shown where they are cut

- Status: accepted (2026-12-30; built)
- Design: [Cores](../render/look.md#cores), [The material box](../ui/catalog.md#the-material-box)
- Follows [0041](0041-textures-and-materials-files.md)

## Context

A material had one look, laid on every face. A melamine board showed its decor on its edges and
in its grooves, and an oak rail showed its long grain on its ends. The model looked wrong, and an
edge without its banding could not be told from a banded one.

## Decision

- **A material may have a second look, its core**: a colour or an image, for sheets and solid
  wood only. None by default.
- **Where it shows follows from the type and the shape**: on a sheet, everywhere but on its two
  outer planes, or on its two skins when it is bent; on solid wood, on the faces that cut the
  grain.
- **The image keeps its real size and repeats.**
- **Ready cores come with the app**: chipboard, MDF, plywood, growth rings.
- **The growth rings take the color of the wood**, slightly darker, computed when drawn. One
  image serves every wood.
- **A core says whether its image is alike in every direction.** If it is, it also covers the
  bottoms of pockets. If not, they show its mean color.

## Alternatives considered

- **An image stretched over the thickness**: chips would change size with the board.
- **A material painted on the cut faces**: it already exists as a covering, but it has to be laid
  again on each new cut, and it would count as a covering in the parts list.
- **One end grain image per wood**: a light and a dark one were tried. Neither matched the
  user's own texture.
- **The tinted image stored in the document**: it would have to be made again at each change of
  the faces, and each wood would add an image to the file.
- **A part marked as bent in the document**: the mark would have to be set by hand and could
  disagree with the shape. The shape tells, on older files too.
- **The name of the ready core stored in the material**: a name could disagree with the image.

## Consequences

- An older version opens a file with cores without showing them, and loses them when it saves.
- Section caps keep the color of the faces.
- A bent plywood shows the mean color of its core, not its layers. A narrow, thick bent strip is
  read as a flat sheet.
- A plywood's image has a fixed number of layers per millimeter: its real size is adjusted by
  hand to match the layers of a given board.
