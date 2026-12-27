/**
 * What a filter button's list ticks, and what OK asks `data.filterBy` for. The engine tells a date
 * that shows the same text as another value (12/01 of two years, or a text 12/01) apart by its `date`:
 * each has its own tick, and the ticked dates are asked for by date, since their text names others too.
 */

/** One value of the list, as `data.filterValues` answers it. */
export type FilterValue = { text: string; count: number; checked: boolean; date?: string }
/** The list, its blanks, and how many rows hold values that are not in the list. */
export type FilterValues = { values: FilterValue[]; blanks: { count: number; checked: boolean } | null; unlisted?: number }

/** What a tick stands for: a date, or a text. */
export const keyOf = (value: FilterValue): string => (value.date ? `date ${value.date}` : `text ${value.text}`)

/** What tells the value from another of the same text, for the person to read; `null` for one that needs none. */
export const toldApart = (value: FilterValue): string | null => value.date?.replace('T', ' ') ?? null

/** The ticks the list opens with: the values that show. */
export const tickedAsRead = (column: FilterValues): Set<string> => new Set(column.values.filter((value) => value.checked).map(keyOf))

/** The values whose text, or whose date, holds `search`. */
export function found(column: FilterValues, search: string): FilterValue[] {
  const q = search.trim().toLowerCase()
  return q ? column.values.filter((value) => value.text.toLowerCase().includes(q) || toldApart(value)?.includes(q)) : column.values
}

/**
 * The parameters OK gives `data.filterBy`: the ticked values among those `search` finds; `null` when
 * nothing was ticked or searched, so that the condition the column has (a period, a comparison) stays.
 */
export function chosen(column: FilterValues, ticked: ReadonlySet<string>, blanks: boolean, search: string): Record<string, unknown> | null {
  const searching = search.trim() !== ''
  const asRead = column.values.every((value) => value.checked === ticked.has(keyOf(value))) && (column.blanks == null || column.blanks.checked === blanks)
  if (!searching && asRead) return null
  const shown = found(column, search).filter((value) => ticked.has(keyOf(value)))
  if (!searching && shown.length === column.values.length && (column.blanks == null || blanks)) return { clear: true }
  const values = shown.filter((value) => !value.date).map((value) => value.text)
  const dates = shown.flatMap((value) => value.date ?? [])
  const withBlanks = column.blanks != null && blanks && !searching
  // Beside dates, a text that one of them shows is only the text's own, also where no date is ticked.
  const byDate = dates.length > 0 || column.values.some((value) => value.date && values.includes(value.text))
  return byDate ? { criterion: { kind: 'dates', dates, values, blanks: withBlanks } } : { values, blanks: withBlanks }
}
