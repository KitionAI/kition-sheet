// What the ribbon's small windows are filled with: a name's cells, the cell beside a range, a
// reference to another sheet.
import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { CATALOGS } from '../strings.ts'
import { ruleText } from './ruleText.ts'
import { absolute, besides, cellsOf, firstCell, isCell, isRange, listed, nameOn, placed, sameCells, spansOf, stillAt, within } from './answers.ts'

test('the columns and rows of a selection', () => {
  assert.deepEqual(spansOf('B2:C4,E1', false), [[1, 2], [4, 4]])
  assert.deepEqual(spansOf('B2:C4,E1', true), [[1, 3], [0, 0]])
  assert.deepEqual(spansOf('D:B', false), [[1, 3]])
  assert.deepEqual(spansOf('3:5', true), [[2, 4]])
  assert.deepEqual(spansOf('3:5', false), [[0, 16_383]])
})

test('the first cell of a range, of whole columns and rows too', () => {
  for (const [range, cell] of [['B2:C9', 'B2'], ['$B$2:$C$9', 'B2'], ['C9:B2', 'B2'], ['A:A', 'A1'], ['C:D', 'C1'], ['3:3', 'A3'], ["'Q1 Sales'!C:D", "'Q1 Sales'!C1"], ['Data!3:5', 'Data!A3']]) assert.equal(firstCell(range), cell, range)
})

test('a row of a list is found again where it is now, or not at all', () => {
  const rule = (range, kind) => ({ ranges: [range], rule: { kind } })
  const before = [rule('A1:A3', 'blanks'), rule('B1', 'errors'), rule('A1:A3', 'blanks')]
  const [first, second, third] = before
  assert.deepEqual([0, 1, 2].map((at) => stillAt(before, at, before)), [0, 1, 2], 'two alike are told apart by their order')
  assert.equal(stillAt(before, 1, [rule('C1', 'top'), first, second, third]), 2, 'another was added over it')
  assert.equal(stillAt(before, 1, [first, rule('B2', 'errors'), third]), -1, 'it has other cells now')
  assert.equal(stillAt(before, 2, [first, second]), -1, 'one of the two alike is gone')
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

test('a list of places, one on a line or with a comma or a semicolon between them', () => {
  assert.deepEqual(listed("North!A1:C9\n 'East, West'!A1:C9 ;B2，C3\n\n"), ['North!A1:C9', "'East, West'!A1:C9", 'B2', 'C3'])
  assert.deepEqual(listed(''), [])
})

test('the cells a scenario changes, one by one', () => {
  assert.deepEqual(cellsOf('B2:C3', 32), ['B2', 'C2', 'B3', 'C3'])
  assert.deepEqual(cellsOf('$b$2, Plan!D1:D2, B2', 32), ['B2', 'Plan!D1', 'Plan!D2'])
  assert.equal(cellsOf('A1:A33', 32), null, 'more than a scenario keeps')
  assert.equal(cellsOf('B:B', 32), null)
})

test('a conditional formatting rule is told in the words of its menu', () => {
  const t = (key, params = {}) => CATALOGS['en-US'][key].replace(/\{(\w+)\}/g, (_, name) => String(params[name]))
  for (const [rule, text] of [
    [{ kind: 'cellValue', operator: 'greaterThan', value: '100' }, 'Greater than 100'],
    [{ kind: 'cellValue', operator: 'between', value: '1', secondValue: '=B1' }, 'Between 1 and =B1'],
    [{ kind: 'containsText', text: 'late' }, 'Text contains “late”'],
    [{ kind: 'top', count: 10 }, 'Top 10'],
    [{ kind: 'top', count: 0.1, percent: true, bottom: true }, 'Bottom 10%'],
    [{ kind: 'aboveAverage', below: true, equal: true }, 'Equal to or below average'],
    [{ kind: 'aboveAverage', standardDeviations: 2 }, '2 standard deviations above average'],
    [{ kind: 'timePeriod', period: 'last7Days' }, 'Date: Last 7 Days'],
    [{ kind: 'expression', formula: '=A1>B1' }, 'Formula: =A1>B1'],
    [{ kind: 'dataBar' }, 'Data bars'],
    [{ kind: 'aKindToCome' }, 'Another rule'],
  ]) assert.equal(ruleText(rule, t), text)
})

test('every theme the engine has is named in each language', () => {
  const source = readFileSync(new URL('../../../crates/engine/engine/src/cmd/view.rs', import.meta.url), 'utf8')
  const themes = [...source.matchAll(/^\s+\("(\w+)", \[0x/gm)].map(([, name]) => name)
  assert.ok(themes.length > 3)
  for (const [locale, catalog] of Object.entries(CATALOGS)) for (const name of themes) assert.ok(catalog[`theme:${name}`], `${name} in ${locale}`)
  assert.ok(themes.every((name) => /^[\u4e00-\u9fff]+$/.test(CATALOGS['zh-CN'][`theme:${name}`])))
})

test('a selection is within the cells of a rule', () => {
  for (const [selection, ranges] of [['B2', 'A1:C3'], ['B2:B3', 'A1:A9,B1:B9'], ['A2,B5:B6', 'A1:A9,B1:B9'], ['B5', 'B:B'], ['C3:C4', '3:4'], ['B:C', 'A:D']]) assert.ok(within(selection, ranges), `${selection} in ${ranges}`)
  for (const [selection, ranges] of [['C4', 'A1:C3'], ['A2:B2', 'A1:A9,B1:B9'], ['A2,C5', 'A1:A9,B1:B9'], ['B:B', 'B1:B9'], ['AA1', 'A1:B3']]) assert.ok(!within(selection, ranges), `${selection} not in ${ranges}`)
})

test('the cells a chart shows, written another way, are the same cells', () => {
  assert.ok(sameCells('Plotted!A1:C3', 'plotted!$a$1:$c$3'))
  assert.ok(sameCells("'Plotted'!A1:C3", 'Plotted!A1:C3') && sameCells("'Q1 Sales'!A1:A4", "'Q1 Sales'!A1:A4"))
  assert.ok(!sameCells('Plotted!A1:C3', 'Plotted!A1:C4') && !sameCells('One!B2:B3', 'Two!B2:B3'))
})

test('every function the engine has is described in Chinese', () => {
  const engine = (path) => readFileSync(new URL(`../../../crates/engine/${path}`, import.meta.url), 'utf8')
  const own = ['database', 'date', 'dynamic', 'engineering', 'financial', 'info', 'lookup', 'math', 'stat', 'text'].flatMap((file) => [...engine(`functions/src/${file}.rs`).matchAll(/f!\(\s*"([A-Z][A-Z0-9.]*)"/g)])
  const commands = engine('engine/src/cmd/formulas.rs')
  const names = [...own, ...commands.slice(commands.indexOf('let specials')).matchAll(/\(\s*"([A-Z][A-Z0-9.]*)",\s*"\w+",\s*"[A-Z]/g)].map(([, name]) => name)
  assert.ok(names.length > 450, `${names.length} functions are found`)
  assert.deepEqual(names.filter((name) => !/[\u4e00-\u9fff]/.test(CATALOGS['zh-CN'][`fn:${name}`] ?? '')), [])
})
