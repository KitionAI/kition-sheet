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

/** The ways a comment's or a note's place names `cell` of `sheet`. */
export const namesOf = (sheet: string, cell: string) => [placed(sheet, cell), `'${sheet.replaceAll("'", "''")}'!${cell}`, `${sheet}!${cell}`]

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

/** Whether every area of `selection` lies in one of the areas of `ranges`, both without a sheet: `B2:B3` in `A1:A9,B1:B9`. */
export function within(selection: string, ranges: string) {
  const columns = [selection, ranges].map((text) => spansOf(text, false))
  const rows = [selection, ranges].map((text) => spansOf(text, true))
  const inside = ([from, to]: [number, number], [first, last]: [number, number]) => first <= from && to <= last
  return columns[0].every((area, i) => columns[1].some((other, j) => inside(area, other) && inside(rows[0][i], rows[1][j])))
}

/** Whether two references with their sheets name the same cells, however they are written: `data!$A$1:b3` and `Data!A1:B3`. */
export const sameCells = (one: string, other: string) => {
  const plain = (text: string) => {
    const at = text.lastIndexOf('!')
    return `${text.slice(0, at).replace(/^'(.*)'$/, '$1')}!${text.slice(at + 1).replaceAll('$', '')}`.toUpperCase()
  }
  return plain(one) === plain(other)
}

/** A selection as a reference that stays where it is, as a name holds it: `B1:B2` → `$B$1:$B$2`. */
export const absolute = (range: string) => range.replaceAll('$', '').replace(/[A-Za-z]+|\d+/g, (part) => `$${part}`)

/** A name as a formula on the sheet `here` writes it: one of another sheet with its sheet before it. */
export const nameOn = ({ name, scope }: { name: string; scope: string }, here: string) => (scope === 'Workbook' ? name : placed(scope, name, here))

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

/** The first cell of a range, with its sheet: `Data!B2:C9` → `Data!B2`, `C:D` → `C1`, `3:5` → `A3`. */
export function firstCell(range: string): string {
  const at = range.lastIndexOf('!') + 1
  const [[left]] = spansOf(range.slice(at), false)
  const [[top]] = spansOf(range.slice(at), true)
  return `${range.slice(0, at)}${letters(left)}${top + 1}`
}

/** Where the item `at` of a list read `before` is in the list as it is `now`, by what it says; -1 when it is gone. */
export function stillAt(before: unknown[], at: number, now: unknown[]): number {
  const texts = before.map((item) => JSON.stringify(item))
  // Of several alike, the one as far down among them.
  const nth = texts.slice(0, at).filter((text) => text === texts[at]).length
  return now.flatMap((item, index) => (JSON.stringify(item) === texts[at] ? [index] : []))[nth] ?? -1
}

/** The places a list names, as typed: one on each line, or with `;` or `,` between them. */
export function listed(text: string): string[] {
  const places = text.match(/(?:'(?:[^']|'')*'|[^'\n;；,，])+/g) ?? []
  return places.map((place) => place.trim()).filter(Boolean)
}

/** The cells a list of places names, row by row, each once and with its sheet when it is named; null for more than `most`. */
export function cellsOf(text: string, most: number): string[] | null {
  const cells = new Set<string>()
  for (const place of listed(text)) {
    const at = place.lastIndexOf('!') + 1
    const area = place.slice(at).replaceAll('$', '').toUpperCase()
    const [[top, bottom]] = spansOf(area, true)
    const [[left, right]] = spansOf(area, false)
    if ((bottom - top + 1) * (right - left + 1) > most) return null
    for (let row = top; row <= bottom; row += 1) for (let col = left; col <= right; col += 1) cells.add(`${place.slice(0, at)}${letters(col)}${row + 1}`)
  }
  return cells.size > most ? null : [...cells]
}
