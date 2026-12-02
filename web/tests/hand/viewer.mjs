// A viewer's screen (a workbook opened read-only, as an embedded viewer or an attachment preview
// opens it): nothing on it invites editing. Nothing pops up on opening; the formula bar shows the
// active cell's content as text to read and select, with no ✕, ✓ or fx. Tabs and the sheet list
// switch sheets without offering a + button or an editing menu. Cmd+X cuts and marks nothing
// while Cmd+C still copies; the grid's right-click menu holds only Copy and Select All; Cmd+1 and
// a cell's list of entries offer nothing to edit. A person's mouse and keys only; the workbook is
// made beforehand by the agent, saved, and opened again to view.
// node tests/hand/viewer.mjs [chromium|webkit] [segment…]
import assert from 'node:assert/strict'
import { open, segments } from './harness.mjs'

const toasts = (e) => e.kit.locator('.kui-toast')
const toastText = async (e) => (await toasts(e).allTextContents()).join(' | ')
const menu = (e) => e.kit.getByTestId('sheet-grid-menu')
/** What the host has stored of the viewed workbook, and whether anything was ever unsaved. */
const written = (e) =>
  e.page.evaluate(() => ({ version: window.devHost.files.get('Viewer.xlsx')?.version ?? 0, dirty: window.devHost.changes.filter((change) => change.dirty).length }))

/** Right-clicks the page point `at` and waits for the grid's menu. */
async function rightClick(e, at) {
  await e.page.mouse.click(at.x, at.y, { button: 'right' })
  assert.ok(await e.until(() => menu(e).isVisible()), 'the grid menu opens')
  await e.wait(150)
}

/** The rows a viewer's grid menu must not have: every row that edits. */
const EDITING_ROWS = [
  'sheet-clipboard-cut',
  'sheet-clipboard-paste',
  'sheet-clipboard-delete',
  'sheet-grid-menu-paste-special',
  'sheet-grid-menu-delete',
  'sheet-grid-menu-insert',
  'sheet-grid-menu-clear',
  'sheet-grid-menu-sort',
  'sheet-grid-menu-merge',
  'sheet-grid-menu-unmerge',
  'sheet-grid-menu-comment',
  'sheet-grid-menu-note',
  'sheet-grid-menu-link',
  'sheet-grid-insert-rows-above',
  'sheet-grid-insert-cols-left',
  'sheet-cmd-format.cells',
  'sheet-cmd-row.hide',
  'sheet-cmd-row.show',
  'sheet-cmd-column.hide',
  'sheet-cmd-row.setHeight',
  'sheet-cmd-edit.clearContents',
]

async function start(which) {
  const e = await open({ which, query: 'locale=en-US' })
  await e.agent([
    { command: 'cell.set', params: { cell: 'A9', input: 'Budget' } },
    { command: 'cell.set', params: { cell: 'B9', input: '5' } },
    { command: 'cell.set', params: { cell: 'B10', input: '=B9*2' } },
    { command: 'data.validation', params: { range: 'D9', type: 'list', formula1: '"Yes,No"' } },
    { command: 'sheet.insert', params: { name: 'Notes', before: 1 } },
    { command: 'sheet.activate', params: { sheet: 0 } },
  ])
  const was = await e.page.evaluate(() => window.devHost.files.get('Sample.xlsx')?.version ?? 0)
  await e.kit.getByTestId('sheet-save').click()
  assert.ok(await e.until(async () => (await e.page.evaluate(() => window.devHost.files.get('Sample.xlsx')?.version ?? 0)) > was, 100), 'the workbook is saved')
  const saved = await e.page.evaluate(() => Array.from(new Uint8Array(window.devHost.files.get('Sample.xlsx').bytes)))
  const url = new URL(e.page.url())
  url.search = '?locale=en-US&role=viewer'
  await e.page.goto(url.href)
  await e.page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 90_000 })
  await e.page.evaluate(async (bytes) => {
    document.getElementById('status').textContent = ''
    await window.devHost.open('Viewer.xlsx', new Uint8Array(bytes).buffer)
  }, saved)
  await e.page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 90_000 })
  assert.ok(await e.until(() => e.kit.getByTestId('kit-canvas-surface').isVisible()), 'the viewer shows the grid')
  assert.ok(await e.until(async () => (await e.value('B10')) === 10), 'the viewer opens the saved workbook')
  e.opened = await written(e)
  assert.equal(e.opened.dirty, 0, 'the viewer opens it saved')
  return e
}

await segments('viewer', [
  ['open', async (e) => {
    // Well past the moment the editor prepares a workbook for editing (300 ms after it opens).
    await e.wait(1500)
    assert.equal(await toasts(e).count(), 0, `nothing pops up on opening: ${await toastText(e)}`)
    assert.deepEqual(await written(e), e.opened, 'opening writes nothing')
  }],

  ['formula-bar', async (e) => {
    await e.click('B10')
    const field = e.kit.getByTestId('sheet-formula')
    assert.ok(await e.until(async () => (await field.inputValue()) === '=B9*2'), 'the bar shows the active cell\'s formula')
    assert.equal(await e.kit.getByTestId('sheet-formula-cancel').count(), 0, 'no ✕')
    assert.equal(await e.kit.getByTestId('sheet-formula-enter').count(), 0, 'no ✓')
    assert.equal(await e.kit.getByTestId('sheet-formula-fx').count(), 0, 'no fx')
    assert.notEqual(await field.getAttribute('readonly'), null, 'the text cannot be typed in')
    // Text to read: no field's frame, no fill, no caret, focused or not.
    const look = () => field.evaluate((element) => {
      const style = getComputedStyle(element)
      return { border: style.borderTopColor, background: style.backgroundColor, caret: style.caretColor }
    })
    const clear = (colour) => colour === 'transparent' || /rgba\(.*,\s*0\)$/.test(colour)
    for (const shown of [await look(), await (async () => {
      await field.focus()
      return look()
    })()]) {
      assert.ok(clear(shown.border) && clear(shown.background) && clear(shown.caret), `the formula shows as text: ${JSON.stringify(shown)}`)
    }
    // Selectable: the whole text can be selected, and typing changes nothing.
    assert.equal(await field.evaluate((element) => {
      element.select()
      return element.selectionEnd - element.selectionStart
    }), '=B9*2'.length, 'the text can be selected')
    await e.page.keyboard.type('7')
    await e.wait(300)
    assert.equal(await field.inputValue(), '=B9*2', 'typing in the bar changes nothing')
    assert.equal(await e.value('B10'), 10, 'the cell is as it was')
    await e.page.keyboard.press('Escape')
    assert.equal(await toasts(e).count(), 0, `nothing pops up: ${await toastText(e)}`)
  }],

  ['sheet-tabs', async (e) => {
    const first = (await e.details()).sheet
    assert.equal(await e.kit.getByTestId('sheet-add').count(), 0, 'no + button')
    assert.equal(await e.kit.getByTestId('sheet-menu-arrow').count(), 0, 'no editing menu on the active tab')
    await e.kit.getByTestId('sheet-list-button').click()
    await e.kit.getByTestId('sheet-list-item-Notes').click()
    assert.ok(await e.until(async () => (await e.details()).sheet === 'Notes'), 'the sheet list switches to Notes')
    assert.equal(await e.kit.getByTestId('sheet-menu-arrow').count(), 0, 'no arrow on the newly active tab')
    await e.kit.getByTestId(`sheet-tab-${first}`).click()
    assert.ok(await e.until(async () => (await e.details()).sheet === first), 'the tab switches back')
    assert.deepEqual(await written(e), e.opened, 'switching sheets writes nothing')
  }],

  ['cut', async (e) => {
    await e.click('A9')
    await e.page.keyboard.press('ControlOrMeta+x')
    await e.wait(500)
    assert.equal((await e.details()).copied ?? null, null, 'Cmd+X marks nothing as cut')
    assert.equal(await toasts(e).count(), 0, `Cmd+X shows nothing: ${await toastText(e)}`)
    assert.equal(await e.value('A9'), 'Budget', 'A9 keeps its text')
    // Copy still works.
    await e.page.keyboard.press('ControlOrMeta+c')
    assert.ok(await e.until(async () => (await e.details()).copied?.range === 'A9'), 'Cmd+C copies A9')
    assert.equal((await e.details()).copied?.cut, false, 'a copy, not a cut')
    await e.page.keyboard.press('Escape')
    assert.ok(await e.until(async () => (await e.details()).copied == null), 'Escape ends the copy')
  }],

  ['context-menu', async (e) => {
    // On a cell: Copy and Select All, nothing that edits.
    await rightClick(e, await e.cellPoint('C12'))
    for (const id of EDITING_ROWS) assert.equal(await e.kit.getByTestId(id).count(), 0, `the cell's menu has no ${id}`)
    assert.equal(await e.kit.getByTestId('sheet-clipboard-copy').isEnabled(), true, 'the cell\'s menu has Copy')
    assert.equal(await e.kit.getByTestId('sheet-cmd-edit.selectAll').isEnabled(), true, 'the cell\'s menu has Select All')
    assert.equal((await e.details()).active, 'C12', 'the right-click selects the cell')
    await e.kit.getByTestId('sheet-cmd-edit.selectAll').click()
    assert.ok(await e.until(async () => (await menu(e).count()) === 0), 'the menu closes')
    assert.ok(await e.until(async () => (await e.details()).selection !== 'C12'), 'Select All selects the sheet')
    // On a row heading: the same two rows.
    // Just left of column A, on row 13's number.
    const row = await e.cellPoint('A13', { fx: 0 })
    await rightClick(e, { x: row.x - 8, y: row.y })
    for (const id of EDITING_ROWS) assert.equal(await e.kit.getByTestId(id).count(), 0, `the row's menu has no ${id}`)
    assert.equal(await e.kit.getByTestId('sheet-clipboard-copy').isEnabled(), true, 'the row\'s menu has Copy')
    assert.equal(await e.kit.getByTestId('sheet-cmd-edit.selectAll').isEnabled(), true, 'the row\'s menu has Select All')
    await e.page.keyboard.press('Escape')
    assert.ok(await e.until(async () => (await menu(e).count()) === 0), 'Escape closes the menu')
    assert.equal(await toasts(e).count(), 0, `nothing pops up: ${await toastText(e)}`)
    assert.deepEqual(await written(e), e.opened, 'nothing was written')
  }],

  ['dialogs', async (e) => {
    await e.click('B9')
    await e.page.keyboard.press('ControlOrMeta+1')
    await e.wait(500)
    assert.equal(await e.kit.getByTestId('sheet-format-cells').count(), 0, 'Cmd+1 opens no Format Cells')
    await e.page.keyboard.press('ControlOrMeta+Shift+Equal')
    await e.wait(500)
    assert.equal(await e.kit.getByTestId('sheet-cells-dialog').count(), 0, 'no window asks how to insert cells')
    // A cell with a list of entries: no arrow and no list.
    await e.click('D9')
    await e.wait(300)
    assert.equal(await e.kit.getByTestId('sheet-validation-arrow').count(), 0, 'no list arrow beside the cell')
    await e.page.keyboard.press('Alt+ArrowDown')
    await e.wait(300)
    assert.equal(await e.kit.getByTestId('sheet-validation-list').count(), 0, 'Alt+↓ opens no list')
    assert.equal(await e.value('D9'), null, 'D9 stays empty')
    assert.deepEqual(await written(e), e.opened, 'nothing was written')
  }],
], start)
