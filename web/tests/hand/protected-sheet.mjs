// A protected sheet refuses aloud, and at once: the line between two headings dragged, the first key in a locked cell
// or in the formula bar for it, Delete. The notice says how to go on; the line's guide goes with the release; the
// headings' menu greys what cannot be done. What the protection lets be done is done without a word.
// A person's keys, clicks and drags; the engine's state read back.
// node tests/hand/protected-sheet.mjs [chromium|webkit] [segment…]
import assert from 'node:assert/strict'
import { open, segments } from './harness.mjs'

const HOW = 'This sheet is protected. To change it, choose Review › Unprotect Sheet first.'
const notices = (e) => e.kit.locator('.kui-toast').filter({ hasText: HOW })
/** Closes the notices on the screen. The same words again within 0.8 s are not shown twice, so the next one waits for that. */
const clear = async (e) => {
  for (const button of await e.kit.locator('.kui-toast button').all()) await button.click({ timeout: 500 }).catch(() => undefined)
  await e.until(async () => (await e.kit.locator('.kui-toast').count()) === 0, 30)
  await e.wait(900)
}
const refused = async (e, what) => {
  await e.until(async () => (await notices(e).count()) > 0, 20)
  assert.equal(await notices(e).count(), 1, `${what}: the notice says so, once`)
  await clear(e)
}
/** A sheet of its own, protected with what `may` lets be done: A1 locked with a name, B1 unlocked with a number. */
const protect = async (e, name, may = {}) => {
  await e.agent([
    { command: 'sheet.insert', params: { name } },
    { command: 'sheet.activate', params: { sheet: name } },
    { command: 'range.setValues', params: { range: 'A1:B1', values: [['Name', 5]] } },
    { command: 'format.set', params: { range: 'B1', style: { protection: { locked: false, hidden: false } } } },
    { command: 'sheet.protect', params: may },
  ])
  // The setup's own context ends with it: the person goes to the sheet by its tab.
  await e.kit.getByTestId(`sheet-tab-${name}`).click()
  await e.until(async () => (await e.details()).sheet === name, 30)
  assert.equal((await e.details()).sheet, name)
  await e.home()
  await e.click('C5')
}
/** The line after a heading: a column's, or with `row` a row's. */
const line = async (e, cell, row = false) => {
  const box = await e.surface()
  const at = await e.cellPoint(cell, row ? { fy: 1 } : { fx: 1 })
  return row ? { x: box.x + 15, y: at.y } : { x: at.x, y: box.y + 8 }
}
const drag = async (e, from, dx, dy) => {
  await e.page.mouse.move(from.x, from.y)
  await e.page.mouse.down()
  await e.page.mouse.move(from.x + dx / 2, from.y + dy / 2)
  await e.page.mouse.move(from.x + dx, from.y + dy)
  await e.until(async () => (await e.marks()).dashed > 0, 20)
  assert((await e.marks()).dashed > 0, 'a guide line shows while the line is dragged')
  await e.page.mouse.up()
}
const sizes = async (e) => {
  const { sheet } = await e.layout()
  return [sheet.colWidths ?? {}, sheet.rowHeights ?? {}]
}

await segments('protected-sheet', [
  ['line-drag', async (e) => {
    await protect(e, 'Lines')
    const before = await sizes(e)
    for (const [what, row] of [["a column's line", false], ["a row's line", true]]) {
      await drag(e, await line(e, row ? 'A2' : 'B1', row), row ? 0 : 50, row ? 30 : 0)
      // The pointer has not moved since the release: the guide goes all the same.
      await e.until(async () => (await e.marks()).dashed === 0, 20)
      assert.equal((await e.marks()).dashed, 0, `${what}: the guide line goes with the release`)
      await refused(e, what)
    }
    assert.deepEqual(await sizes(e), before, 'no line has another size')
  }],
  ['first-key', async (e) => {
    await protect(e, 'Keys')
    await e.click('A1')
    await e.page.keyboard.press('x')
    await refused(e, 'the first letter')
    assert.equal((await e.details()).editing, false, 'nothing is being typed')
    const at = await e.cellPoint('A1')
    await e.page.mouse.dblclick(at.x, at.y)
    await refused(e, 'a double-click')
    await e.page.keyboard.press('Delete')
    await refused(e, 'Delete')
    assert.equal(await e.value('A1'), 'Name', 'the cell is as it was')
    // The cell that is not locked is typed in.
    await e.click('B1')
    await e.page.keyboard.type('7')
    await e.page.keyboard.press('Enter')
    await e.until(async () => (await e.value('B1')) === 7, 30)
    assert.equal(await e.value('B1'), 7)
    assert.equal(await e.kit.locator('.kui-toast').count(), 0, 'without a word')
  }],
  ['formula-bar', async (e) => {
    await protect(e, 'Bar')
    await e.click('A1')
    const field = e.kit.getByTestId('sheet-formula')
    await field.click()
    // Typed slowly: the field keeps showing what the cell holds, and one notice says why.
    for (const key of ['N', 'e', 'w']) {
      await e.page.keyboard.press(key)
      await e.wait(1000)
      assert.equal(await field.inputValue(), 'Name', `${key} does not stay in the field`)
    }
    await refused(e, 'typing in the formula bar')
    assert.equal((await e.details()).editing, false, 'nothing is being typed')
    await e.page.keyboard.press('Enter')
    await e.wait(300)
    assert.equal(await e.value('A1'), 'Name')
    // The cell that is not locked is typed in there.
    await e.click('B1')
    await field.click()
    await e.page.keyboard.press('End')
    await e.page.keyboard.type('5')
    await e.page.keyboard.press('Enter')
    await e.until(async () => (await e.value('B1')) === 55, 30)
    assert.equal(await e.value('B1'), 55)
    assert.equal(await e.kit.locator('.kui-toast').count(), 0, 'without a word')
  }],
  ['heading-menu', async (e) => {
    const rows = async (name, may) => {
      await protect(e, name, may)
      const box = await e.surface()
      const at = await e.cellPoint('A1')
      await e.page.mouse.click(at.x, box.y + 8, { button: 'right' })
      const menu = e.kit.getByTestId('sheet-grid-menu')
      await e.until(() => menu.isVisible(), 30)
      const shown = await menu.getByRole('menuitem').evaluateAll((items) => items.map((item) => [item.innerText.split('\n')[0].trim(), item.hasAttribute('data-disabled') || item.getAttribute('aria-disabled') === 'true' || item.disabled === true]))
      return Object.fromEntries(shown)
    }
    const all = await rows('Menu')
    for (const label of ['Delete', 'Hide', 'Unhide', 'Column Width…', 'Clear Contents', 'Format Cells…']) assert.equal(all[label], true, `${label} is grey (${JSON.stringify(all)})`)
    assert.equal(all.Copy, false, 'Copy is not')
    await e.page.keyboard.press('Escape')
    const some = await rows('Columns', { formatColumns: true })
    assert.deepEqual([some.Hide, some['Column Width…'], some.Delete], [false, false, true], JSON.stringify(some))
    await e.kit.getByTestId('sheet-grid-menu').getByRole('menuitem').filter({ hasText: /^Hide/ }).click()
    await e.until(async () => ((await e.layout()).sheet.hiddenColumns ?? []).includes('A'), 30)
    assert((await e.layout()).sheet.hiddenColumns.includes('A'), 'the column is hidden')
  }],
], (which) => open({ which }))
