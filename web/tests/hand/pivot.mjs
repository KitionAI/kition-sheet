// A pivot table made and changed by hand: Insert › Pivot table, then the field panel beside the grid, where a field is
// dragged into a box, ticked, or moved with its menu; value settings, a field's filter, the two ribbon tabs that come
// with the table; undone a step at a time, saved, opened again and changed there. Then the same with the keyboard.
// A person's clicks, drags and keys; the workbook's cells read back and worked out here from the data.
// node tests/hand/pivot.mjs [chromium|webkit] [segment…]
import assert from 'node:assert/strict'
import { open, segments } from './harness.mjs'

const REGIONS = ['East', 'North', 'South', 'West']
const QUARTERS = ['Q1', 'Q2', 'Q3']
/** The data: 48 sales. 46001 is a day of December 2025. */
const SALES = Array.from({ length: 48 }, (_, index) => ({ region: ['North', 'South', 'East', 'West'][index % 4], quarter: QUARTERS[index % 3], day: 46001 + 30 * (index % 12), amount: 100 + index * 7 }))
const sum = (sales) => sales.reduce((total, { amount }) => total + amount, 0)
const mean = (sales) => sum(sales) / sales.length
const of = (region, quarter) => SALES.filter((sale) => (region == null || sale.region === region) && (quarter == null || sale.quarter === quarter))

const T = (e, id) => e.kit.getByTestId(id)
const box = (e, area) => T(e, `sheet-pivot-box-${area}`)
const placed = (e, area) => box(e, area).locator('[data-pivot-item]').evaluateAll((rows) => rows.map((row) => row.dataset.pivotItem))
const shown = (e, id, there = true) => e.until(async () => (await T(e, id).count()) > 0 === there, 60)
const middle = async (locator) => {
  await locator.scrollIntoViewIfNeeded()
  const at = await locator.boundingBox()
  return { x: at.x + at.width / 2, y: at.y + at.height / 2 }
}
/** Waits until the box lists these fields. */
const holds = async (e, area, fields) => {
  await e.until(async () => JSON.stringify(await placed(e, area)) === JSON.stringify(fields), 60)
  assert.deepEqual(await placed(e, area), fields, `${area} (${await e.kit.locator('.kui-toast').allInnerTexts()})`)
}
/** Waits until the cells from `at` on hold `rows` (a number: as good as equal). */
const reads = async (e, at, rows) => {
  const [, letter, first] = /^([A-Z])(\d+)$/.exec(at)
  const names = rows.map((row, down) => row.map((_, across) => `${String.fromCharCode(letter.charCodeAt(0) + across)}${Number(first) + down}`))
  const cells = async () => {
    const flat = (await e.agent(names.flat().map((cell) => ({ command: 'cell.get', params: { cell } })))).map((found) => found?.value ?? null)
    return names.map((row) => row.map(() => flat.shift()))
  }
  const same = (one, other) => (typeof one === 'number' && typeof other === 'number' ? Math.abs(one - other) < 1e-6 : one === other)
  const right = (found) => rows.every((row, down) => row.every((value, across) => same(value, found[down][across])))
  await e.until(async () => right(await cells()), 50)
  const found = await cells()
  assert(right(found), `from ${at}: ${JSON.stringify(found)}, not ${JSON.stringify(rows)}`)
}
/** Region down, quarter across, `of` each, with both totals, as the table has them from `A4`. */
const table = (made) => [
  ['Row Labels', ...QUARTERS, 'Grand Total'],
  ...REGIONS.map((region) => [region, ...QUARTERS.map((quarter) => made(of(region, quarter))), made(of(region))]),
  ['Grand Total', ...QUARTERS.map((quarter) => made(of(null, quarter))), made(SALES)],
]
/** Drags with the mouse, in steps as a hand does. */
const drag = async (e, from, to) => {
  const start = await middle(from)
  await e.page.mouse.move(start.x, start.y)
  await e.page.mouse.down()
  const end = typeof to.boundingBox === 'function' ? await middle(to) : to
  await e.page.mouse.move(start.x + 8, start.y + 6, { steps: 2 })
  await e.page.mouse.move(end.x, end.y, { steps: 6 })
  await e.page.mouse.up()
}
const field = (e, name) => T(e, `sheet-pivot-field-${name}`)
const item = (e, key) => T(e, `sheet-pivot-item-${key}`)
/** Opens a placed field's menu and chooses one of its rows. */
const choose = async (e, key, ...rows) => {
  await item(e, key).click()
  for (const row of rows) await T(e, `sheet-pivot-item-${key}-${row}`).click()
}
/** The workbook's revision: another after every change. */
const revision = (e) => e.page.evaluate(async () => (await window.devHost.connection().ai.inspect({ origin: 'system' })).revision)
const undo = (e) => T(e, 'sheet-undo').click()

/** A sheet of the sales, named `name`, with one of its cells selected. */
async function sales(e, name) {
  await e.agent([
    { command: 'sheet.insert', params: { name } },
    { command: 'sheet.activate', params: { sheet: name } },
    { command: 'range.setValues', params: { range: 'A1', values: [['Region', 'Quarter', 'Day', 'Amount'], ...SALES.map(({ region, quarter, day, amount }) => [region, quarter, day, amount])] } },
    { command: 'format.set', params: { range: 'C2:C49', style: { numberFormat: 'yyyy-mm-dd' } } },
  ])
  await T(e, `sheet-tab-${name}`).click()
  assert(await e.until(async () => (await e.details()).sheet === name, 40))
  await e.click('B3')
}
/** Insert › Pivot table, on a new sheet, as the window proposes. */
async function create(e, name) {
  await sales(e, name)
  await T(e, 'ribbon-tab-insert').click()
  await e.kit.locator('.kui-ribbon-body [data-testid="sheet-cmd-pivot.insert"]').click()
  assert(await shown(e, 'sheet-pivot-insert'), 'Pivot table opens its window')
  assert.equal(await T(e, 'sheet-pivot-insert-source').inputValue(), `${name}!A1:D49`, 'the data round the selected cell')
  await T(e, 'sheet-pivot-insert-ok').click()
  assert(await shown(e, 'sheet-pivot-list'), 'the field panel opens beside the grid')
}
/** A table made as `create`, with its fields in place. */
async function made(e, name, { rows = ['Region'], columns = ['Quarter'], values = ['Amount'] } = {}) {
  await create(e, name)
  const { id } = (await e.details()).pivotInfo
  await e.agent(Object.entries({ rows, columns, values }).flatMap(([area, fields]) => fields.map((held) => ({ command: 'pivot.addField', params: { pivot: id, field: held, area } }))))
  await holds(e, 'rows', rows)
}

const list = [
  ['by-mouse', async (e) => {
    await create(e, 'Sales')
    await drag(e, field(e, 'Region'), box(e, 'rows'))
    await holds(e, 'rows', ['Region'])
    await drag(e, field(e, 'Quarter'), box(e, 'columns'))
    await holds(e, 'columns', ['Quarter'])
    await drag(e, field(e, 'Amount'), box(e, 'values'))
    await holds(e, 'values', ['Sum of Amount'])
    await reads(e, 'A4', table(sum))
    assert(await T(e, 'sheet-pivot-tick-Region').isChecked(), 'a field in use is ticked')
    // Sum → average, in the value's settings.
    await choose(e, 'values:Sum of Amount', 'settings')
    assert(await shown(e, 'sheet-pivot-value'))
    await T(e, 'sheet-pivot-value-function').selectOption('average')
    await T(e, 'sheet-pivot-value-ok').click()
    await holds(e, 'values', ['Average of Amount'])
    await reads(e, 'A4', table(mean))
    // Each was one step.
    await undo(e)
    await holds(e, 'values', ['Sum of Amount'])
    await reads(e, 'A4', table(sum))
    await undo(e)
    await holds(e, 'values', [])
    await T(e, 'sheet-redo').click()
    await holds(e, 'values', ['Sum of Amount'])
    // Saved, opened again, and changed there: the table is still one.
    await T(e, 'sheet-save').click()
    assert(await e.until(async () => (await e.page.evaluate(() => window.devHost.files.get('Sample.xlsx')?.version ?? 0)) > e.saved, 100), 'the workbook is saved')
    await e.page.evaluate(async () => {
      const { bytes } = window.devHost.files.get('Sample.xlsx')
      document.getElementById('status').textContent = ''
      await window.devHost.open('Again.xlsx', bytes.slice(0))
    })
    await e.page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 60_000 })
    await e.until(async () => (await e.details()).sheet != null, 60)
    if (!(await e.details()).pivotInfo) await e.click('A5')
    assert(await shown(e, 'sheet-pivot-list'), 'the panel is there in the workbook opened again')
    await holds(e, 'rows', ['Region'])
    await reads(e, 'A4', table(sum))
    await drag(e, item(e, 'columns:Quarter'), box(e, 'rows'))
    await holds(e, 'columns', [])
    await holds(e, 'rows', ['Region', 'Quarter'])
  }],
  ['by-keyboard', async (e) => {
    await sales(e, 'Keys')
    await T(e, 'ribbon-tab-insert').focus()
    await e.page.keyboard.press('Enter')
    await e.kit.locator('.kui-ribbon-body [data-testid="sheet-cmd-pivot.insert"]').focus()
    await e.page.keyboard.press('Enter')
    assert(await shown(e, 'sheet-pivot-insert'))
    await e.page.keyboard.press('Enter')
    assert(await shown(e, 'sheet-pivot-list'))
    // From the search on, Tab and Space: a text goes to the rows, a number is added up.
    await T(e, 'sheet-pivot-search').focus()
    const step = process.platform === 'darwin' && e.which === 'webkit' ? 'Alt+Tab' : 'Tab'
    const held = () => e.frame().evaluate(() => document.activeElement?.closest('[data-testid]')?.dataset.testid)
    const reach = async (id) => {
      for (let index = 0; index < 30; index += 1) {
        await e.page.keyboard.press(step)
        if ((await held()) === id) return
      }
      assert.fail(`${id} is not reached with Tab`)
    }
    await reach('sheet-pivot-tick-Region')
    await e.page.keyboard.press('Space')
    await holds(e, 'rows', ['Region'])
    await reach('sheet-pivot-tick-Amount')
    await e.page.keyboard.press('Space')
    await holds(e, 'values', ['Sum of Amount'])
    await reads(e, 'A3', [['Row Labels', 'Sum of Amount'], ...REGIONS.map((region) => [region, sum(of(region))]), ['Grand Total', sum(SALES)]])
    // The field's menu: Region from the rows to the columns.
    await reach('sheet-pivot-item-rows:Region')
    await e.page.keyboard.press('Enter')
    assert(await shown(e, 'sheet-pivot-item-rows:Region-menu'))
    // (Up and Down are grey, so the first row is Move to Filters, the next Move to Columns.)
    await e.page.keyboard.press('ArrowDown')
    await e.page.keyboard.press('Enter')
    await holds(e, 'columns', ['Region'])
    await holds(e, 'rows', [])
    await e.until(async () => (await held()) === 'sheet-pivot-item-columns:Region', 20)
    assert.equal(await held(), 'sheet-pivot-item-columns:Region', 'the keyboard goes along with the field')
    // Undo from within the panel, and Escape back to the grid, where the arrows move the cell again.
    await reach('sheet-pivot-add-rows')
    await e.page.keyboard.press('ControlOrMeta+z')
    await holds(e, 'rows', ['Region'])
    const { active } = await e.details()
    await e.page.keyboard.press('ArrowDown')
    assert.equal((await e.details()).active, active, 'an arrow pressed in the panel moves no cell')
    await e.page.keyboard.press('Escape')
    await e.wait(100)
    await e.page.keyboard.press('ArrowDown')
    assert(await e.until(async () => (await e.details()).active !== active, 20))
  }],
  ['moves', async (e) => {
    await made(e, 'Moves', { rows: ['Region', 'Quarter'], columns: [], values: ['Amount'] })
    // Within a box: the second over the first.
    const first = await item(e, 'rows:Region').boundingBox()
    await drag(e, item(e, 'rows:Quarter'), { x: first.x + 20, y: first.y + 2 })
    await holds(e, 'rows', ['Quarter', 'Region'])
    await choose(e, 'rows:Quarter', 'down')
    await holds(e, 'rows', ['Region', 'Quarter'])
    // A drag given up, and one let go where it was, change nothing and leave no step behind.
    const steps = await revision(e)
    assert(steps > 0)
    const start = await middle(item(e, 'rows:Quarter'))
    await e.page.mouse.move(start.x, start.y)
    await e.page.mouse.down()
    await e.page.mouse.move(start.x - 300, start.y - 60, { steps: 4 })
    await e.page.keyboard.press('Escape')
    await e.page.mouse.up()
    await drag(e, item(e, 'rows:Quarter'), { x: start.x + 12, y: start.y + 3 })
    await e.wait(300)
    await holds(e, 'rows', ['Region', 'Quarter'])
    assert.equal(await revision(e), steps)
    assert.equal(await e.kit.locator('[role=menu]:visible').count(), 0, 'the end of a drag opens no menu')
    // Out of the boxes: out of the table. Unticked: out of it everywhere.
    await drag(e, item(e, 'rows:Quarter'), await e.cellPoint('F12'))
    await holds(e, 'rows', ['Region'])
    await field(e, 'Amount').locator('input').click()
    await holds(e, 'values', [])
  }],
  ['filter', async (e) => {
    await made(e, 'Filtered', { columns: [] })
    await choose(e, 'rows:Region', 'filter')
    assert(await shown(e, 'sheet-pivot-filter-item-North'))
    await T(e, 'sheet-pivot-filter-all').click()
    assert(await T(e, 'sheet-pivot-filter-ok').isDisabled(), 'a table shows one item at least')
    await T(e, 'sheet-pivot-filter-search').fill('th')
    await T(e, 'sheet-pivot-filter-all').click()
    await T(e, 'sheet-pivot-filter-ok').click()
    assert(await shown(e, 'sheet-pivot-filter', false))
    const kept = ['North', 'South']
    await reads(e, 'A3', [['Row Labels', 'Sum of Amount'], ...kept.map((region) => [region, sum(of(region))]), ['Grand Total', kept.reduce((total, region) => total + sum(of(region)), 0)], [null, null]])
    assert.equal(await item(e, 'rows:Region').getByRole('img', { name: 'Filtered' }).count(), 1)
    // Opened again it has the two ticked; all of them is no filter.
    await choose(e, 'rows:Region', 'filter')
    await shown(e, 'sheet-pivot-filter-item-North')
    assert.deepEqual(await Promise.all(REGIONS.map((region) => T(e, `sheet-pivot-filter-item-${region}`).isChecked())), [false, true, true, false])
    // As it was opened, OK changes nothing; nor does the sorting it has already.
    const before = await revision(e)
    await T(e, 'sheet-pivot-filter-ok').click()
    assert(await shown(e, 'sheet-pivot-filter', false))
    await choose(e, 'rows:Region', 'sort-asc')
    await e.wait(300)
    assert.equal(await revision(e), before)
    await choose(e, 'rows:Region', 'filter')
    await shown(e, 'sheet-pivot-filter-item-North')
    await T(e, 'sheet-pivot-filter-all').click()
    await T(e, 'sheet-pivot-filter-ok').click()
    await reads(e, 'A8', [['Grand Total', sum(SALES)]])
    // In the filters box a field shows the items it showed in the rows.
    await choose(e, 'rows:Region', 'filter')
    assert(await shown(e, 'sheet-pivot-filter-item-West'))
    for (const region of ['East', 'North', 'South']) await T(e, `sheet-pivot-filter-item-${region}`).click()
    await T(e, 'sheet-pivot-filter-ok').click()
    await reads(e, 'A4', [['West', sum(of('West'))]])
    await choose(e, 'rows:Region', 'filters')
    await holds(e, 'filters', ['Region'])
    await reads(e, 'A1', [['Region', 'West'], [null, null], ['Sum of Amount', null], [sum(of('West')), null]])
  }],
  ['dates', async (e) => {
    await made(e, 'Dates', { rows: ['Day'], columns: [] })
    await choose(e, 'rows:Day', 'group', 'group-years')
    const year = (day) => (day < 46023 ? '2025' : '2026')
    const total = (wanted) => sum(SALES.filter(({ day }) => year(day) === wanted))
    await reads(e, 'B4', [[total('2025')], [total('2026')], [sum(SALES)]])
    // A year left out, then the months: every month is there, and ticked in the filter.
    await choose(e, 'rows:Day', 'filter')
    await T(e, 'sheet-pivot-filter-item-2025').click()
    await T(e, 'sheet-pivot-filter-ok').click()
    await reads(e, 'A4', [['2026', total('2026')], ['Grand Total', total('2026')]])
    await choose(e, 'rows:Day', 'group', 'group-months')
    await reads(e, 'A4', [['Jan']])
    assert.equal(await item(e, 'rows:Day').getByRole('img', { name: 'Filtered' }).count(), 0)
    await choose(e, 'rows:Day', 'filter')
    assert(await shown(e, 'sheet-pivot-filter-item-Jan'))
    assert(await T(e, 'sheet-pivot-filter-all').isChecked())
    await T(e, 'sheet-pivot-filter-cancel').click()
  }],
  ['quick', async (e) => {
    // Pressed again before the panel shows the first: each goes by what the one before it left.
    await create(e, 'Quick')
    await e.frame().evaluate(() => {
      for (const name of ['Amount', 'Amount', 'Region', 'Quarter', 'Region']) document.querySelector(`[data-testid="sheet-pivot-field-${name}"] input`).click()
    })
    await holds(e, 'rows', ['Region', 'Quarter'])
    await holds(e, 'values', ['Sum of Amount'])
    await e.wait(300)
    await holds(e, 'rows', ['Region', 'Quarter'])
    await holds(e, 'values', ['Sum of Amount'])
    for (const fields of [['Region'], [], []]) {
      await undo(e)
      await holds(e, 'rows', fields)
    }
    await holds(e, 'values', [])
  }],
  ['lost', async (e) => {
    // A heading of the data gets another name: the field stands in its box crossed out, and can only leave.
    await made(e, 'Lost')
    const { id } = (await e.details()).pivotInfo
    const rename = (cell, name) => e.agent([{ command: 'cell.set', params: { cell: `Lost!${cell}`, input: name } }, { command: 'pivot.refresh', params: { pivot: id } }])
    await rename('A1', 'REGION')
    await holds(e, 'rows', ['REGION'])
    await rename('A1', 'Area')
    await shown(e, 'sheet-pivot-field-Area')
    assert.match(await item(e, 'rows:Region').getAttribute('title'), /no longer has a field “Region”/)
    await item(e, 'rows:Region').click()
    assert(await shown(e, 'sheet-pivot-item-rows:Region-lost'))
    assert.equal(await T(e, 'sheet-pivot-item-rows:Region-filter').count(), 0)
    await T(e, 'sheet-pivot-item-rows:Region-remove').click()
    await holds(e, 'rows', [])
    await field(e, 'Area').locator('input').click()
    await holds(e, 'rows', ['Area'])
    await reads(e, 'A4', table(sum))
    // A heading is taken away: the data is no list any more, and the table is given other cells from the panel.
    await e.agent([{ command: 'cell.set', params: { cell: 'Lost!B1', input: '' } }])
    await e.click('A6')
    assert(await shown(e, 'sheet-pivot-lost'))
    await T(e, 'sheet-pivot-lost').getByRole('button').click()
    assert(await shown(e, 'sheet-pivot-source'))
    await T(e, 'sheet-pivot-source-source').fill('Lost!C1:D49')
    await T(e, 'sheet-pivot-source-ok').click()
    assert(await shown(e, 'sheet-pivot-list'), 'its fields are back')
    await holds(e, 'rows', [])
    await reads(e, 'A3', [['Sum of Amount'], [sum(SALES)]])
  }],
  ['tabs', async (e) => {
    await made(e, 'Tabs')
    const tab = (id) => e.kit.getByTestId(`ribbon-tab-${id}`)
    await tab('pivotDesign').click()
    await T(e, 'sheet-pivot-totals').click()
    await T(e, 'sheet-pivotTotals-off').click()
    await reads(e, 'A4', table(sum).slice(0, 5).map((row) => row.slice(0, 4)).concat([[null, null, null, null]]))
    await T(e, 'sheet-pivot-totals').click()
    assert.equal(await T(e, 'sheet-pivotTotals-off').getAttribute('aria-checked'), 'true')
    await T(e, 'sheet-pivotTotals-on').click()
    await reads(e, 'A4', table(sum))
    await T(e, 'sheet-pivot-styles').click()
    await T(e, 'sheet-pivot-style-PivotStyleMedium3').click()
    const { id } = (await e.details()).pivotInfo
    assert(await e.until(async () => (await e.ask('pivot.fields', { pivot: id })).style === 'PivotStyleMedium3', 40))
    // The data changes: Refresh takes it in.
    await e.agent([{ command: 'range.setValues', params: { range: 'Tabs!D2', values: [[10_100]] } }])
    await tab('pivotAnalyze').click()
    await T(e, 'sheet-pivot-refresh').click()
    await reads(e, 'E9', [[sum(SALES) + 10_000]])
    // The panel closes and comes back; the tabs and the panel are there only in the table.
    await T(e, 'sheet-pivot-close').click()
    assert(await shown(e, 'sheet-pivot-panel', false))
    await T(e, 'sheet-pivot-field-list').click()
    assert(await shown(e, 'sheet-pivot-list'))
    await e.click('H20')
    assert(await shown(e, 'sheet-pivot-panel', false))
    assert.equal(await tab('pivotAnalyze').count(), 0)
    await e.click('B6')
    assert(await shown(e, 'sheet-pivot-list'))
    await tab('pivotAnalyze').click()
    // A window confirmed as it opened changes nothing.
    const before = await revision(e)
    await T(e, 'sheet-pivot-value-settings').click()
    await e.kit.getByRole('menuitem', { name: 'Sum of Amount' }).click()
    assert(await shown(e, 'sheet-pivot-value'))
    await T(e, 'sheet-pivot-value-ok').click()
    assert(await shown(e, 'sheet-pivot-value', false))
    await T(e, 'sheet-pivot-change-source').click()
    assert(await shown(e, 'sheet-pivot-source'))
    assert.equal(await T(e, 'sheet-pivot-source-source').inputValue(), 'Tabs!A1:D49')
    await T(e, 'sheet-pivot-source-ok').click()
    assert(await shown(e, 'sheet-pivot-source', false))
    await e.wait(300)
    assert.equal(await revision(e), before)
    // A heading that ends with a space is as good as any: confirmed it stays, and the value can be changed.
    await e.agent([{ command: 'pivot.valueSettings', params: { pivot: id, index: 0, name: 'Amount ' } }])
    await holds(e, 'values', ['Amount '])
    for (const [made, change] of [[sum, null], [mean, 'average'], [sum, 'sum']]) {
      const then = await revision(e)
      await choose(e, 'values:Amount ', 'settings')
      assert(await shown(e, 'sheet-pivot-value'))
      if (change) await T(e, 'sheet-pivot-value-function').selectOption(change)
      await T(e, 'sheet-pivot-value-ok').click()
      assert(await shown(e, 'sheet-pivot-value', false), 'it is not refused')
      if (!change) assert.equal(await revision(e), then)
      await reads(e, 'C7', [[made(of('South', 'Q2'))]])
    }
    // The last column goes with the cell that is selected in it: the panel and the tabs stay, in the table.
    await e.click('E9')
    await choose(e, 'columns:Quarter', 'remove')
    await holds(e, 'columns', [])
    assert.equal((await e.details()).active, 'B8')
    await undo(e)
    await holds(e, 'columns', ['Quarter'])
    await T(e, 'sheet-pivot-delete').click()
    await reads(e, 'A4', [[null, null], [null, null]])
    assert((await revision(e)) > before)
    await undo(e)
    await reads(e, 'E9', [[sum(SALES) + 10_000]])
  }],
  ['over-cells', async (e) => {
    await made(e, 'Over', { columns: [] })
    await e.agent([{ command: 'range.setValues', params: { range: 'D5', values: [['Mine']] } }])
    await e.click('A5')
    await drag(e, field(e, 'Quarter'), box(e, 'columns'))
    assert(await shown(e, 'sheet-pivot-replace'), 'the table does not take cells in use without a question')
    assert.match(await T(e, 'sheet-pivot-replace').innerText(), /D5/)
    await e.page.keyboard.press('Escape')
    assert(await shown(e, 'sheet-pivot-replace', false))
    await holds(e, 'columns', [])
    assert.equal(await e.value('D5'), 'Mine')
    await drag(e, field(e, 'Quarter'), box(e, 'columns'))
    await shown(e, 'sheet-pivot-replace')
    await T(e, 'sheet-pivot-replace-ok').click()
    await holds(e, 'columns', ['Quarter'])
    await undo(e)
    await holds(e, 'columns', [])
    assert.equal(await e.value('D5'), 'Mine', 'what was replaced comes back')
  }],
  ['quiet', async (e) => {
    await made(e, 'Quiet')
    await e.wait(300)
    await e.frame().evaluate(() => {
      const post = Worker.prototype.postMessage
      window.asked = 0
      Worker.prototype.postMessage = function (message, ...rest) {
        if (JSON.stringify(message)?.includes('pivot.fields')) window.asked += 1
        return post.call(this, message, ...rest)
      }
    })
    for (const cell of ['B5', 'B6', 'C7', 'A5']) await e.click(cell)
    await e.wait(300)
    assert.equal(await e.frame().evaluate(() => window.asked), 0, 'moving about in the table does not read its data again')
    await choose(e, 'columns:Quarter', 'remove')
    await holds(e, 'columns', [])
    const asked = await e.frame().evaluate(() => window.asked)
    assert(asked > 0 && asked < 3, `a change reads it again (${asked} times)`)
  }],
  // (From here on the page is opened again.)
  ['narrow', async (e) => {
    const reopened = async (width) => {
      await e.page.setViewportSize({ width, height: 1000 })
      await e.page.reload()
      await e.page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 60_000 })
      await e.until(() => T(e, 'sheet-strip').isVisible())
    }
    await reopened(420)
    await e.agent([
      { command: 'range.setValues', params: { range: 'Sheet1!A20', values: [['Region', 'Amount'], ['North', 2], ['South', 3]] } },
      { command: 'pivot.insert', params: { source: 'Sheet1!A20:B22', destination: 'Sheet1!A9', rows: ['Region'], values: ['Amount'] } },
    ])
    await e.click('A10')
    assert(await e.until(async () => (await e.details()).pivotInfo != null, 40), 'the cell is in the table')
    await e.wait(300)
    assert.equal(await T(e, 'sheet-pivot-panel').count(), 0, 'on a narrow screen the grid keeps its room')
    await T(e, 'ribbon-tab-pivotAnalyze').click()
    await T(e, 'sheet-pivot-field-list').click()
    assert(await shown(e, 'sheet-pivot-list'), 'its button opens the panel')
    await reopened(1600)
  }],
  ['viewer', async (e) => {
    await made(e, 'Shown')
    const versions = () => e.page.evaluate(() => Object.fromEntries([...window.devHost.files].map(([name, { version }]) => [name, version])))
    const was = await versions()
    await T(e, 'sheet-save').click()
    let name
    assert(await e.until(async () => (name = Object.entries(await versions()).find(([file, version]) => version !== was[file])?.[0]) != null, 100), 'the workbook is saved')
    const saved = await e.page.evaluate((file) => Array.from(new Uint8Array(window.devHost.files.get(file).bytes)), name)
    const url = new URL(e.page.url())
    url.search = '?locale=en-US&role=viewer'
    await e.page.goto(url.href)
    await e.page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 60_000 })
    await e.page.evaluate(async (bytes) => {
      document.getElementById('status').textContent = ''
      await window.devHost.open('Viewer.xlsx', new Uint8Array(bytes).buffer)
    }, saved)
    await e.page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 60_000 })
    await e.until(async () => (await e.details()).sheet != null, 60)
    await e.click('B6')
    assert.ok((await e.details()).pivotInfo, 'the cell is in the table')
    await e.wait(500)
    assert.equal(await T(e, 'sheet-pivot-panel').count(), 0, 'a viewer has no fields to drag')
    assert.equal(await e.kit.locator('[data-testid^=ribbon-tab-pivot]').count(), 0)
  }],
]

await segments('pivot', list, async (which) => {
  const e = await open({ which })
  e.saved = await e.page.evaluate(() => window.devHost.files.get('Sample.xlsx')?.version ?? 0)
  return e
})
