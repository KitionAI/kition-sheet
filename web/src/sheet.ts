import type { KitEngineInfo } from '@kition/base/editor'
import type { FormulaHint } from './FormulaHints'

/** A colour as the engine stores it: `{rgb: '#RRGGBB'}` or a theme slot; automatic is left out. */
type Color = { rgb?: string; theme?: string; mods?: unknown[]; auto?: boolean } | null

/** The active cell's formatting, as the engine's `inspect().style` gives it. */
export type CellStyle = {
  font?: { fontFamily?: string; fontSize?: number; bold?: boolean; italic?: boolean; strikethrough?: 'none' | 'single'; underline?: string; color?: Color }
  fill?: { color?: Color; none?: boolean; pattern?: unknown }
  align?: { horizontal?: string; vertical?: string; wrap?: boolean }
  numberFormat?: string
}

/** A sheet as its tab shows it (`inspect().tabs`, in tab order). */
export type SheetTab = {
  name: string
  /** A hidden sheet has no tab; the sheet list shows it greyed. */
  hidden: boolean
  /** The tab colour (`#RRGGBB`). */
  color: string | null
  /** A protected sheet's tab shows a lock. */
  protected: boolean
}

/** The status bar's figures for a selection of more than one cell (`inspect().stats`). */
export type SelectionStats = { count: number; numeric: number; sum: number; average: number | null }

/** The current area of the selection (`inspect().lines`). */
export type SelectionLines = { rows: number; cols: number; wholeRows: boolean; wholeCols: boolean }

/** A table's options, as `inspect().tableInfo` gives them. */
export type TableInfo = {
  name: string
  range: string
  style: string
  header: boolean
  totals: boolean
  bandedRows: boolean
  bandedCols: boolean
  firstCol: boolean
  lastCol: boolean
  filter: boolean
}

/** The pivot table the active cell is in, as `inspect().pivotInfo` gives it. */
export type PivotInfo = { id: number; name: string; sheet: string; range: string | null; source: string }

/** A data validation rule in `data.validation`'s terms (`inspect().validation.rule`). */
export type ValidationRule = {
  range: string
  kind: 'any' | 'whole' | 'decimal' | 'list' | 'date' | 'time' | 'textLength' | 'custom'
  operator: string
  value: string
  secondValue?: string | null
  ignoreBlank: boolean
  dropdown: boolean
  showInput: boolean
  inputTitle: string
  inputMessage: string
  showError: boolean
  errorStyle: 'stop' | 'warning' | 'information'
  errorTitle: string
  errorMessage: string
}

/**
 * The active cell's data validation (`inspect().validation`): its rectangle (document pixels),
 * its list's entries when it offers them in a dropdown, its input message, its rule, and what the
 * rule compares with as the selection's first cell reads it.
 */
export type CellValidation = {
  cell: string
  rect: [number, number, number, number]
  list: string[] | null
  prompt: { title: string; message: string } | null
  rule: ValidationRule
  selected: Pick<ValidationRule, 'value' | 'secondValue'>
}

/** A dialog a command asked for (`inspect().dialog`): its count, name, values and command. */
export type DialogAsk = { seq: number; name: string; params: Record<string, unknown>; command: string }

/** What the editor reads from the engine's `inspect()`. */
export type SheetInfo = {
  sheets: string[]
  commentsKey?: string
  /** Review › Show All Notes: every note shows on the grid (the person's view). */
  notesShown?: boolean
  tabs: SheetTab[]
  sheet: string
  /** The active cell (`B3`) and the selection (`B3:D7`). */
  active: string
  selection: string
  stats: SelectionStats | null
  /** The current area's rows and columns, and whether it is whole rows or columns (the insert and delete menus). */
  lines: SelectionLines
  /** What the active cell holds: its formula (`=SUM(A1:A3)`) or text. */
  content: string
  editing: boolean
  editText: string | null
  /** What an input method composes in the cell being typed, and where it goes in `editText` (UTF-16). */
  preedit: { text: string; at: number } | null
  /** The caret of the cell being typed (document points: x0, y0, x1, y1), for the input method's field. */
  caretRect: [number, number, number, number] | null
  /** The colour the editor draws that caret in (caret.ts). */
  caretColor: string | null
  /** Why the formula being typed was not entered (Enter on `=1+`), while it is typed as it was. */
  formulaError: string | null
  /** View › Show: the formula bar (the person's setting), the sheet's gridlines and headings. */
  formulaBar: boolean
  gridlines: boolean
  /** The sheet's gridline colour (`#RRGGBB`), or null for the automatic grey. */
  gridColor: string | null
  headings: boolean
  /** View › 高亮行列 (the person's): whether the selection's rows and columns are highlighted, and in which colour. */
  focusCell: boolean
  focusColor: string
  /** The frozen rows and columns, and the freeze the Freeze Panes menu previews. */
  freeze: [number, number]
  freezePreview: [number, number] | null
  /** How far frozen panes that start at a scrolled view's top-left shift the grid (document points, x and y). */
  freezeShift: [number, number]
  /** The format painter: up for one paint, sticky (until put down), or down. */
  formatPainter: 'once' | 'sticky' | null
  /** The Draw tab's pen or eraser, when one is up (a drag draws instead of selecting). */
  drawTool: string | null
  /** The person's copy the grid marks with marching ants (Escape ends it, Enter pastes it once). */
  copied: { sheet: string | null; range: string; cut: boolean } | null
  /** The active cell's rectangle in document pixels (x0, y0, x1, y1). */
  received: number
  activeRect: [number, number, number, number] | null
  /** The sheet's column width and row height where a column or row has no size of its own (document pixels). */
  defaultSize: [number, number]
  /** The sheet's zoom as a ratio, 1 is 100% (View › Zoom), and how many times it was set (the view follows). */
  zoom: number
  zoomAsked: number
  formulaText: string
  formulaReferences: Array<{ text: string; start: number; end: number; color: [number, number, number, number] }>
  /** The function list and argument hint for the cell being typed. */
  formulaHint: FormulaHint | null
  /** The cell the formula being typed goes into, while another sheet is shown to point at its cells. */
  editCell: { sheet: string; cell: string } | null
  style: CellStyle
  /** The table the active cell is in, and its options (the Table Design tab). */
  table: string | null
  tableInfo: TableInfo | null
  /** The pivot table the active cell is in (the field panel and its tabs). */
  pivotInfo: PivotInfo | null
  /** The last dialog a command asked the editor to open (a menu item run without its values), by count. */
  dialog: DialogAsk | null
  /** The selected drawing object's id, and whether its text is being typed. */
  shape: string | null
  /** Every selected drawing object's id (the selected one, then those added with Shift). */
  shapes: string[]
  shapeEditing: boolean
  /** The selected chart's id (`drawing.chart`). */
  chart: string | null
  /** Whether Escape has something to cancel: typing, a gesture, a shape chosen to draw, a selected object. */
  escape: boolean
  /** Whether the active cell shows a checkbox (it is not typed in; Insert Link and the formula bar stay shut). */
  checkbox: boolean
  /** Whether the active cell is locked on a protected sheet: nothing is typed in it. */
  locked: boolean
  /** The last notice the engine has for the person (shown once, by count). */
  notice: { seq: number; text: string } | null
  /** The active cell's data validation, if it has a rule. */
  validation: CellValidation | null
}

/** The `#RRGGBB` of a colour object's `rgb`; `null` for anything else. */
const rgbOf = (color: unknown): string | null => {
  const rgb = (color as { rgb?: unknown } | null | undefined)?.rgb
  return typeof rgb === 'string' ? rgb : null
}

export function describe(info: KitEngineInfo): SheetInfo {
  const inspected = info.inspected as Partial<SheetInfo> & { table?: string | null; shape?: string | null; chart?: string | null }
  return {
    sheets: inspected.sheets ?? [],
    commentsKey: inspected.commentsKey,
    notesShown: inspected.notesShown === true,
    // Each tab's colour as it shows (`shown`); `color` is the colour object sheet.tabColor takes.
    tabs: Array.isArray(inspected.tabs) ? inspected.tabs.map((tab: SheetTab & { shown?: string | null }) => ({ ...tab, color: tab.shown ?? null })) : [],
    sheet: inspected.sheet ?? '',
    active: inspected.active ?? 'A1',
    selection: inspected.selection ?? 'A1',
    stats: inspected.stats ?? null,
    lines: inspected.lines ?? { rows: 1, cols: 1, wholeRows: false, wholeCols: false },
    content: inspected.content ?? '',
    editing: inspected.editing === true,
    editText: inspected.editText ?? null,
    preedit: inspected.preedit && typeof inspected.preedit.text === 'string' ? { text: inspected.preedit.text, at: Number(inspected.preedit.at) || 0 } : null,
    caretRect: Array.isArray(inspected.caretRect) && inspected.caretRect.length === 4 ? inspected.caretRect : null,
    caretColor: typeof inspected.caretColor === 'string' ? inspected.caretColor : null,
    formulaError: typeof inspected.formulaError === 'string' ? inspected.formulaError : null,
    formulaBar: inspected.formulaBar !== false,
    gridlines: inspected.gridlines !== false,
    // The gridlines' colour object ({rgb}), shown by its value.
    gridColor: rgbOf((info.inspected as { gridColor?: unknown }).gridColor),
    headings: inspected.headings !== false,
    focusCell: inspected.focusCell === true,
    focusColor: typeof inspected.focusColor === 'string' ? inspected.focusColor : FOCUS_COLORS[0],
    freeze: Array.isArray(inspected.freeze) ? inspected.freeze : [0, 0],
    freezePreview: Array.isArray(inspected.freezePreview) ? inspected.freezePreview : null,
    freezeShift: Array.isArray(inspected.freezeShift) ? inspected.freezeShift : [0, 0],
    formatPainter: inspected.formatPainter === 'once' || inspected.formatPainter === 'sticky' ? inspected.formatPainter : null,
    drawTool: typeof inspected.drawTool === 'string' ? inspected.drawTool : null,
    copied: inspected.copied && typeof inspected.copied === 'object' && typeof inspected.copied.range === 'string' ? { sheet: typeof inspected.copied.sheet === 'string' ? inspected.copied.sheet : null, range: inspected.copied.range, cut: inspected.copied.cut === true } : null,
    received: inspected.received ?? 0,
    activeRect: Array.isArray(inspected.activeRect) ? inspected.activeRect : null,
    defaultSize: Array.isArray(inspected.defaultSize) && inspected.defaultSize.length === 2 && inspected.defaultSize.every((size) => typeof size === 'number' && size > 0) ? inspected.defaultSize : [69, 19],
    zoom: typeof inspected.zoom === 'number' ? inspected.zoom : 1,
    zoomAsked: typeof inspected.zoomAsked === 'number' ? inspected.zoomAsked : 0,
    formulaText: inspected.formulaText ?? '',
    formulaReferences: inspected.formulaReferences ?? [],
    formulaHint: inspected.formulaHint ?? null,
    editCell: inspected.editCell ?? null,
    style: inspected.style ?? {},
    table: inspected.table ?? null,
    tableInfo: inspected.tableInfo ?? null,
    pivotInfo: inspected.pivotInfo ?? null,
    dialog: inspected.dialog && typeof inspected.dialog === 'object' ? inspected.dialog : null,
    shape: inspected.shape ?? null,
    shapes: Array.isArray(inspected.shapes) ? inspected.shapes : [],
    shapeEditing: inspected.shapeEditing === true,
    chart: inspected.chart ?? null,
    escape: inspected.escape === true,
    checkbox: inspected.checkbox === true,
    locked: inspected.locked === true,
    notice: inspected.notice && typeof inspected.notice === 'object' && typeof inspected.notice.text === 'string' ? inspected.notice : null,
    validation: inspected.validation && typeof inspected.validation === 'object' && Array.isArray(inspected.validation.rect) ? inspected.validation : null,
  }
}

/**
 * View › 高亮行列's colours, two rows of six: light ones, then deeper ones (Kition Sheet's own).
 * The first is the default (the engine's `DEFAULT_FOCUS_COLOR`).
 */
export const FOCUS_COLORS = [
  '#FBE9C6', '#DCEBFF', '#DDF3E1', '#FCE1E4', '#ECE3FA', '#E3E6EA',
  '#E8A33D', '#3D7FE0', '#3FA35B', '#D9536A', '#8A63D2', '#6B7380',
]

/** Gridline colours (each one of the legacy palette .xlsx keeps exactly). */
export const GRIDLINE_COLORS = ['#C0C0C0', '#808080', '#000000', '#99CCFF', '#3366FF', '#CCFFCC', '#339966', '#FFCC99', '#FF6600', '#FF99CC', '#993366', '#CC99FF']

/** The active cell's row (from 1) and column letters (`C5` → 5, `C`). */
export function cellParts(ref: string): { row: number; col: string; colIndex: number } {
  const match = /^([A-Z]+)(\d+)/.exec(ref) ?? ['', 'A', '1']
  const col = match[1]
  let colIndex = 0
  for (const letter of col) colIndex = colIndex * 26 + letter.charCodeAt(0) - 64
  return { row: Number(match[2]), col, colIndex }
}

/** Column letters for a column number from 1 (`2` → `B`). */
export function columnLetters(index: number): string {
  let out = ''
  for (let n = index; n > 0; n = Math.floor((n - 1) / 26)) out = String.fromCharCode(65 + ((n - 1) % 26)) + out
  return out
}

/**
 * A font the Font list offers: its name as cells keep it, other names it is found by (its English
 * or Chinese name, the pinyin of a Chinese name and its initials), and the CSS stack its row is
 * shown in (the face itself where the browser has it or the editor loads its stand-in).
 */
export type FontChoice = { name: string; also: string[]; css: string }

/** The Font list: the Chinese fonts first, then the common Western ones. */
export const FONTS: FontChoice[] = [
  { name: '宋体', also: ['SimSun', 'songti', 'st'], css: '"SimSun", "Songti SC", "STSong", serif' },
  { name: '黑体', also: ['SimHei', 'heiti', 'ht'], css: '"SimHei", "Heiti SC", "STHeiti", sans-serif' },
  { name: '微软雅黑', also: ['Microsoft YaHei', 'weiruanyahei', 'wryh'], css: '"Microsoft YaHei", "PingFang SC", sans-serif' },
  { name: '仿宋', also: ['FangSong', 'fangsong', 'fs'], css: '"FangSong", "STFangsong", serif' },
  { name: '楷体', also: ['KaiTi', 'kaiti', 'kt'], css: '"KaiTi", "Kaiti SC", "STKaiti", "Ma Shan Zheng", serif' },
  { name: '等线', also: ['DengXian', 'dengxian', 'dx'], css: '"DengXian", "PingFang SC", sans-serif' },
  { name: '新宋体', also: ['NSimSun', 'xinsongti', 'xst'], css: '"NSimSun", "Songti SC", serif' },
  { name: 'Calibri', also: [], css: '"Calibri", "Carlito", sans-serif' },
  { name: 'Arial', also: [], css: '"Arial", "Arimo", sans-serif' },
  { name: 'Times New Roman', also: [], css: '"Times New Roman", "Tinos", serif' },
  { name: 'Courier New', also: [], css: '"Courier New", "Cousine", monospace' },
  { name: 'Cambria', also: [], css: '"Cambria", "Caladea", serif' },
  { name: 'Verdana', also: [], css: 'Verdana, sans-serif' },
  { name: 'Georgia', also: [], css: 'Georgia, serif' },
  { name: 'Helvetica', also: [], css: 'Helvetica, "Arimo", sans-serif' },
  { name: 'Tahoma', also: [], css: 'Tahoma, sans-serif' },
  { name: 'Consolas', also: [], css: 'Consolas, monospace' },
  { name: 'Aptos', also: [], css: 'Aptos, sans-serif' },
]

/** Whether a font is found by `query` (its names, the pinyin or the initials; any case). */
export function fontMatches(font: FontChoice, query: string): boolean {
  const q = query.trim().toLowerCase()
  if (!q) return true
  return [font.name, ...font.also].some((name) => name.toLowerCase().includes(q))
}

/** The Font Size list; Increase and Decrease Font Size step through it. */
export const SIZES = [6, 8, 9, 10, 11, 12, 14, 16, 18, 20, 22, 24, 26, 28, 36, 48, 72]
export const NUMBER_FORMATS = ['General', 'Number', 'Currency', 'Accounting', 'Short Date', 'Long Date', 'Time', 'Percentage', 'Fraction', 'Scientific', 'Text']

/** The `preset` of format.numberFormat each of the ribbon's format names sends. */
export const NUMBER_FORMAT_PRESETS: Record<string, string> = {
  General: 'general',
  Number: 'number',
  Currency: 'currency',
  Accounting: 'accounting',
  'Short Date': 'shortDate',
  'Long Date': 'longDate',
  Time: 'time',
  Percentage: 'percentage',
  Fraction: 'fraction',
  Scientific: 'scientific',
  Text: 'text',
}

/** A field that takes typing (not the grid's text sink). */
const typingField = (element: Element | null) =>
  element instanceof HTMLElement && !element.classList.contains('kui-text-sink') && (element instanceof HTMLInputElement || element instanceof HTMLTextAreaElement || element instanceof HTMLSelectElement || element.isContentEditable)

/**
 * Gives the keyboard back to the grid (the editor's text sink) once the focused field or dialog is
 * gone: after a rename ended by a key, or a sheet dialog, Ctrl+Z and typing reach the sheet again.
 * A field the person went to meanwhile (the Name Box clicked as a dialog closes) keeps the
 * keyboard: gate-sheet-menu.mjs MENU-C99 lost the Name Box's Enter to the grid on a loaded runner.
 */
export const backToGrid = () => {
  const was = document.activeElement
  window.requestAnimationFrame(() => {
    if (wentToField(was)) return
    document.querySelector<HTMLElement>('.kui-text-sink')?.focus({ preventScroll: true })
  })
}

/** Gives the grid the keyboard after a window closed, unless what was done in it opened another window, which keeps it. */
export const backFromWindow = () => {
  if (!document.querySelector('.kui-modal')) backToGrid()
}

/**
 * Whether the person went to another field since `was` held the keyboard (the Name Box clicked
 * while a window was opening or closing): focus moved by the editor a frame or two later leaves it
 * there. hand/focus.mjs find-opening: the Find window's first field, chosen a frame after
 * Cmd+F, took the keyboard from the Name Box clicked meanwhile (WebKit on a loaded runner).
 */
export const wentToField = (was: Element | null) => {
  const now = document.activeElement
  return now !== was && !!now?.isConnected && typingField(now)
}
