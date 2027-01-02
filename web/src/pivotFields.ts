/** What the field panel of a pivot table shows, worked out from `pivot.fields`, and the command each thing done there runs. */

export type PivotArea = 'filters' | 'columns' | 'rows' | 'values'
/** The boxes of the panel, in the order they stand. */
export const PIVOT_AREAS: readonly PivotArea[] = ['filters', 'columns', 'rows', 'values']

export type PivotAxisField = { field: string; sort: 'asc' | 'desc' | 'none'; group: 'none' | 'years' | 'quarters' | 'months' | 'days'; collapsed: string[] }
export type PivotValueField = { field: string; function: string; /** Its heading in the table. */ name: string; showAs: string; numberFormat: string | null }
/** `report`: in the filters box; else the items a row or column field shows. */
export type PivotFilterField = { field: string; selected: string[] | null; report: boolean }
export type PivotSourceField = { name: string; numeric: boolean; date: boolean; samples: string[]; areas: PivotArea[] }
/** A pivot table as `pivot.fields` answers it. */
export type Pivot = {
  id: number
  name: string
  sheet: string
  at: string
  range: string | null
  source: string
  rows: PivotAxisField[]
  columns: PivotAxisField[]
  values: PivotValueField[]
  filters: PivotFilterField[]
  layout: 'compact' | 'outline' | 'tabular'
  grandTotalsRows: boolean
  grandTotalsColumns: boolean
  subtotals: 'none' | 'top' | 'bottom'
  style: string
  showHeaders: boolean
  fields: PivotSourceField[]
  /** Why its data cannot be read: the fields are not known then. */
  error?: string
}

export type PivotStep = { command: string; params: Record<string, unknown> }
/** A field in a box. `field` is the name a command takes: of a value, its heading, as one field can be counted in several ways. */
export type PlacedField = { key: string; from: PivotArea; index: number; field: string; source: string; label: string; /** It shows only some of its items. */ filtered: boolean; /** The data have no field of its name any more: the table leaves it out. */ lost: boolean }
/** What is dragged: a field of the list (`from` null), or one in a box. */
export type Dragged = { from: null; field: string } | PlacedField
/** Where it is let go: a box, before its field `gap` (without one, after the last). */
export type DropPlace = { area: PivotArea; gap?: number }

/** Every field the engine keeps in `area`, in its order: with the filters, those of row and column fields too. */
const kept = (pivot: Pivot, area: PivotArea): Array<PivotAxisField | PivotValueField | PivotFilterField> => pivot[area]
const nameIn = (area: PivotArea, held: PivotAxisField | PivotValueField | PivotFilterField) => (area === 'values' ? (held as PivotValueField).name : held.field)

/** A name as the engine compares it: whatever the case of its letters A to Z. */
const plain = (name: string) => name.replace(/[A-Z]+/g, (letters) => letters.toLowerCase())
/** The table with its fields called as its data call them now: a heading whose case was changed is the same field. */
export function spelled(pivot: Pivot): Pivot {
  const names = new Map(pivot.fields.map(({ name }) => [plain(name), name]))
  const now = <Held extends { field: string }>(held: Held[]) => held.map((item) => ({ ...item, field: names.get(plain(item.field)) ?? item.field }))
  return { ...pivot, rows: now(pivot.rows), columns: now(pivot.columns), values: now(pivot.values), filters: now(pivot.filters) }
}

/** The fields a box lists. */
export function boxOf(pivot: Pivot, area: PivotArea): PlacedField[] {
  const held = area === 'filters' ? pivot.filters.filter((filter) => filter.report) : kept(pivot, area)
  return held.map((item, index) => {
    const field = nameIn(area, item)
    const filtered = area !== 'values' && pivot.filters.some((filter) => filter.field === item.field && filter.selected != null)
    const lost = !pivot.fields.some(({ name }) => name === item.field)
    return { key: `${area}:${field}`, from: area, index, field, source: item.field, label: field, filtered, lost }
  })
}

/** A field of the list ticked or unticked: numbers are added up, anything else (and a date) names the rows. Null when it is so already. */
export function ticked(pivot: Pivot, { name }: PivotSourceField, on: boolean): PivotStep | null {
  const field = pivot.fields.find((held) => held.name === name)
  if (!field || field.areas.length > 0 === on) return null
  const params = { pivot: pivot.id, field: name }
  if (!on) return { command: 'pivot.removeField', params }
  return { command: 'pivot.addField', params: { ...params, area: field.numeric && !field.date ? 'values' : 'rows' } }
}

/** What letting go of `dragged` at `place` does (`null`: outside the boxes); null when it changes nothing. */
export function dropped(pivot: Pivot, dragged: Dragged, place: DropPlace | null): PivotStep | null {
  if (!place) return dragged.from ? { command: 'pivot.removeField', params: { pivot: pivot.id, field: dragged.field, area: dragged.from } } : null
  const { area, gap } = place
  // A field is once in the filters, rows and columns together: dragged from the list, the one there is what moves.
  const moved = dragged.from ? dragged : area === 'values' ? null : ((['rows', 'columns', 'filters'] as const).flatMap((from) => boxOf(pivot, from)).find((item) => item.source === dragged.field) ?? null)
  const here = boxOf(pivot, area)
  const stays = moved?.from === area
  if (stays && (gap == null ? moved.index === here.length - 1 : gap === moved.index || gap === moved.index + 1)) return null
  // The engine counts the place after it took the field out of the box, and among all it keeps there.
  const gone = (item: PivotAxisField | PivotValueField | PivotFilterField) => (area === 'values' ? stays && nameIn(area, item) === moved.field : item.field === (moved?.source ?? dragged.field))
  const others = kept(pivot, area).filter((item) => !gone(item))
  const next = gap == null ? undefined : here.slice(gap).find((item) => others.some((other) => nameIn(area, other) === item.field))
  const position = gap == null ? {} : { position: next ? others.findIndex((other) => nameIn(area, other) === next.field) : others.length }
  if (!moved) return { command: 'pivot.addField', params: { pivot: pivot.id, field: dragged.field, area, ...position } }
  return { command: 'pivot.moveField', params: { pivot: pivot.id, field: moved.field, from: moved.from, to: area, ...position } }
}

/** The rows of a field's menu that move it: up and down in its box, then to each other box. */
export function movesOf(pivot: Pivot, item: PlacedField): Array<{ id: 'up' | 'down' | PivotArea; step: PivotStep | null }> {
  const last = boxOf(pivot, item.from).length - 1
  return [
    { id: 'up', step: item.index > 0 ? dropped(pivot, item, { area: item.from, gap: item.index - 1 }) : null },
    { id: 'down', step: item.index < last ? dropped(pivot, item, { area: item.from, gap: item.index + 2 }) : null },
    ...PIVOT_AREAS.filter((area) => area !== item.from).map((area) => ({ id: area, step: dropped(pivot, item, { area }) })),
  ]
}

/** A placed field as the table has it `now`; undefined when it has left its box. */
const placedNow = (now: Pivot, item: PlacedField) => boxOf(now, item.from).find(({ key }) => key === item.key)

/** What a drop made on the panel while that showed `seen` does to the table as it is `now`, a step or more further on. */
export function droppedOn(now: Pivot, seen: Pivot, dragged: Dragged, place: DropPlace | null): PivotStep | null {
  const held = dragged.from ? placedNow(now, dragged) : dragged
  if (!held) return null
  if (!place) return dropped(now, held, null)
  // The gap is the one before the field that was under it; under the last one, and in an empty box, it is the end.
  const next = place.gap == null ? undefined : boxOf(seen, place.area)[place.gap]
  const gap = next ? boxOf(now, place.area).findIndex(({ key }) => key === next.key) : -1
  return dropped(now, held, { area: place.area, ...(gap < 0 ? {} : { gap }) })
}

/** A row of a placed field's menu. */
export type Choice = { move: 'up' | 'down' | PivotArea } | { sort: PivotAxisField['sort'] } | { group: PivotAxisField['group'] } | { collapse: boolean } | { remove: true }
/** What a row of a field's menu does to the table as it is `now`; null when it is so already, or the field has left its box. */
export function chosen(now: Pivot, item: PlacedField, what: Choice): PivotStep | null {
  const held = placedNow(now, item)
  if (!held) return null
  const params = { pivot: now.id, field: held.field }
  if ('remove' in what) return { command: 'pivot.removeField', params: { ...params, area: held.from } }
  if ('move' in what) return movesOf(now, held).find(({ id }) => id === what.move)?.step ?? null
  const axis = held.from === 'rows' || held.from === 'columns' ? now[held.from][held.index] : undefined
  if (!axis) return null
  if ('sort' in what) return axis.sort === what.sort ? null : { command: 'pivot.sort', params: { ...params, order: what.sort } }
  if ('group' in what) return axis.group === what.group ? null : { command: 'pivot.group', params: { ...params, by: what.group } }
  return what.collapse || axis.collapsed.length ? { command: 'pivot.collapse', params: { ...params, collapse: what.collapse } } : null
}

/** The gap `y` is at among rows drawn one under another: before the first whose middle is below it. */
export const landsAt = (rows: Array<{ top: number; bottom: number }>, y: number) => rows.filter((row) => (row.top + row.bottom) / 2 < y).length

/** The fields whose name has `typed` in it. */
export function fieldsLike(fields: PivotSourceField[], typed: string): PivotSourceField[] {
  const part = typed.trim().toLocaleLowerCase()
  return part ? fields.filter((field) => field.name.toLocaleLowerCase().includes(part)) : fields
}

/** The items a field shows, of all it has: those its filter names, whatever their case; all of them without one. */
export function shownItems(items: string[], selected: string[] | null): Set<string> {
  if (!selected) return new Set(items)
  const named = new Set(selected.map((item) => item.toLowerCase()))
  return new Set(items.filter((item) => named.has(item.toLowerCase())))
}
/** What `pivot.filter` is asked for with these ticked: `null`, no filter, with every one. */
export const askedItems = (items: string[], ticks: ReadonlySet<string>): string[] | null => (items.every((item) => ticks.has(item)) ? null : items.filter((item) => ticks.has(item)))
/** The items with `typed` in them. */
export function itemsLike(items: string[], typed: string): string[] {
  const part = typed.trim().toLocaleLowerCase()
  return part ? items.filter((item) => item.toLocaleLowerCase().includes(part)) : items
}
/** The ticks with `items` ticked or cleared, the others as they were. */
export function toggled(ticks: ReadonlySet<string>, items: string[], on: boolean): Set<string> {
  const next = new Set(ticks)
  for (const item of items) if (on) next.add(item)
  else next.delete(item)
  return next
}
