// What a filter button's list ticks, and what OK asks for.
import test from 'node:test'
import assert from 'node:assert/strict'
import { chosen, found, keyOf, tickedAsRead, toldApart } from './filterChoices.ts'

const value = (text, checked, date) => ({ text, count: 1, checked, ...(date ? { date } : {}) })
/** 12/01 of two years, of which a period shows one, a day of its own text and an empty cell. */
const days = () => ({
  values: [value('12/01', false, '2025-12-01'), value('11/03', false), value('12/01', true, '2026-12-01')],
  blanks: { count: 1, checked: false },
})
const without = (ticked, ...keys) => new Set([...ticked].filter((key) => !keys.includes(key)))

test('two dates that show the same text have their own ticks', () => {
  const column = days()
  assert.deepEqual([...tickedAsRead(column)], ['date 2026-12-01'])
  assert.equal(new Set(column.values.map(keyOf)).size, 3)
  assert.deepEqual(column.values.map(toldApart), ['2025-12-01', null, '2026-12-01'])
  assert.equal(toldApart(value('12/01', true, '2025-12-01T14:30:00')), '2025-12-01 14:30:00')
  // The search finds a date by what tells it apart too.
  assert.deepEqual(found(column, '2025').map(toldApart), ['2025-12-01'])
  assert.equal(found(column, '12/01').length, 2)
})

test('OK without a tick or a search changes nothing', () => {
  const column = days()
  assert.equal(chosen(column, tickedAsRead(column), false, ''), null)
  // Nor does a tick that is taken back.
  assert.equal(chosen(column, without(new Set([...tickedAsRead(column), 'text 11/03']), 'text 11/03'), false, ' '), null)
})

test('a date is asked for by its date, since its text names two', () => {
  const column = days()
  assert.deepEqual(chosen(column, new Set(['date 2025-12-01', 'text 11/03']), true, ''), {
    criterion: { kind: 'dates', dates: ['2025-12-01'], values: ['11/03'], blanks: true },
  })
  assert.deepEqual(chosen(column, new Set(['text 11/03']), false, ''), { values: ['11/03'], blanks: false })
})

test('a text that a date shows too is asked for beside the dates, and is none of them', () => {
  const column = { values: [...days().values, value('12/01', false)], blanks: null }
  assert.equal(new Set(column.values.map(keyOf)).size, 4)
  assert.deepEqual(chosen(column, new Set(['text 12/01', 'date 2026-12-01']), false, ''), {
    criterion: { kind: 'dates', dates: ['2026-12-01'], values: ['12/01'], blanks: false },
  })
  assert.deepEqual(chosen(column, new Set(['text 12/01']), false, ''), { criterion: { kind: 'dates', dates: [], values: ['12/01'], blanks: false } })
  assert.deepEqual(chosen(column, new Set(['text 11/03']), false, ''), { values: ['11/03'], blanks: false })
})

test('every tick is no condition, and a search asks for the ticked values it finds', () => {
  const column = days()
  const all = new Set(column.values.map(keyOf))
  assert.deepEqual(chosen(column, all, true, ''), { clear: true })
  assert.deepEqual(chosen(column, all, false, ''), { criterion: { kind: 'dates', dates: ['2025-12-01', '2026-12-01'], values: ['11/03'], blanks: false } })
  assert.deepEqual(chosen(column, all, true, '11/'), { values: ['11/03'], blanks: false })
})
