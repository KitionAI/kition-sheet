// The counted task: from a new
// workbook, a header and 5 rows × 3 columns → a sum column, filled → the header bold and filled →
// a column wider → sorted → the top row frozen → two undos → saved. Each step is done the way a
// person used to spreadsheets does it, with no extra click first: typing at once, Tab along a row and Enter
// back to column A, a double-click on the fill handle, Fill Color's button, Home › Sort's arrow,
// Home › Freeze Panes. One key press, click, double-click, drag or typed value is one action; a
// step whose habit does not work is a stall. The final document is checked, and the counts.
// Undo takes back the freeze and the sort: freezing is one undo step here.
// node tests/hand/counted-task.mjs [chromium|webkit]
import assert from 'node:assert/strict'
import fs from 'node:fs/promises'
import { pathToFileURL } from 'node:url'
import { open, segments } from './harness.mjs'

// The target is 55 actions for this table of 19 cells: every step takes the fewest clicks and
// keys, freezing too (Home's row has Freeze Panes).
const ACTIONS = 55
const engineDir = new URL('../../public/engine/', import.meta.url)

/** An empty workbook, as New gives it, made by the engine itself (setup, not a person's step). */
async function newWorkbook() {
  const engine = await import(pathToFileURL(new URL('kition_sheet_kit.js', engineDir).pathname).href)
  await engine.default({ module_or_path: await fs.readFile(new URL('kition_sheet_kit_bg.wasm', engineDir)) })
  return Buffer.from(engine.SheetDocument.create('new.xlsx', 1, 1).save())
}

const list = [
  ['v-counted-task', async (e) => {
    const { page, kit } = e
    // Setup: the host opens the new workbook (not counted, as in probe11).
    await page.evaluate(() => {
      document.getElementById('status').textContent = 'opening…'
    })
    await page.setInputFiles('#file', { name: 'new.xlsx', mimeType: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', buffer: await newWorkbook() })
    await page.waitForFunction(() => /new\.xlsx.* open in /.test(document.getElementById('status')?.textContent ?? ''), null, { timeout: 90_000 })
    await e.until(async () => (await e.details()).active === 'A1' && (await e.layout()).sheet.used == null, 50)
    await e.wait(800)

    let actions = 0
    const stalls = []
    const parts = {}
    let part = ''
    const act = () => {
      actions += 1
      parts[part] = (parts[part] ?? 0) + 1
    }
    const type = async (text) => {
      await page.keyboard.type(text, { delay: 20 })
      act()
    }
    const press = async (key, ms = 200) => {
      await page.keyboard.press(key)
      act()
      await e.wait(ms)
    }
    const click = async (ref) => {
      await e.click(ref)
      act()
    }
    const drag = async (from, to) => {
      await page.mouse.move(from.x, from.y)
      await page.mouse.down()
      await page.mouse.move(to.x, to.y, { steps: 8 })
      await page.mouse.up()
      act()
      await e.wait(250)
    }
    const stall = (what) => stalls.push(`${part}: ${what}`)
    const active = async () => (await e.details()).active
    const input = async (ref) => (await e.ask('cell.get', { cell: ref }))?.input ?? null

    part = '1 data'
    // Typing at once, no click first: A1 is shown as selected and has the keyboard.
    const rows = [['Item', 'Q1', 'Q2', 'Total'], ['Pears', '12', '30'], ['Apples', '40', '8'], ['Plums', '7', '19'], ['Figs', '25', '25'], ['Limes', '3', '41']]
    for (let r = 0; r < rows.length; r += 1) {
      if ((await active()) !== `A${r + 1}`) stall(`row ${r + 1} did not start in column A (${await active()})`)
      for (let c = 0; c < rows[r].length; c += 1) {
        await type(rows[r][c])
        await press(c === rows[r].length - 1 ? 'Enter' : 'Tab', 150)
      }
    }
    await e.until(async () => (await input('C6')) === '41', 30)
    if ((await active()) !== 'A7') stall(`the last Enter left ${await active()} active, not A7`)

    part = '2 sum column'
    await click('D2')
    await type('=SUM(B2:C2)')
    await press('Enter', 300)
    await click('D2')
    {
      const at = await e.cellPoint('D2', { fx: 1, fy: 1 })
      await page.mouse.move(at.x - 1, at.y - 1)
      if (!(await e.until(async () => (await e.cursor()) === 'crosshair', 20))) stall('no fill handle under the pointer at D2\'s corner')
      await page.mouse.dblclick(at.x - 1, at.y - 1)
      act()
    }
    if (!(await e.until(async () => (await input('D6')) === '=SUM(B6:C6)', 30))) stall(`double-clicking the fill handle gave D6 = ${await input('D6')}`)

    part = '3 header format'
    await drag(await e.cellPoint('A1'), await e.cellPoint('D1'))
    await press('ControlOrMeta+b', 300)
    // Fill Color's button applies the colour it shows (yellow at first).
    await kit.getByTestId('sheet-fill-apply').click()
    act()
    await e.wait(300)
    {
      const style = (await e.ask('cell.get', { cell: 'D1' }))?.style
      if (!style?.font?.bold || !style?.fill?.color) stall(`the header is not bold and filled: ${JSON.stringify(style?.font?.bold)} ${JSON.stringify(style?.fill)}`)
    }

    part = '4 column width'
    {
      const { pins } = await e.canvasState()
      const box = await e.surface()
      const edge = await e.cellPoint('A1', { fx: 1 })
      const y = box.y + (pins?.top ?? 20) / 2
      await drag({ x: edge.x, y }, { x: edge.x + 45, y })
      const widths = (await e.layout()).sheet.colWidths ?? {}
      if (!(widths.A > 100)) stall(`column A is ${widths.A ?? 'default'} wide after the drag`)
    }

    part = '5 sort'
    await click('B3')
    // Home › Sort's arrow › Sort Z to A (the button itself sorts ascending).
    await kit.getByTestId('sheet-sort').first().click()
    act()
    await e.wait(300)
    {
      const item = kit.locator('[role=menu] [role^=menuitem]').filter({ hasText: /Z to A/ }).first()
      if (!(await item.isVisible().catch(() => false))) stall('Home › Sort opens no Z to A')
      else {
        await item.click()
        act()
      }
    }
    if (!(await e.until(async () => (await e.value('A2')) === 'Apples', 30))) stall(`sorting by Q1, largest first, put ${await e.value('A2')} first`)

    part = '6 freeze'
    // Home › Freeze Panes › Freeze Top Row (Home's ribbon
    // has it in its Cells group).
    {
      const freeze = kit.locator('.kui-ribbon-body').getByTestId('sheet-freeze')
      if (!(await freeze.isVisible().catch(() => false))) stall('Freeze Panes is not in Home\'s ribbon')
      await kit.getByTestId('sheet-freeze').first().click()
      act()
      await e.wait(300)
      await kit.getByTestId('sheet-freeze-top-row').click()
      act()
    }
    if (!(await e.until(async () => (await e.details()).freeze?.[0] === 1, 30))) stall(`the top row is not frozen: ${JSON.stringify((await e.details()).freeze)}`)
    if (await kit.getByTestId('sheet-freeze-top-row').isVisible().catch(() => false)) stall('the freeze menu stays open')

    part = '7 undo twice'
    // No click first: the keyboard is back on the grid after the menu.
    await press('ControlOrMeta+z', 400)
    if (!(await e.until(async () => (await e.details()).freeze?.[0] === 0, 20))) stall('the first Cmd+Z did not take back the freeze')
    await press('ControlOrMeta+z', 400)
    if (!(await e.until(async () => (await e.value('A2')) === 'Pears', 20))) stall('the second Cmd+Z did not take back the sort')

    part = '8 save'
    {
      const before = await page.evaluate(() => window.devHost.files.get('new.xlsx')?.version ?? 0)
      await press('ControlOrMeta+s', 300)
      if (!(await e.until(async () => (await page.evaluate(() => window.devHost.files.get('new.xlsx')?.version ?? 0)) > before, 60))) stall('Cmd+S did not reach the host')
    }

    console.log(`RESULT actions ${actions} stalls ${stalls.length} by part ${JSON.stringify(parts)}`)

    // The document at the end.
    const table = []
    for (let r = 1; r <= 6; r += 1) {
      const row = []
      for (const c of 'ABCD') row.push(await input(`${c}${r}`))
      table.push(row)
    }
    assert.deepEqual(table, [
      ['Item', 'Q1', 'Q2', 'Total'],
      ['Pears', '12', '30', '=SUM(B2:C2)'],
      ['Apples', '40', '8', '=SUM(B3:C3)'],
      ['Plums', '7', '19', '=SUM(B4:C4)'],
      ['Figs', '25', '25', '=SUM(B5:C5)'],
      ['Limes', '3', '41', '=SUM(B6:C6)'],
    ], 'the table, its sum column filled down, in the order typed (the sort was undone)')
    assert.deepEqual([await e.value('D2'), await e.value('D6')], [42, 44], 'the sums')
    assert(!(await input('D7')), 'the fill stopped at the data\'s last row')
    const header = (await e.ask('cell.get', { cell: 'A1' }))?.style
    assert.equal(header?.font?.bold, true, 'the header is bold')
    assert(header?.fill?.color, 'and filled')
    assert((await e.layout()).sheet.colWidths?.A > 100, 'column A stays wider')
    assert.deepEqual((await e.details()).freeze, [0, 0], 'the freeze was undone')
    assert.deepEqual(stalls, [], 'no stalls')
    assert(actions <= ACTIONS, `${actions} actions (at most ${ACTIONS})`)
  }],
]

await segments('counted-task', list, (which) => open({ which }))
