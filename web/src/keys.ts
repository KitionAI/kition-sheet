/**
 * The editor's own keys, as a table. kit-editor's frame asks the editor
 * (`EditorFrame`'s `onKeyDown`) after the engine's tool and before its own zoom keys and the
 * commands' shortcuts, so a key here takes the place of both. Each row's action runs through the
 * editor's `run` (the ordered queue with the tool's events) or opens a window of the editor.
 *
 * A row names its keys as the commands' shortcuts do: `Cmd` is Cmd on a Mac and Ctrl elsewhere
 * (either of them), `Ctrl` the Control key itself. `editing` rows also work while a cell is typed;
 * none works while an input method composes (the key is the input method's). Later stages add
 * their rows here.
 */
import type { SheetInfo } from './sheet'

/** What a row's action can do: the engine's state, the editor's runs and dialogs. */
export type KeyContext = {
  state: SheetInfo
  /** The workbook is open read-only (a viewer): the keys that cut or open an editing window do nothing. */
  readOnly: boolean
  run: (command: string, params?: Record<string, unknown>) => void
  /** Runs a command as its shortcut does: in the ordered queue, only when it is enabled then. */
  runWhenEnabled: (command: string) => void
  /** Runs a command in the editor's ordered queue and answers what it answered. */
  answer: (command: string, params?: Record<string, unknown>) => Promise<Record<string, unknown> | null>
  /** Opens Go To (GoTo.tsx). */
  openGoTo: () => void
  /** Opens Paste Special when the sheet holds a copy to paste (PasteSpecial.tsx). */
  openPasteSpecial: () => void
  clipboard: (action: 'cut' | 'copy' | 'paste') => void
  /** Copies (or cuts) the selected text of the cell being typed to the system clipboard. */
  copyText: (cut: boolean) => void
  /** Moves a screenful: `rows` down (negative up), or `cols` across; `extend` keeps the anchor. */
  page: (direction: 1 | -1, across: boolean, extend: boolean) => void
  /** The status bar's + and −. */
  zoomStep: (direction: 1 | -1) => void
  openFormatCells: () => void
  openValidationList: () => void
  /** Asks how to insert (or delete) cells when only cells are selected (SheetDialogs.tsx). */
  askCells: (insert: boolean) => void
  /** The engine's commands and the key each has in its catalogue (`Ctrl+…` on Windows and Linux). */
  shortcuts: () => readonly { id: string; shortcut?: string | null }[]
}

type KeyEvent = { key: string; code: string; shiftKey: boolean; altKey: boolean; metaKey: boolean; ctrlKey: boolean; keyCode?: number; isComposing?: boolean; target?: EventTarget | null; nativeEvent?: { isComposing?: boolean } }

type KeyRow = {
  keys: string[]
  /**
   * Taken before kit-editor sees the key (a capture listener on the document, `pressCapturedKey`):
   * keys the engine's tool would otherwise take as typing (Shift+Space) or as another key.
   */
  capture?: boolean
  /** Also while a cell is typed. */
  editing?: boolean
  /** Only when this holds (the row's key is left to others otherwise). */
  when?: (context: KeyContext) => boolean
  act: (context: KeyContext, event: KeyEvent) => void
}

/** Inserts or deletes the selected rows, or the columns when whole columns are selected. */
const lines = (context: KeyContext, insert: boolean) => {
  const columns = context.state.lines.wholeCols
  context.run(insert ? (columns ? 'column.insert' : 'row.insert') : columns ? 'column.delete' : 'row.delete', {})
}
const notEverything = (context: KeyContext) => !(context.state.lines.wholeRows && context.state.lines.wholeCols)
const onMac = () => typeof navigator !== 'undefined' && /Mac|iPhone|iPad/i.test(navigator.platform)

/** Runs `editor.editText`; the engine decides in the ordered queue whether a cell is typed. */
const text = (c: KeyContext, action: string) => c.answer('editor.editText', { action })
/** A text key of the cell being typed (`action`), or the cells' command when nothing is typed. */
const textOrCells = (c: KeyContext, action: string, command: string) => {
  if (!c.state.editing) c.runWhenEnabled(command)
  else void text(c, action).then((answer) => answer?.editing === false && c.runWhenEnabled(command))
}

export const KEYS: KeyRow[] = [
  // While a cell is typed, the keys that hold Cmd edit its text (a Mac's text keys), never the cells: Cmd+A selects the text, Cmd+Z takes back what was typed and goes
  // on typing, Cmd+C and Cmd+X copy and cut the selected text (Cmd+arrows reach the engine's tool).
  // With nothing typed Cmd+A and Cmd+Z are the cells', run at once so a key pressed next (Cmd+Y)
  // comes after them. While the editor shows a cell typed, the engine decides in the ordered queue
  // (the state may lag a key that just entered the cell): the text's, else the cells'.
  { keys: ['Cmd+A'], editing: true, act: (c) => textOrCells(c, 'selectAll', 'edit.selectAll') },
  { keys: ['Cmd+Z'], editing: true, act: (c) => textOrCells(c, 'undo', 'edit.undo') },
  { keys: ['Cmd+Shift+Z', 'Cmd+Y'], editing: true, when: (c) => c.state.editing, act: () => undefined },
  { keys: ['Cmd+C'], editing: true, when: (c) => c.state.editing, act: (c) => c.copyText(false) },
  { keys: ['Cmd+X'], editing: true, when: (c) => c.state.editing, act: (c) => c.copyText(true) },
  // Shift+Space selects the rows of the selection, Ctrl+Space its columns; while a cell is typed Shift+Space types a space. The editor's state may not
  // have caught up with keys typed just before (it lags the engine), so the engine decides in the
  // ordered queue: the space goes into the cell being typed, else the row is selected.
  {
    keys: ['Shift+Space'],
    capture: true,
    when: (c) => c.state.shape == null,
    act: (c) =>
      void c.answer('editor.insertText', { text: ' ', typing: true }).then((answer) => {
        if (answer?.editing === false) c.run('select.row', {})
      }),
  },
  { keys: ['Ctrl+Space'], act: (c) => c.run('select.column', {}) },
  // Cmd+Enter fills the selection with what is typed (the engine's tool); on a Mac,
  // Ctrl+Enter only enters it and moves down, as Enter does (kit-editor gives the tool Ctrl as
  // Cmd, so the key goes on as Enter). Elsewhere Ctrl is the main modifier and fills.
  { keys: ['Ctrl+Enter'], capture: true, editing: true, when: onMac, act: (_, event) => event.target?.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', code: 'Enter', bubbles: true, cancelable: true, composed: true })) },
  // Ctrl+Page Down and Ctrl+Page Up show the next and the previous sheet (Cmd on a Mac too).
  { keys: ['Cmd+PageDown'], editing: true, act: (c) => c.run('sheet.next', {}) },
  { keys: ['Cmd+PageUp'], editing: true, act: (c) => c.run('sheet.previous', {}) },
  // Page Down and Page Up move a screenful of rows, the view with them; with Shift the selection
  // grows; with Alt (Option) a screenful of columns.
  { keys: ['PageDown'], act: (c) => c.page(1, false, false) },
  { keys: ['PageUp'], act: (c) => c.page(-1, false, false) },
  { keys: ['Shift+PageDown'], act: (c) => c.page(1, false, true) },
  { keys: ['Shift+PageUp'], act: (c) => c.page(-1, false, true) },
  { keys: ['Alt+PageDown'], act: (c) => c.page(1, true, false) },
  { keys: ['Alt+PageUp'], act: (c) => c.page(-1, true, false) },
  { keys: ['Alt+Shift+PageDown'], act: (c) => c.page(1, true, true) },
  { keys: ['Alt+Shift+PageUp'], act: (c) => c.page(-1, true, true) },
  // Cmd+Shift+Z redoes as Cmd+Y does.
  { keys: ['Cmd+Shift+Z'], act: (c) => c.run('edit.redo', {}) },
  // Cmd+5 (Ctrl+5) strikes the selection through (the
  // engine's own shortcut, Cmd+Shift+X, still works).
  { keys: ['Cmd+5'], editing: true, act: (c) => c.run('format.strikethrough', {}) },
  // Ctrl+; types today's date and Ctrl+Shift+; the time: at the caret while a cell
  // is typed, else in place of the active cell (a checkbox cell refuses it).
  {
    keys: ['Ctrl+;', 'Ctrl+Shift+;'],
    editing: true,
    act: (c, event) => {
      const now = new Date()
      const text = event.shiftKey ? `${now.getHours()}:${String(now.getMinutes()).padStart(2, '0')}` : `${now.getFullYear()}/${now.getMonth() + 1}/${now.getDate()}`
      c.run('editor.insertText', { text })
    },
  },
  // AutoSum (Cmd+Shift+T, the engine's key, and Alt+=) types its guess with
  // the range selected, for Enter to confirm.
  { keys: ['Cmd+Shift+T', 'Alt+='], act: (c) => c.run('formula.autoSum', { function: 'SUM', enter: false }) },
  // Number formats: Ctrl+Shift+1 two decimals with thousands, Ctrl+Shift+3 a
  // date, Ctrl+Shift+4 currency, Ctrl+Shift+5 percent (the engine's key).
  { keys: ['Ctrl+Shift+1'], act: (c) => c.run('format.numberFormat', { code: '#,##0.00' }) },
  { keys: ['Ctrl+Shift+3'], act: (c) => c.run('format.numberFormat', { preset: 'shortDate' }) },
  { keys: ['Ctrl+Shift+4'], act: (c) => c.run('format.numberFormat', { preset: 'currency' }) },
  // Cmd+T makes the selection's data a table (the engine's key: kit-editor keeps Cmd+T for the
  // browser, so the editor takes it here; inside Kition the key reaches it).
  { keys: ['Cmd+T'], act: (c) => c.run('table.insert', {}) },
  // F5 opens Go To, as Ctrl+G does.
  { keys: ['F5'], act: (c) => c.openGoTo() },
  // Alt+↓ (Option+↓) opens the active cell's list of entries (its data validation's arrow).
  // Read-only, the list is not offered (its entries would be typed into the cell).
  { keys: ['Alt+ArrowDown'], when: (c) => c.state.validation?.list != null && !c.readOnly, act: (c) => c.openValidationList() },
  // Cmd+1 (Ctrl+1) opens Format Cells; read-only, nothing.
  { keys: ['Cmd+1'], act: (c) => (c.readOnly ? undefined : c.openFormatCells()) },
  // F4 while a formula is typed in the cell cycles the reference at the caret ($A$1, A$1, $A1, A1).
  { keys: ['F4'], editing: true, when: (c) => c.state.editing && (c.state.editText?.startsWith('=') ?? false), act: (c) => c.run('editor.cycleReference', {}) },
  // Cmd+0 hides the selected columns and Cmd+Shift+0 shows them again, as the menus say. They are not
  // zoom keys: the status bar's percentage gives 100%. Cmd+9 and Cmd+Shift+9 are the rows'. They run where the menus are
  // grey too (a protected sheet), so the person is told why nothing is hidden.
  { keys: ['Cmd+0'], editing: true, act: (c) => (c.state.editing ? undefined : c.run('column.hide', {})) },
  { keys: ['Cmd+Shift+0'], editing: true, act: (c) => (c.state.editing ? undefined : c.run('column.show', {})) },
  { keys: ['Cmd+9'], when: (c) => !c.readOnly, act: (c) => c.run('row.hide', {}) },
  { keys: ['Cmd+Shift+9'], when: (c) => !c.readOnly, act: (c) => c.run('row.show', {}) },
  // With whole rows or columns selected, Cmd+Shift+= inserts and Cmd+- deletes them; with only cells selected they ask what to insert or delete: the cells right or down
  // (left or up), whole rows or columns. Ctrl+Shift+= and Ctrl+- the same.
  {
    keys: ['Cmd+Shift+=', 'Cmd+-', 'Ctrl+Shift+=', 'Ctrl+-'],
    when: notEverything,
    act: (c, event) => {
      const insert = event.code === 'Equal' || event.key === '=' || event.key === '+'
      if (c.state.lines.wholeRows || c.state.lines.wholeCols) lines(c, insert)
      // Read-only, no window asks how to insert or delete cells.
      else if (!c.readOnly) c.askCells(insert)
    },
  },
  // Cmd+= zooms in 10 points, as the status bar's + does (web/tests/gate-sheet-ui.mjs UI-C22 and
  // UI-C62 zoom with it).
  { keys: ['Cmd+='], editing: true, act: (c) => c.zoomStep(1) },
  // Ctrl+G opens Go To (Find and Replace, Cmd+F and Ctrl+H, are the frame's find bar; off a Mac,
  // Ctrl+G is Go To's, not Find Next's: kit.json `ui.keys`).
  { keys: ['Ctrl+G'], act: (c) => c.openGoTo() },
  // ⌃⌘V (Ctrl+Alt+V elsewhere) opens Paste Special; with nothing copied in the sheet it
  // does nothing (and is not a paste).
  { keys: ['Ctrl+Cmd+V', 'Ctrl+Alt+V'], act: (c) => c.openPasteSpecial() },
  // The system clipboard: written while the key press is still the person's (WebKit refuses a
  // write once the engine has answered), read from the browser's paste.
  { keys: ['Cmd+C'], act: (c) => c.clipboard('copy') },
  // Read-only, Cmd+X cuts nothing and marks nothing (Cmd+C still copies).
  { keys: ['Cmd+X'], act: (c) => (c.readOnly ? undefined : c.clipboard('cut')) },
  { keys: ['Cmd+V'], act: (c) => c.clipboard('paste') },
  // Read-only, the engine's tool takes no keys: Escape ends the person's copy (its marching ants) here.
  { keys: ['Escape'], when: (c) => c.readOnly && c.state.copied != null, act: (c) => c.run('edit.clearClipboard', {}) },
]

/** The key codes of the characters rows name (the code, not the character Shift makes of it). */
const CODES: Record<string, string> = { '=': 'Equal', '-': 'Minus', ';': 'Semicolon', '`': 'Backquote', Space: 'Space' }
/** The characters a key with Shift (or without) may report for a row's character. */
const CHARACTERS: Record<string, string[]> = { '=': ['=', '+'], '-': ['-', '_'], ';': [';', ':'], Space: [' '] }

/** Whether `event` is the key `shortcut` names (`Cmd+Shift+Z`, `Alt+PageDown`, `Ctrl+;`). */
export function keyMatches(shortcut: string, event: KeyEvent) {
  const parts = shortcut.split('+')
  const name = parts.length > 1 && parts[parts.length - 1] === '' ? '+' : (parts.pop() ?? '')
  const mods = new Set(parts.filter(Boolean))
  const command = mods.has('Cmd')
  const control = mods.has('Ctrl')
  // `Ctrl+Cmd` wants both keys (⌃⌘V); a `Cmd` row is not pressed with both, so Cmd+V leaves ⌃⌘V be.
  const both = event.metaKey && event.ctrlKey
  if (command && control ? !both : command ? !(event.metaKey || event.ctrlKey) || both : control ? !event.ctrlKey || event.metaKey : event.metaKey || event.ctrlKey) return false
  if (mods.has('Shift') !== event.shiftKey || mods.has('Alt') !== event.altKey) return false
  if (/^[A-Za-z]$/.test(name)) return event.code === `Key${name.toUpperCase()}` || event.key.toLowerCase() === name.toLowerCase()
  if (/^[0-9]$/.test(name)) return event.code === `Digit${name}` || event.key === name
  if (CODES[name]) return event.code === CODES[name] || (CHARACTERS[name] ?? [name]).includes(event.key)
  return event.key === name
}

/**
 * Runs the first row `event` names (of the rows taken first when `captured`); answers whether one
 * took the key. On Windows and Linux an engine command registered with `Ctrl+…` (Ctrl+Shift+8,
 * Ctrl+`, Ctrl+Alt+Tab…) is pressed with Ctrl, the main modifier there: kit-editor reads `Ctrl` in
 * a shortcut as the Mac's Control key only (to move to kition-sdk).
 */
export function pressKey(event: KeyEvent, context: KeyContext | null, captured = false) {
  if (!context || event.nativeEvent?.isComposing || event.isComposing || event.keyCode === 229 || event.key === 'Process') return false
  for (const row of KEYS) {
    if ((row.capture === true) !== captured) continue
    if (!row.keys.some((shortcut) => keyMatches(shortcut, event))) continue
    if (context.state.editing && !row.editing) continue
    if (row.when && !row.when(context)) continue
    row.act(context, event)
    return true
  }
  if (captured || context.state.editing || onMac() || !event.ctrlKey || event.metaKey) return false
  const command = context.shortcuts().find((item) => item.shortcut?.startsWith('Ctrl+') && !item.shortcut.includes('Cmd') && keyMatches(item.shortcut, event))
  if (!command) return false
  context.runWhenEnabled(command.id)
  return true
}
