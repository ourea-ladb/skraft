<!-- src: eb2c4ff88356 -->
# The command palette

<!-- src: 876052e3ca94 -->
Use the “Command Palette” to find any Skraft command by name: a tool, a view, a panel or a command
that has no button in the ribbon. If you cannot remember where a command is, just type its name.

<!-- src: 8a5a1fdf8932 -->
## Opening it

<!-- src: 4ab855152838 -->
- Press ⌘K on a Mac, or Ctrl+K on other systems.
- Or click the “Command” field at the top right, in the title bar.

<!-- src: fe172f613546 -->
![The open palette, with commands grouped by menu and their shortcuts on the right](../images/en/palette-01-open.png)

<!-- src: 280226d3fd7c -->
The palette lists commands by menu: “File”, “Edit”, “View”, “Tools” and “Solids”. The title of the
current menu stays at the top while you scroll. If a command has a keyboard shortcut, it appears on
the right. Pause on a command to see a tooltip that explains what the tool or setting does. The
palette lists the commands of the current workspace.

<!-- src: 03ba6993b1e2 -->
If a command is grayed out, you cannot use it at that moment. The line under its name tells you why.
“Cut”, for example, needs a selection.

<!-- src: dec25e44625d -->
## Searching

<!-- src: 3cb43c3cdbd6 -->
Type a few letters of the command's name. The list is reduced to the commands whose name contains
every word you type, in any order. Accents and capitals are ignored. For example, `panel` finds
“Entity Info Panel”, “Navigator Panel” and the other panels.

<!-- src: 5919c04b0022 -->
Click the cross at the end of the field to clear what you typed and show the whole list again.

<!-- src: 332e7db503b9 -->
![A search for "panel" lists the commands that show or hide the panels](../images/en/palette-02-search.png)

<!-- src: 1f711f468b64 -->
Matching commands that you cannot use come last, under “Not available right now”.

<!-- src: 692f2f09c4df -->
![A search for "all": “Select All” is available, but “Show All” is not, because nothing is hidden](../images/en/palette-03-unavailable.png)

<!-- src: 3eea49f3491d -->
You can also type a shortcut to find its command: `e`, `⇧⌘Z` or `shift+cmd+z`. Type the keys in any
order, by name or by symbol. Commands with that shortcut come first, under “Shortcut”, followed by
commands whose name contains what you typed.

<!-- src: 6ba32debb587 -->
The workspaces are also listed, under “View”. Choose “Modeling”, “Parts list” or “Drawing” to switch
the current document to that workspace, as you can with the menu on the left of the ribbon.

<!-- src: fdde4d8b0cfb -->
## Running a command

<!-- src: 55c51d6b35e6 -->
- Use ↑ and ↓ to choose a row, skipping the commands that are grayed out, then press Enter to run
  the command. The first row is already chosen, so pressing Enter right away runs the best match.
- Or click the row.
- To close the palette without running anything, press Esc, click outside the palette or press ⌘K
  (Ctrl+K) again.

<!-- src: 99a6c2a8418f -->
## Shortcuts

<!-- src: 1a77cd2a73a1 -->
To change the shortcut of a command, open the “Shortcuts” tab of the
[“Preferences”](preferences.md#shortcuts), click the command and type the new shortcut. You can
search this tab by name or by shortcut, as in the palette. Workspaces have no shortcut by default,
but you can give them one. It then appears to the right of the workspace's name in the menu on the
left of the ribbon.
