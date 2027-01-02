/**
 * The engine's commands that have no button, menu row or palette entry: what each would show a person is not in this
 * editor, and a button for it did nothing. An agent has them as before.
 */
export const OFF_RIBBON: ReadonlySet<string> = new Set([
  // No window follows the watched cells.
  'formula.watchWindow',
  // The traced cells are listed; no arrows are drawn, so there are none to remove.
  'formula.removeArrows',
  // They read a word list and a thesaurus of the system the engine runs on: in a page, and in the desktop app's window, it
  // has neither.
  'spelling.check',
  'spelling.thesaurus',
  // A workbook here has no queries or connections.
  'data.queriesConnections',
  // The workbook has the one window it is open in. A new one took the person to a copy, without their steps to undo and
  // with no way back.
  'view.newWindow',
  'view.switchWindows',
  'view.arrangeAll',
  'view.hideWindow',
  'view.unhideWindow',
  // The grid is drawn the one way: a page's edges and breaks are not. The print preview shows the pages.
  'view.normal',
  'view.pageLayout',
  'view.pageBreakPreview',
  // The grid runs from left to right whatever the sheet says. A file's setting is kept.
  'view.rightToLeft',
  // It puts a picture over the cells at A1; nothing is drawn behind them.
  'page.background',
])
