// Rows, columns and entry points: with only cells selected, Cmd+Shift+= and Cmd+- ask what to insert or delete (right,
// down, a whole row or column; left, up…); Merge & Center on cells that hold more than one value
// asks first; a new name typed in the Name Box names the selection and its list shows the names.
// A person's keys and clicks; the engine's state read back.
// node tests/hand/rows-cols.mjs [chromium|webkit] [segment…]
import assert from 'node:assert/strict'
import { open, segments } from './harness.mjs'

const MAC = process.platform === 'darwin' && process.env.PLAYWRIGHT_NO_UA_PLATFORM !== '1'
const CMD = MAC ? 'Meta' : 'Control'
const press = async (e, key, ms = 300) => {
  await e.page.keyboard.press(key)
  await e.wait(ms)
}
const dialog = (e) => e.kit.getByTestId('sheet-cells-dialog')

const list = [
  ['insert-asks', async (e) => {
    await e.agent([{ command: 'cell.set', params: { cell: 'C3', input: 'kept' } }, { command: 'cell.set', params: { cell: 'D3', input: 'beside' } }])
    await e.click('C3')
    await press(e, `${CMD}+Shift+Equal`)
    await e.until(() => dialog(e).isVisible(), 30)
    assert(await dialog(e).isVisible(), 'Cmd+Shift+= asks how to insert')
    assert.equal(await e.zoom(), 100, 'the zoom stays')
    await e.kit.getByTestId('sheet-cells-down').check()
    await e.kit.getByTestId('sheet-cells-ok').click()
    await e.until(async () => (await e.value('C4')) === 'kept', 30)
    assert.equal(await e.value('C4'), 'kept', 'Shift cells down moved C3 to C4')
    assert.equal(await e.value('D3'), 'beside', 'only the column moved')
    // Cmd+- asks too; Enter takes the first choice shown (shift up), Escape asks nothing more.
    await e.click('C3')
    await press(e, `${CMD}+Minus`)
    await e.until(() => dialog(e).isVisible(), 30)
    await press(e, 'Enter', 400)
    await e.until(async () => (await e.value('C3')) === 'kept', 30)
    assert.equal(await e.value('C3'), 'kept', 'Delete, shift cells up brought it back')
    assert.equal(await dialog(e).isVisible(), false)
    await press(e, `${CMD}+Minus`)
    await e.until(() => dialog(e).isVisible(), 30)
    await press(e, 'Escape', 400)
    assert.equal(await dialog(e).isVisible(), false, 'Escape closes it')
    assert.equal(await e.value('C3'), 'kept', 'and changes nothing')
  }],
  ['merge-asks', async (e) => {
    await e.agent([{ command: 'cell.set', params: { cell: 'F2', input: 'a' } }, { command: 'cell.set', params: { cell: 'G2', input: 'b' } }])
    await e.click('F2')
    await e.page.keyboard.press('Shift+ArrowRight')
    await e.until(async () => (await e.details()).selection === 'F2:G2', 30)
    await e.kit.getByTestId('ribbon-tab-home').click()
    await e.kit.getByTestId('sheet-merge').first().click()
    await e.kit.getByRole('menuitem').filter({ hasText: /^Merge & Center$/ }).first().click()
    await e.until(() => e.kit.getByTestId('sheet-merge-confirm').isVisible(), 30)
    assert(await e.kit.getByTestId('sheet-merge-confirm').isVisible(), 'merging two values asks first')
    await e.kit.getByTestId('sheet-merge-confirm-ok').click()
    const merged = async () => (await e.ask('file.inspect')).sheets[0].merges ?? []
    await e.until(async () => (await merged()).includes('F2:G2'), 30)
    assert((await merged()).includes('F2:G2'), 'OK merges')
  }],
  // The only value is not the upper-left cell's: a merge would clear it, so it asks too, in the
  // ribbon and in the grid's menu; the upper-left cell's own value is kept, and nothing is asked.
  ['merge-asks-for-a-lone-value', async (e) => {
    const confirm = () => e.kit.getByTestId('sheet-merge-confirm')
    const merged = async () => (await e.ask('file.inspect')).sheets[0].merges ?? []
    const mergeFromRibbon = async (from, range) => {
      await e.click(from)
      await e.page.keyboard.press('Shift+ArrowRight')
      await e.until(async () => (await e.details()).selection === range, 30)
      await e.kit.getByTestId('ribbon-tab-home').click()
      await e.kit.getByTestId('sheet-merge').first().click()
      await e.kit.getByRole('menuitem').filter({ hasText: /^Merge Cells$/ }).first().click()
    }
    await e.agent([{ command: 'edit.clearAll', params: { range: 'F5:G7' } }, { command: 'cell.set', params: { cell: 'G5', input: 'lone' } }, { command: 'cell.set', params: { cell: 'F7', input: 'first' } }])
    await mergeFromRibbon('F5', 'F5:G5')
    await e.until(() => confirm().isVisible(), 30)
    assert(await confirm().isVisible(), 'merging away the only value asks first')
    await e.kit.getByTestId('sheet-merge-confirm-cancel').click()
    assert.equal(await e.value('G5'), 'lone', 'Cancel keeps the value')
    assert(!(await merged()).includes('F5:G5'), 'and merges nothing')
    await e.click('F5')
    await e.page.keyboard.press('Shift+ArrowRight')
    await e.until(async () => (await e.details()).selection === 'F5:G5', 30)
    await e.click('G5', { button: 'right' })
    await e.kit.getByTestId('sheet-grid-menu-merge').click()
    await e.until(() => confirm().isVisible(), 30)
    assert(await confirm().isVisible(), 'the grid menu asks as the ribbon does')
    await e.kit.getByTestId('sheet-merge-confirm-ok').click()
    await e.until(async () => (await merged()).includes('F5:G5'), 30)
    assert((await merged()).includes('F5:G5'), 'OK merges')
    await mergeFromRibbon('F7', 'F7:G7')
    await e.until(async () => (await merged()).includes('F7:G7'), 30)
    assert((await merged()).includes('F7:G7') && !(await confirm().isVisible()), 'the upper-left value stays: nothing is asked')
    assert.equal(await e.value('F7'), 'first')
  }],
  ['name-box-defines', async (e) => {
    await e.click('B2')
    await e.page.keyboard.press('Shift+ArrowDown')
    const box = e.kit.getByTestId('sheet-name-box')
    await box.click()
    await e.page.keyboard.type('total')
    await press(e, 'Enter', 600)
    const names = async () => (await e.ask('name.manage')).map((item) => item.name)
    await e.until(async () => (await names()).includes('total'), 30)
    assert((await names()).includes('total'), 'the name is defined')
    // Its list shows it; a reference is still gone to.
    await box.click()
    await e.until(async () => (await e.kit.getByTestId('sheet-name-list').locator('option').count()) > 0, 30)
    assert.deepEqual(await e.kit.getByTestId('sheet-name-list').locator('option').evaluateAll((items) => items.map((item) => item.value)), ['total'])
    await e.page.keyboard.type('D5')
    await press(e, 'Enter', 400)
    await e.until(async () => (await e.details()).active === 'D5', 30)
    assert.equal((await e.details()).active, 'D5')
  }],
]

await segments('rows-cols', list, (which) => open({ which }))
