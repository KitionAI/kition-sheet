/**
 * The engine's commands that have no button, menu row or palette entry: what each would show a person is not in this
 * editor, and a button for it did nothing. An agent has them as before.
 */
export const OFF_RIBBON: ReadonlySet<string> = new Set([
  // No window follows the watched cells.
  'formula.watchWindow',
  // The traced cells are listed; no arrows are drawn, so there are none to remove.
  'formula.removeArrows',
  // It reads a word list of the system, which the editor has none of.
  'spelling.thesaurus',
  // A workbook here has no queries or connections.
  'data.queriesConnections',
  // The workbook has the one tab it is open in.
  'view.hideWindow',
  'view.unhideWindow',
])
