// What the ribbon's small windows are filled with: a name's cells, the cell beside a range, a
// reference to another sheet.
import test from 'node:test'
import assert from 'node:assert/strict'
import { absolute, besides, isCell, isRange, nameOn, placed, spansOf } from './answers.ts'

test('the columns and rows of a selection', () => {
  assert.deepEqual(spansOf('B2:C4,E1', false), [[1, 2], [4, 4]])
  assert.deepEqual(spansOf('B2:C4,E1', true), [[1, 3], [0, 0]])
  assert.deepEqual(spansOf('D:B', false), [[1, 3]])
  assert.deepEqual(spansOf('3:5', true), [[2, 4]])
  assert.deepEqual(spansOf('3:5', false), [[0, 16_383]])
})

test('a name holds its cells where they are', () => {
  assert.equal(absolute('B1:B2'), '$B$1:$B$2')
  assert.equal(absolute('$B1'), '$B$1')
  assert.equal(absolute('B:C'), '$B:$C')
  assert.equal(absolute('3:5'), '$3:$5')
})

test('a name of another sheet is written with its sheet', () => {
  assert.equal(nameOn({ name: 'Sales', scope: 'Workbook' }, 'East'), 'Sales')
  assert.equal(nameOn({ name: 'Sales', scope: 'East' }, 'East'), 'Sales')
  assert.equal(nameOn({ name: 'Sales', scope: 'East 2' }, 'West'), "'East 2'!Sales")
})

test('a sparkline goes beside a row and under a column', () => {
  assert.equal(besides('B2:E2'), 'F2')
  assert.equal(besides('B2:B6'), 'B7')
  assert.equal(besides('Z1:Z1'), 'Z2')
  assert.equal(besides('B:B'), '')
})

test('a place names its sheet when that is another one', () => {
  assert.equal(placed('Sheet1', 'B2', 'Sheet1'), 'B2')
  assert.equal(placed('Sheet2', 'B2', 'Sheet1'), 'Sheet2!B2')
  assert.equal(placed("North's Q1", 'B2:C3', 'Sheet1'), "'North''s Q1'!B2:C3")
  assert.equal(placed('Q1', 'B2', 'Sheet1'), "'Q1'!B2", 'a name that reads as a cell is quoted')
})

test('what reads as cells', () => {
  for (const text of ['A1', '$B$2', 'B2:C9', "'Q1 Sales'!B2:C9", 'Sheet2!A1', 'B:D', '2:5']) assert.ok(isRange(text), text)
  for (const text of ['', 'hello there', 'A0', 'Sheet2!', '12', 'B2:']) assert.ok(!isRange(text), text)
  assert.ok(isCell('Sheet2!A1') && !isCell('A1:B2') && !isCell('B:D'))
})
