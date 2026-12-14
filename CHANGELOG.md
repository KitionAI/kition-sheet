# Changelog

## Unreleased

- By default, comments belong to the workbook. Hosts can opt into their own cell discussions,
  including in reading view. These discussions stay with the host and do not travel with
  the workbook. The editor can reveal a cell on another worksheet.
- In host discussion mode, existing workbook comments remain readable. Adding a cell note
  (`comment.addNote`) and changing its visibility (`comment.showNote`) are disabled even
  in editable workbooks.
- `kit.json` adds `extras.protectFileComments` to make workbook comments read-only for the
  session. The editor state now includes `/sheetId` so an address can be checked against
  the worksheet identity when another sheet takes its name.

- The manifest declares KHP 202612. The document format is unchanged.

## 0.2.2

- The editor uses Kition SDK 0.2.2. Agents use the same commands and data types in the editor and in headless sessions.

- One way per thing (agents): `range.setValues` writes a rich text (`{runs}`) and an array formula
  (`{formula, array}`) as `cell.get` reads them, and `cell.set` is the editor's; a picture is
  `drawing.insert {kind: "picture", picture: {path}}` and CSV `data.fromTextCsv {path}`, files in
  the workspace; `chart.insert` keeps only the chart types `drawing.insert` does not make.
- A chart is stored as one layer: its axes (`axes`, each with its title and gridlines), `labels`
  and `grouping` (stacked and percent-stacked are a grouping, not a type).
- A cell's format is stored, read and taken in the shared words: its fill is the shared fill
  (`{"color"}`, `{"none": true}`, `{"pattern": {"preset", "fg", "bg"}}`, with `percent12` and
  `percent6`), raised and lowered text the font's `baseline` (0.3, -0.25), the theme font
  `themeFont`, the indent `indentLevel`. A rich text's marks are the shared run marks, its
  underline one word (with `singleAccounting`, `doubleAccounting`). Colours are stored as the
  shared colour only: a file's legacy palette index or a tint finer than a thousandth is written
  back as the colour it is, so a tint's last digits may differ.
- A column is stored and read by its whole word: a sheet's `columns` list of `Column` objects,
  tool id `column:<key>`, and a cell position `{row, column}`.

## 0.2.0

- Version 0.2.0: Kition's vocabulary unification is an incompatible change, so every Kition
  package moves from 0.1.x to 0.2.0 together. Protocol and format versions stay 1.
- Scripts are for agents only: the editor has no Automate tab, and no menu, palette row or
  View › Macros shows them.
- A picture pasted with no text (image bytes, a web page's image with a `data:` source, an image
  on the system clipboard) or an image file dropped on the grid goes in at the selected cell, its
  bytes in the host's asset store.
- The Draw tab's pens and eraser are put down by Select, by clicking the tool again, by Escape and
  by Lasso Select, in Classic and in Menus; a pen's click that does not move leaves no dot.
- The host keeps each person's view of a workbook (the sheet shown, the active cell, the scroll
  position and zoom); reopened, the workbook comes back there before the file's own view.
- Comments are the document's comment threads (`CommentThread`, `Comment`), anchored to their cells.
  An `.xlsx` carries threaded comments in Office's threaded comments and persons parts, and notes
  as legacy comments; the Kition comment-state extension is gone.
- `.ksheet`, Kition Sheet's own file: the workbook's KDM content without history; new workbooks
  are `.ksheet`. File › Save as Kition Sheet and File › Export › Excel Workbook write the other
  format beside the open workbook.
- Pictures, pictures in cells, smart graphics' parts and kept parts are `kition-asset:` references
  in the replica; their bytes go through the host's asset store, never with changes. Smart
  graphics and form controls are kept through co-editing.
- A saved `.xlsx` names its document in a custom XML part: opened in another workspace it is the
  same document.
- Parts Sheet does not model (VBA project, custom XML, links to other workbooks, connections,
  slicer and timeline caches, the data model, OLE objects, ActiveX controls, printer settings, the
  thumbnail) are written back byte for byte; `.xlsm` workbooks are edited and saved with their macros.
- Live co-editing: a lease refused because the other editors cannot be reached, or whose scope
  cannot be computed, refuses the edit and tells the person; a cell edit's or a drag's lease is
  reconfirmed before it commits; new drawing objects take no lease; whole-sheet leases on
  different sheets no longer collide.

## 0.1.0

First public version.
