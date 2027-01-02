/** What the ribbon's small windows show: worked out from the engine's answers and the selection, without the editor. */

/** Column letters for a column from 0, and back. */
export function letters(col: number) {
  let out = ''
  for (let n = col + 1; n > 0; n = Math.floor((n - 1) / 26)) out = String.fromCharCode(65 + ((n - 1) % 26)) + out
  return out
}
export const colIndex = (name: string) => [...name.toUpperCase()].reduce((n, ch) => n * 26 + ch.charCodeAt(0) - 64, 0) - 1

/** A place as a reference names it: `'Q1 Sales'!B2:B5`, or `B2:B5` on the sheet `here`. */
export function placed(sheet: string | null | undefined, range: string, here?: string) {
  if (!sheet || sheet === here) return range
  return `${/^[A-Za-z_][A-Za-z0-9_.]*$/.test(sheet) && !/^[A-Za-z]{1,3}[0-9]+$/.test(sheet) ? sheet : `'${sheet.replaceAll("'", "''")}'`}!${range}`
}

/** A selection's columns (else rows) as spans from 0: `B2:C4,E1` → `[[1, 2], [4, 4]]`. */
export function spansOf(selection: string, rows: boolean): Array<[number, number]> {
  return selection.split(',').flatMap((area) => {
    const [from, to = from] = area.replaceAll('$', '').split(':').map((end) => (rows ? /\d+$/.exec(end)?.[0] : /^[A-Za-z]+/.exec(end)?.[0]))
    // Whole columns name no rows, and whole rows no columns: every one of them.
    if (!from || !to) return [[0, rows ? 1_048_575 : 16_383] as [number, number]]
    const ends = [from, to].map((end) => (rows ? Number(end) - 1 : colIndex(end)))
    return [[Math.min(...ends), Math.max(...ends)] as [number, number]]
  })
}

/**
 * The size (points) the selected columns (or rows) have, when they all have the same: `sizes` those with one of their
 * own, by letters or number, `usual` the others'. Null when they differ.
 */
export function sizeOf(selection: string, rows: boolean, sizes: Record<string, number>, usual: number): number | null {
  const own = new Map(Object.entries(sizes).map(([line, size]) => [rows ? Number(line) - 1 : colIndex(line), size]))
  const lines = new Set<number>()
  let count = 0
  let last = -1
  // Areas one under another name a column twice: each is counted once.
  for (const [start, to] of spansOf(selection, rows).sort((a, b) => a[0] - b[0])) {
    const from = Math.max(start, last + 1)
    count += Math.max(0, to - from + 1)
    last = Math.max(last, to)
    for (const line of own.keys()) if (line >= from && line <= to) lines.add(line)
  }
  const found = new Set([...lines].map((line) => own.get(line)!))
  if (lines.size < count) found.add(usual)
  const [size] = found
  return found.size === 1 ? Math.round(size * 100) / 100 : null
}

/** The cell a sparkline of `range` goes in by itself: right of a row (or a block), under a column. */
export function besides(range: string): string {
  const match = /^([A-Z]+)(\d+):([A-Z]+)(\d+)$/.exec(range.replaceAll('$', ''))
  if (!match) return ''
  const [, left, top, right, bottom] = match
  return left === right ? `${right}${Number(bottom) + 1}` : `${letters(colIndex(right) + 1)}${top}`
}

/** Whether `text` names cells: a cell, a range, whole columns or rows, with or without its sheet. */
export const isRange = (text: string) => /^(?:(?:'(?:[^']|'')+'|[^'!:,\s]+)!)?\$?(?:[A-Za-z]{1,3}\$?[1-9]\d*(?::\$?[A-Za-z]{1,3}\$?[1-9]\d*)?|[A-Za-z]{1,3}:\$?[A-Za-z]{1,3}|[1-9]\d*:\$?[1-9]\d*)$/.test(text)
/** Whether `text` names one cell, with or without its sheet. */
export const isCell = (text: string) => isRange(text) && !/:[^!]*$/.test(text)
