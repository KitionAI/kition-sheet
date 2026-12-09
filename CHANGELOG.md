# Changelog

## Unreleased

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
