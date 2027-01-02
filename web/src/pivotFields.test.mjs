// What the field panel of a pivot table shows, and the command each thing a person does there runs.
// node --test src/pivotFields.test.mjs
import assert from 'node:assert/strict'
import test from 'node:test'
import { askedItems, boxOf, chosen, dropped, droppedOn, fieldsLike, itemsLike, landsAt, movesOf, shownItems, spelled, ticked, toggled } from './pivotFields.ts'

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

test('ticked twice before the panel shows the first, a field is there once', () => {
  assert.equal(ticked(pivot, { ...field('Amount'), areas: [] }, true), null)
  assert.equal(ticked(pivot, { ...field('Units'), areas: ['values'] }, false), null)
  assert.equal(ticked(pivot, { ...field('Units'), name: 'Gone' }, true), null)
})

test('a drop on a panel that is a step behind goes by the table as it is', () => {
  // Region was dropped on an empty box, which still looks empty as City is dropped there: City goes under it.
  const seen = { ...pivot, rows: [] }
  const now = { ...pivot, rows: [pivot.rows[0]], filters: [] }
  const city = { from: null, field: 'City' }
  assert.deepEqual(droppedOn(now, seen, city, { area: 'rows', gap: 0 }), { command: 'pivot.addField', params: { pivot: 7, field: 'City', area: 'rows' } })
  // Before the field it was let go over, wherever that is now.
  const [, held] = boxOf(pivot, 'rows')
  const more = { ...pivot, rows: [{ ...pivot.rows[0], field: 'Product' }, ...pivot.rows], filters: [] }
  assert.deepEqual(droppedOn(more, pivot, held, { area: 'rows', gap: 0 }), { command: 'pivot.moveField', params: { pivot: 7, field: 'City', from: 'rows', to: 'rows', position: 1 } })
  // One that has left its box meanwhile is not moved again.
  assert.equal(droppedOn(now, pivot, held, { area: 'columns', gap: 0 }), null)
  assert.equal(droppedOn(now, pivot, held, null), null)
  // With nothing between, it is the drop itself.
  for (const gap of [0, 1, 2]) {
    const both = [droppedOn(pivot, pivot, held, { area: 'rows', gap }), dropped(pivot, held, { area: 'rows', gap })]
    assert.deepEqual(both[0], both[1])
  }
})

test('a row of the menu that is so already, or whose field has gone, does nothing', () => {
  const [region, city] = boxOf(pivot, 'rows')
  const [date] = boxOf(pivot, 'columns')
  assert.deepEqual(chosen(pivot, region, { sort: 'desc' }), { command: 'pivot.sort', params: { pivot: 7, field: 'Region', order: 'desc' } })
  assert.equal(chosen(pivot, region, { sort: 'asc' }), null)
  assert.deepEqual(chosen(pivot, date, { group: 'none' }), { command: 'pivot.group', params: { pivot: 7, field: 'Date', by: 'none' } })
  assert.equal(chosen(pivot, date, { group: 'quarters' }), null)
  assert.deepEqual(chosen(pivot, region, { collapse: true }), { command: 'pivot.collapse', params: { pivot: 7, field: 'Region', collapse: true } })
  assert.equal(chosen(pivot, region, { collapse: false }), null, 'nothing is folded')
  const folded = { ...pivot, rows: [{ ...pivot.rows[0], collapsed: ['East'] }, pivot.rows[1]] }
  assert.deepEqual(chosen(folded, region, { collapse: false })?.params, { pivot: 7, field: 'Region', collapse: false })
  assert.deepEqual(chosen(pivot, city, { move: 'up' }), movesOf(pivot, city)[0].step)
  assert.deepEqual(chosen(pivot, region, { remove: true }), { command: 'pivot.removeField', params: { pivot: 7, field: 'Region', area: 'rows' } })
  const without = { ...pivot, rows: [pivot.rows[1]] }
  for (const what of [{ sort: 'desc' }, { move: 'columns' }, { collapse: true }, { remove: true }]) assert.equal(chosen(without, region, what), null)
})

test('a heading of the data whose case was changed is the same field; one renamed is lost', () => {
  const now = spelled({ ...pivot, fields: pivot.fields.map((item) => ({ ...item, name: { Region: 'REGION', Date: 'date', City: 'Town', Product: 'product' }[item.name] ?? item.name })) })
  assert.deepEqual(boxOf(now, 'rows').map(({ source, lost }) => [source, lost]), [['REGION', false], ['City', true]])
  assert.deepEqual(boxOf(now, 'columns').map(({ source, lost }) => [source, lost]), [['date', false]])
  assert.deepEqual(boxOf(now, 'filters').map(({ source, filtered }) => [source, filtered]), [['product', true]])
  assert.deepEqual(boxOf(now, 'values').map(({ label, lost }) => [label, lost]), [['Sum of Amount', false], ['Average of Amount', false]])
  assert.equal(dropped(now, { from: null, field: 'REGION' }, { area: 'rows', gap: 1 }), null, 'it is there')
  // The engine tells other letters than A to Z apart by their case.
  const accents = spelled({ ...pivot, rows: [{ ...pivot.rows[0], field: 'ÉTAT' }], fields: [{ ...pivot.fields[0], name: 'état' }] })
  assert.equal(boxOf(accents, 'rows')[0].lost, true)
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
