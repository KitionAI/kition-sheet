// What the field panel of a pivot table shows, and the command each thing a person does there runs.
// node --test src/pivotFields.test.mjs
import assert from 'node:assert/strict'
import test from 'node:test'
import { askedItems, boxOf, dropped, fieldsLike, itemsLike, landsAt, movesOf, shownItems, ticked, toggled } from './pivotFields.ts'

/** What `pivot.fields` answers for rows by Region then City, columns by Quarter and two sums. */
const pivot = {
  id: 7,
  name: 'Pivot table 1',
  sheet: 'Sheet2',
  at: 'A3',
  range: 'A3:E9',
  source: 'Sales!$A$1:$F$49',
  rows: [
    { field: 'Region', sort: 'asc', group: 'none', collapsed: [] },
    { field: 'City', sort: 'asc', group: 'none', collapsed: [] },
  ],
  columns: [{ field: 'Date', sort: 'asc', group: 'quarters', collapsed: [] }],
  values: [
    { field: 'Amount', function: 'sum', name: 'Sum of Amount', showAs: 'normal', numberFormat: null },
    { field: 'Amount', function: 'average', name: 'Average of Amount', showAs: 'normal', numberFormat: null },
  ],
  filters: [
    { field: 'Product', selected: ['Tea'], report: true },
    { field: 'City', selected: ['Oslo'], report: false },
  ],
  layout: 'compact',
  grandTotalsRows: true,
  grandTotalsColumns: true,
  subtotals: 'top',
  style: 'PivotStyleLight16',
  showHeaders: true,
  fields: [
    { name: 'Region', numeric: false, date: false, samples: [], areas: ['rows'] },
    { name: 'City', numeric: false, date: false, samples: [], areas: ['rows'] },
    { name: 'Product', numeric: false, date: false, samples: [], areas: ['filters'] },
    { name: 'Date', numeric: true, date: true, samples: [], areas: ['columns'] },
    { name: 'Units', numeric: true, date: false, samples: [], areas: [] },
    { name: 'Amount', numeric: true, date: false, samples: [], areas: ['values'] },
  ],
}
const field = (name) => pivot.fields.find((item) => item.name === name)
const labels = (area) => boxOf(pivot, area).map((item) => item.label)

test('each box lists its fields in order; a filter of a row field is no report filter', () => {
  assert.deepEqual(labels('rows'), ['Region', 'City'])
  assert.deepEqual(labels('columns'), ['Date'])
  assert.deepEqual(labels('values'), ['Sum of Amount', 'Average of Amount'])
  assert.deepEqual(labels('filters'), ['Product'])
  assert.deepEqual(boxOf(pivot, 'rows').map((item) => item.filtered), [false, true], 'City shows only some of its items')
  assert.deepEqual(boxOf(pivot, 'filters').map((item) => item.filtered), [true])
  const keys = ['filters', 'columns', 'rows', 'values'].flatMap((area) => boxOf(pivot, area).map((item) => item.key))
  assert.equal(new Set(keys).size, keys.length, 'two sums of one field are told apart')
})

test('a field ticked goes where its data fit: numbers to the values, words and dates to the rows', () => {
  assert.deepEqual(ticked(pivot, field('Units'), true), { command: 'pivot.addField', params: { pivot: 7, field: 'Units', area: 'values' } })
  const bare = { ...pivot, rows: [], columns: [], values: [], filters: [], fields: pivot.fields.map((item) => ({ ...item, areas: [] })) }
  assert.deepEqual(ticked(bare, field('Region'), true), { command: 'pivot.addField', params: { pivot: 7, field: 'Region', area: 'rows' } })
  assert.deepEqual(ticked(bare, field('Date'), true), { command: 'pivot.addField', params: { pivot: 7, field: 'Date', area: 'rows' } }, 'a date is a number in the sheet, and a category here')
})

test('a field unticked leaves the table, from every box', () => {
  assert.deepEqual(ticked(pivot, field('Amount'), false), { command: 'pivot.removeField', params: { pivot: 7, field: 'Amount' } })
})

test('dropped from the list, a field is added at its place', () => {
  assert.deepEqual(dropped(pivot, { from: null, field: 'Units' }, { area: 'values', gap: 1 }), { command: 'pivot.addField', params: { pivot: 7, field: 'Units', area: 'values', position: 1 } })
  assert.deepEqual(dropped(pivot, { from: null, field: 'Amount' }, { area: 'values', gap: 2 }), { command: 'pivot.addField', params: { pivot: 7, field: 'Amount', area: 'values', position: 2 } }, 'a field is counted as often as it is put in')
  assert.equal(dropped(pivot, { from: null, field: 'Units' }, null), null, 'let go anywhere else, it does nothing')
})

test('dropped from the list on a box it is in already, a field moves there', () => {
  assert.deepEqual(dropped(pivot, { from: null, field: 'Region' }, { area: 'rows', gap: 2 }), { command: 'pivot.moveField', params: { pivot: 7, field: 'Region', from: 'rows', to: 'rows', position: 1 } })
  assert.equal(dropped(pivot, { from: null, field: 'Region' }, { area: 'rows', gap: 0 }), null, 'it is there')
  assert.deepEqual(dropped(pivot, { from: null, field: 'Region' }, { area: 'columns', gap: 0 }), { command: 'pivot.moveField', params: { pivot: 7, field: 'Region', from: 'rows', to: 'columns', position: 0 } }, 'a field is in the rows or in the columns, and keeps its sorting')
})

test('dropped on another box, a field moves; outside, it leaves', () => {
  const [region, city] = boxOf(pivot, 'rows')
  assert.deepEqual(dropped(pivot, region, { area: 'columns', gap: 0 }), { command: 'pivot.moveField', params: { pivot: 7, field: 'Region', from: 'rows', to: 'columns', position: 0 } })
  assert.deepEqual(dropped(pivot, city, null), { command: 'pivot.removeField', params: { pivot: 7, field: 'City', area: 'rows' } })
  const [, average] = boxOf(pivot, 'values')
  assert.deepEqual(dropped(pivot, average, null), { command: 'pivot.removeField', params: { pivot: 7, field: 'Average of Amount', area: 'values' } }, 'of two sums of a field, the one dragged')
})

test('dropped in its own box, a field changes places; the gaps beside it change nothing', () => {
  const [region, city] = boxOf(pivot, 'rows')
  assert.deepEqual(dropped(pivot, region, { area: 'rows', gap: 2 }), { command: 'pivot.moveField', params: { pivot: 7, field: 'Region', from: 'rows', to: 'rows', position: 1 } }, 'the place is counted without the field itself')
  assert.deepEqual(dropped(pivot, city, { area: 'rows', gap: 0 }), { command: 'pivot.moveField', params: { pivot: 7, field: 'City', from: 'rows', to: 'rows', position: 0 } })
  assert.equal(dropped(pivot, region, { area: 'rows', gap: 0 }), null)
  assert.equal(dropped(pivot, region, { area: 'rows', gap: 1 }), null)
})

test('the menu moves a field one place, to either end, or to another box', () => {
  const [region, city] = boxOf(pivot, 'rows')
  const at = (moves) => Object.fromEntries(moves.map(({ id, step }) => [id, step?.params.position ?? step?.params.to ?? null]))
  assert.deepEqual(at(movesOf(pivot, region)), { up: null, down: 1, filters: 'filters', columns: 'columns', values: 'values' })
  assert.deepEqual(at(movesOf(pivot, city)), { up: 0, down: null, filters: 'filters', columns: 'columns', values: 'values' })
  const [product] = boxOf(pivot, 'filters')
  assert.deepEqual(movesOf(pivot, product).map(({ id }) => id), ['up', 'down', 'columns', 'rows', 'values'])
})

test('the gap a pointer is at: before the first row whose middle is below it', () => {
  const rows = [{ top: 100, bottom: 120 }, { top: 120, bottom: 140 }]
  assert.deepEqual([90, 109, 111, 129, 131, 300].map((y) => landsAt(rows, y)), [0, 0, 1, 1, 2, 2])
  assert.equal(landsAt([], 50), 0)
})

test('the list is searched by any part of a name, whatever its case', () => {
  assert.deepEqual(fieldsLike(pivot.fields, 'it').map((item) => item.name), ['City', 'Units'])
  assert.equal(fieldsLike(pivot.fields, '  ').length, 6)
  assert.deepEqual(fieldsLike(pivot.fields, 'zz'), [])
})

test('a place among the report filters is counted among all the filters the engine keeps', () => {
  const hidden = { ...pivot, filters: [pivot.filters[1], pivot.filters[0], { field: 'Region', selected: null, report: false }] }
  const add = (gap) => dropped(hidden, { from: null, field: 'Units' }, { area: 'filters', gap }).params.position
  assert.equal(add(0), 1, 'before Product, which is after the items City shows')
  assert.equal(add(1), 3)
  const [, city] = boxOf(hidden, 'rows')
  assert.equal(dropped(hidden, city, { area: 'filters', gap: 0 }).params.position, 0, 'its own entry goes first')
})

test('a second value of a field can be put between others, and one moved is known by its heading', () => {
  const [sum] = boxOf(pivot, 'values')
  assert.deepEqual(dropped(pivot, sum, { area: 'values', gap: 2 }), { command: 'pivot.moveField', params: { pivot: 7, field: 'Sum of Amount', from: 'values', to: 'values', position: 1 } })
  assert.deepEqual(dropped(pivot, sum, { area: 'rows', gap: 1 }), { command: 'pivot.moveField', params: { pivot: 7, field: 'Sum of Amount', from: 'values', to: 'rows', position: 1 } })
})

test('a field shows all its items until some are left out; every one ticked is no filter', () => {
  const items = ['East', 'North', 'West']
  assert.deepEqual([...shownItems(items, null)], items)
  assert.deepEqual([...shownItems(items, ['west', 'East', 'Gone'])], ['East', 'West'], 'whatever the case, and without those the data has no more')
  assert.equal(askedItems(items, new Set(items)), null)
  assert.deepEqual(askedItems(items, new Set(['West', 'East'])), ['East', 'West'], 'in their order')
  assert.deepEqual(askedItems(items, new Set()), [])
})

test('the filter window ticks or clears only what the search finds', () => {
  const items = ['East', 'North', 'West']
  assert.deepEqual(itemsLike(items, 'ST'), ['East', 'West'])
  assert.deepEqual(itemsLike(items, ' '), items)
  assert.deepEqual([...toggled(new Set(['North', 'East']), ['East', 'West'], true)].sort(), items)
  assert.deepEqual([...toggled(new Set(items), ['East', 'West'], false)], ['North'])
})
