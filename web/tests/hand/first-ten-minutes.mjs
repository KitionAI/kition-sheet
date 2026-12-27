// The first ten minutes by hand: the
// 30 things a person used to spreadsheets does in a new spreadsheet editor, one segment each, done
// the way that person does them with a person's mouse and keys, and the
// engine's state read back. Each segment's comment names the item; what the editor leaves out on
// purpose is said there and not asked for.
// node tests/hand/first-ten-minutes.mjs [chromium|webkit] [segment…]
import assert from 'node:assert/strict'
import { open, REPLACE, segments } from './harness.mjs'

const mod = process.platform === 'darwin' ? 'Meta' : 'Control'
const press = async (e, key, ms = 250) => {
  await e.page.keyboard.press(key)
  await e.wait(ms)
}
const type = async (e, text, ms = 150) => {
  await e.page.keyboard.type(text, { delay: 15 })
  await e.wait(ms)
}
const set = (e, cells) => e.agent(Object.entries(cells).map(([cell, input]) => ({ command: 'cell.set', params: { cell, input } })))
const input = async (e, ref) => (await e.ask('cell.get', { cell: ref }))?.input ?? ''
const style = async (e, ref) => (await e.ask('cell.get', { cell: ref }))?.style ?? {}
const sheetInfo = async (e) => (await e.layout()).sheet
/** A press, moves and a release from one cell to another, with `keys` held. */
async function drag(e, from, to, keys = []) {
  const a = typeof from === 'string' ? await e.cellPoint(from) : from
  const b = typeof to === 'string' ? await e.cellPoint(to) : to
  for (const key of keys) await e.page.keyboard.down(key)
  await e.page.mouse.move(a.x, a.y)
  await e.page.mouse.down()
  await e.page.mouse.move(b.x, b.y, { steps: 8 })
  await e.wait(100)
  await e.page.mouse.up()
  for (const key of keys) await e.page.keyboard.up(key)
  await e.wait(250)
}
/** A click on a cell with `keys` held (Shift, Cmd), waiting for the selection to change. */
async function clickWith(e, ref, keys) {
  const before = (await e.details()).selection
  const at = await e.cellPoint(ref)
  for (const key of keys) await e.page.keyboard.down(key)
  await e.page.mouse.click(at.x, at.y)
  for (const key of keys) await e.page.keyboard.up(key)
  await e.until(async () => (await e.details()).selection !== before, 30)
}
/** The middle of a column's heading (`C`) and of a row's heading (`7`) on the page. */
const columnHeading = async (e, column) => {
  const at = await e.cellPoint(`${column}1`)
  const { pins } = await e.canvasState()
  const box = await e.surface()
  return { x: at.x, y: box.y + ((pins?.top ?? 20) / 2) * (await e.canvasState()).view.zoom }
}
const rowHeading = async (e, row) => {
  const at = await e.cellPoint(`A${row}`)
  const { pins, view } = await e.canvasState()
  const box = await e.surface()
  return { x: box.x + ((pins?.left ?? 40) / 2) * view.zoom, y: at.y }
}
/** Wheels the grid, as a person would, until the cell `ref` is well inside the view (the segments' rows go below the grid of a 1000-pixel window). */
async function reveal(e, ref) {
  const box = await e.surface()
  for (let index = 0; index < 10; index += 1) {
    const at = await e.cellPoint(ref)
    if (at.y > box.y + 40 && at.y < box.y + box.height - 60) return
    await e.page.mouse.move(box.x + box.width / 2, box.y + box.height / 2)
    await e.page.mouse.wheel(0, at.y - (box.y + box.height / 2))
    await e.wait(250)
  }
  throw new Error(`${ref} does not come into view`)
}
/** Opens a ribbon tab and clicks `testId` in its ribbon. */
async function ribbon(e, tab, testId) {
  await e.kit.getByTestId(`ribbon-tab-${tab}`).click()
  await e.wait(250)
  await e.kit.getByTestId(testId).first().click()
  await e.wait(300)
}
const menuItem = (e, text) => e.kit.locator('[role=menu] [role^=menuitem]').filter({ hasText: text }).first()
/**
 * Setup between segments: no dialog, no edit, the view at the top-left, the first sheet, and the
 * segments' rows (21–60, under the sample's table and chart) emptied by the agent.
 */
async function fresh(e) {
  await e.page.keyboard.press('Escape')
  await e.page.keyboard.press('Escape')
  await e.wait(150)
  await e.agent([{ command: 'cell.unmerge', params: { range: 'A21:T60' } }])
  await e.agent([{ command: 'edit.clearAll', params: { range: 'A21:T60' } }])
  const hidden = (await sheetInfo(e)).hiddenColumns ?? []
  if (hidden.length) await e.agent([{ command: 'column.show', params: { cols: hidden.join(',') } }])
  await e.home()
}

const list = [
  // S1. Open an .xlsx: the host opens it; the first cell is shown selected and already has the keyboard.
  ['s01-open', async (e) => {
    const shown = await e.details()
    assert.equal(shown.active, 'A1', 'A1 is active')
    assert.equal(await e.active(), 'textarea.kui-text-sink', 'the grid has the keyboard at once')
    assert(shown.used, 'the file\'s cells are there')
  }],
  // S2. Have a look round: the wheel scrolls down, Shift+wheel sideways, an arrow key brings the
  // active cell back. (Scrolling stops on any pixel, not on whole rows.)
  ['s02-scroll', async (e) => {
    await fresh(e)
    const box = await e.surface()
    await e.page.mouse.move(box.x + box.width / 2, box.y + box.height / 2)
    await e.page.mouse.wheel(0, 600)
    await e.until(async () => (await e.canvasState()).view.y > 300, 30)
    assert((await e.canvasState()).view.y > 300, 'the wheel scrolls down')
    await e.page.keyboard.down('Shift')
    await e.page.mouse.wheel(0, 400)
    await e.page.keyboard.up('Shift')
    await e.until(async () => (await e.canvasState()).view.x > 100, 30)
    assert((await e.canvasState()).view.x > 100, 'Shift+wheel scrolls sideways')
    await e.home()
  }],
  // S3. Zoom: Ctrl+wheel 15 points a notch, the status bar's + 10 points, its menu back to 100%.
  ['s03-zoom', async (e) => {
    await fresh(e)
    const box = await e.surface()
    await e.page.mouse.move(box.x + 300, box.y + 200)
    await e.page.keyboard.down('Control')
    await e.page.mouse.wheel(0, -100)
    await e.page.keyboard.up('Control')
    await e.until(async () => (await e.zoom()) === 115, 30)
    assert.equal(await e.zoom(), 115, 'Ctrl+wheel: 115%')
    await e.kit.getByTestId('sheet-zoom-in').click()
    await e.until(async () => (await e.zoom()) === 120, 30)
    assert.equal(await e.zoom(), 120, '+ goes to the next ten')
    await e.kit.getByTestId('kit-zoom-menu').click()
    await menuItem(e, /^100%$/).click()
    await e.until(async () => (await e.zoom()) === 100, 30)
    assert.equal(await e.zoom(), 100, 'the percentage\'s menu goes back to 100%')
  }],
  // S4. Click a cell, type a number, Enter to the next one down; one undo step per entry.
  ['s04-type-enter', async (e) => {
    await fresh(e)
    await e.click('A23')
    const before = (await e.ask('history.list'))?.undo?.length ?? null
    await type(e, '42')
    await press(e, 'Enter')
    await e.until(async () => (await e.value('A23')) === 42, 30)
    assert.equal(await e.value('A23'), 42, 'typed straight into the cell')
    assert.equal((await e.details()).active, 'A24', 'Enter goes down')
    if (before != null) assert.equal((await e.ask('history.list')).undo.length, before + 1, 'one undo step')
    await press(e, 'Shift+Enter')
    assert.equal((await e.details()).active, 'A23', 'Shift+Enter goes up')
  }],
  // S5. A row by Tab, Enter back to the column it started in; Enter walks a selection.
  ['s05-tab-enter', async (e) => {
    await fresh(e)
    await e.click('A26')
    for (const value of ['a', 'b', 'c']) {
      await type(e, value)
      await press(e, 'Tab')
    }
    await press(e, 'Enter')
    assert.equal((await e.details()).active, 'A27', 'Enter after Tabs goes back to column A')
    await drag(e, 'A26', 'B27')
    await press(e, 'Enter')
    await press(e, 'Enter')
    const shown = await e.details()
    assert.deepEqual([shown.selection, shown.active], ['A26:B27', 'B26'], 'Enter walks down the selection\'s column, then the next')
  }],
  // S6. Change a few characters: a double-click puts the caret where it was pressed; F2 at the end.
  ['s06-double-click-edit', async (e) => {
    await fresh(e)
    const text = 'abcdefghijklmnop'
    await set(e, { C23: text })
    await e.click('C23')
    const left = await e.cellPoint('C23', { fx: 0.12 })
    await e.page.mouse.dblclick(left.x, left.y)
    await e.until(async () => (await e.details()).editing === true, 30)
    const caret = (await e.details()).editCaret
    assert(caret > 0 && caret < text.length, `the caret is where the cell was double-clicked (${caret})`)
    await type(e, 'X')
    await press(e, 'Enter')
    await e.until(async () => (await input(e, 'C23')) !== text, 30)
    assert.equal((await input(e, 'C23')).length, text.length + 1, 'one character went in, in the middle')
    assert.notEqual(await input(e, 'C23'), `${text}X`)
    await e.click('C23')
    await press(e, 'F2')
    assert.equal((await e.details()).editCaret, text.length + 1, 'F2: the caret at the end')
    await press(e, 'Escape')
  }],
  // S7. Typed the wrong thing: Escape puts the cell back, with no undo step.
  ['s07-escape', async (e) => {
    await fresh(e)
    await set(e, { C25: 'keep' })
    await e.click('C25')
    const before = JSON.stringify(await e.ask('history.list'))
    await type(e, 'oops')
    assert.equal((await e.details()).editing, true)
    await press(e, 'Escape')
    assert.equal((await e.details()).editing, false, 'Escape leaves the cell')
    assert.equal(await e.value('C25'), 'keep', 'as it was')
    assert.equal(JSON.stringify(await e.ask('history.list')), before, 'no undo step')
  }],
  // S8. Chinese: the pinyin shows in the cell as it is composed, the chosen text goes in.
  // Compositions are Chromium's (DevTools); in WebKit the typed Chinese text itself goes in.
  ['s08-chinese', async (e) => {
    await fresh(e)
    await e.click('C27')
    if (e.which === 'chromium') {
      const cdp = await e.page.context().newCDPSession(e.page)
      await cdp.send('Input.imeSetComposition', { text: 'zhong', selectionStart: 5, selectionEnd: 5 })
      await e.until(async () => (await e.details()).preedit?.text === 'zhong', 30)
      assert.equal((await e.details()).preedit?.text, 'zhong', 'the composition shows in the cell')
      await cdp.send('Input.insertText', { text: '中文' })
      await e.wait(300)
    } else await e.page.keyboard.insertText('中文')
    await press(e, 'Enter')
    await e.until(async () => (await e.value('C27')) === '中文', 30)
    assert.equal(await e.value('C27'), '中文', 'the chosen text is in the cell')
  }],
  // S9. Drag a range, Shift+click to stretch it, Cmd+click to add a cell, Cmd+click it again to take it out.
  ['s09-select', async (e) => {
    await fresh(e)
    await drag(e, 'E23', 'F25')
    assert.equal((await e.details()).selection, 'E23:F25', 'a drag selects')
    await clickWith(e, 'G27', ['Shift'])
    assert.equal((await e.details()).selection, 'E23:G27', 'Shift+click stretches it')
    await clickWith(e, 'I29', [mod])
    assert.match((await e.details()).selection, /I29/, 'Cmd+click adds a cell')
    await clickWith(e, 'I29', [mod])
    assert.doesNotMatch((await e.details()).selection, /I29/, 'Cmd+click on it takes it out')
  }],
  // S10. Whole columns, rows, the sheet: a heading click, a drag along headings, Cmd+A twice.
  ['s10-whole', async (e) => {
    await fresh(e)
    const c = await columnHeading(e, 'C')
    await e.page.mouse.click(c.x, c.y)
    await e.until(async () => (await e.details()).selection === 'C:C', 30)
    assert.equal((await e.details()).selection, 'C:C', 'a column heading selects the column')
    const d = await columnHeading(e, 'E')
    await drag(e, c, d)
    assert.equal((await e.details()).selection, 'C:E', 'a drag along the headings selects columns')
    const r = await rowHeading(e, 4)
    await e.page.mouse.click(r.x, r.y)
    await e.until(async () => (await e.details()).selection === '4:4', 30)
    assert.equal((await e.details()).selection, '4:4', 'a row heading selects the row')
    await e.click('B3')
    await press(e, 'ControlOrMeta+a')
    const first = (await e.details()).selection
    await press(e, 'ControlOrMeta+a')
    const second = (await e.details()).selection
    assert.notEqual(first, second, 'the first Cmd+A takes the data round the cell, the second the sheet')
    assert.match(second, /1048576|XFD|^1:|^A:/, `the whole sheet (${second})`)
  }],
  // S11. Arrows; Cmd+arrow to the data's edge, Cmd+Shift+arrow selecting there; Home to column A.
  ['s11-keys', async (e) => {
    await fresh(e)
    await e.agent([{ command: 'range.setValues', params: { range: 'K23:K32', values: Array.from({ length: 10 }, (_, i) => [i]) } }])
    await e.click('K23')
    await press(e, 'ArrowRight')
    await press(e, 'ArrowLeft')
    assert.equal((await e.details()).active, 'K23')
    await press(e, 'ControlOrMeta+ArrowDown')
    assert.equal((await e.details()).active, 'K32', 'Cmd+Down to the last value')
    await press(e, 'ControlOrMeta+Shift+ArrowUp')
    assert.equal((await e.details()).selection, 'K23:K32', 'Cmd+Shift+Up selects to the first')
    await press(e, 'Home')
    assert.equal((await e.details()).active, 'A32', 'Home goes to column A')
  }],
  // S12. A sum: type =SUM(, drag the range, Enter closes the bracket.
  ['s12-sum', async (e) => {
    await fresh(e)
    await e.agent([{ command: 'range.setValues', params: { range: 'M23:M26', values: [[1], [2], [3], [4]] } }])
    await e.click('M28')
    await type(e, '=SUM(')
    await drag(e, 'M23', 'M26')
    await press(e, 'Enter', 400)
    await e.until(async () => (await e.value('M28')) === 10, 30)
    assert.equal(await input(e, 'M28'), '=SUM(M23:M26)', 'the dragged range went in, the bracket was closed')
    assert.equal(await e.value('M28'), 10)
  }],
  // S13. Make a reference absolute: F4 while typing it.
  ['s13-f4', async (e) => {
    await fresh(e)
    await e.click('M29')
    await type(e, '=M23')
    await press(e, 'F4')
    await press(e, 'Enter', 400)
    await e.until(async () => (await input(e, 'M29')) === '=$M$23', 30)
    assert.equal(await input(e, 'M29'), '=$M$23', 'F4 made it absolute')
  }],
  // S14. A wrong formula: Enter keeps it open and says why.
  ['s14-bad-formula', async (e) => {
    await fresh(e)
    await e.click('M30')
    await type(e, '=SUM(M23:M26))+')
    await press(e, 'Enter', 400)
    const shown = await e.details()
    assert.equal(shown.editing, true, 'still typing: the draft is kept')
    assert.equal(await input(e, 'M30'), '', 'nothing went in')
    assert(await e.kit.getByTestId('sheet-formula-error').isVisible().catch(() => false), 'the reason is shown')
    await press(e, 'Escape')
  }],
  // S15. The fill handle: a single number counts on, a weekday follows, a double-click fills beside the data.
  ['s15-fill', async (e) => {
    await fresh(e)
    await set(e, { O23: '5', P23: 'Monday' })
    await e.click('O23')
    await clickWith(e, 'P23', ['Shift'])
    const corner = await e.cellPoint('P23', { fx: 1, fy: 1 })
    await e.page.mouse.move(corner.x - 1, corner.y - 1)
    await e.until(async () => (await e.cursor()) === 'crosshair', 20)
    await drag(e, { x: corner.x - 1, y: corner.y - 1 }, 'P25')
    await e.until(async () => (await e.value('O25')) === 7, 30)
    assert.deepEqual([await e.value('O24'), await e.value('O25'), await e.value('P25')], [6, 7, 'Wednesday'], '5 → 6, 7; Monday → Wednesday')
    await e.agent([{ command: 'range.setValues', params: { range: 'Q23:Q28', values: [[1], [2], [3], [4], [5], [6]] } }, { command: 'cell.set', params: { cell: 'R23', input: '=Q23*2' } }])
    await e.click('R23')
    const handle = await e.cellPoint('R23', { fx: 1, fy: 1 })
    await e.page.mouse.move(handle.x - 1, handle.y - 1)
    await e.page.mouse.dblclick(handle.x - 1, handle.y - 1)
    await e.until(async () => (await e.value('R28')) === 12, 30)
    assert.equal(await e.value('R28'), 12, 'a double-click fills down to the data\'s last row')
  }],
  // S16. Copy and paste: Cmd+C marks the copy with ants, Cmd+V pastes, again, a twice-as-large target tiles.
  ['s16-copy-paste', async (e) => {
    await fresh(e)
    await set(e, { A33: '1', B33: '2' })
    await drag(e, 'A33', 'B33')
    await press(e, 'ControlOrMeta+c', 400)
    await e.until(async () => ((await e.marks())?.frames ?? []).some((item) => item.dashed), 30)
    assert(((await e.marks())?.frames ?? []).some((item) => item.dashed), 'ants round the copy')
    await reveal(e, 'C37')
    await e.click('A35')
    await press(e, 'ControlOrMeta+v', 400)
    await e.click('A36')
    await press(e, 'ControlOrMeta+v', 400)
    await drag(e, 'C37', 'F37')
    await press(e, 'ControlOrMeta+v', 400)
    await e.until(async () => (await e.value('F37')) === 2, 30)
    assert.deepEqual([await e.value('B35'), await e.value('B36'), await e.value('E37'), await e.value('F37')], [2, 2, 1, 2], 'pasted twice, then tiled')
    await press(e, 'Escape')
  }],
  // S16, from the menu: the cell menu's Paste reads the clipboard, which WebKit (and a browser
  // whose permission was refused) keeps from a menu: the editor says to press ⌘V, not the
  // browser's own words (found by hand in a headed WebKit).
  ['s16-menu-paste-blocked', async (e) => {
    await fresh(e)
    if (e.which === 'chromium') await e.page.context().clearPermissions()
    try {
      await set(e, { A33: 'copied' })
      await e.click('A33')
      await press(e, 'ControlOrMeta+c', 400)
      await e.click('C33')
      const at = await e.cellPoint('C33')
      await e.page.mouse.click(at.x, at.y, { button: 'right' })
      await e.until(() => e.kit.getByTestId('sheet-clipboard-paste').isVisible(), 30)
      await e.kit.getByTestId('sheet-clipboard-paste').click()
      const toast = e.kit.locator('[data-sonner-toast], .kui-toast, [role=alert]').filter({ hasText: /⌘V/ })
      await e.until(() => toast.first().isVisible(), 40)
      assert(await toast.first().isVisible(), 'the editor says to press ⌘V')
      await press(e, 'Escape')
    } finally {
      if (e.which === 'chromium') await e.page.context().grantPermissions(['clipboard-read', 'clipboard-write'])
    }
  }],
  // S17. Values only, or transposed: Home › Paste's menu (Paste Values), and Paste Special (Ctrl+Cmd+V).
  // (No paste options button after a paste: not done.)
  ['s17-paste-special', async (e) => {
    await fresh(e)
    await set(e, { E33: '=1+1', F33: '3' })
    await e.click('E33')
    await press(e, 'ControlOrMeta+c', 400)
    await e.click('H33')
    await e.kit.getByTestId('ribbon-tab-home').click()
    await e.kit.getByTestId('sheet-paste').first().click()
    await e.wait(300)
    await menuItem(e, /Paste Values|Values/).click()
    await e.until(async () => (await e.value('H33')) === 2, 30)
    assert.equal(await input(e, 'H33'), '2', 'the value, not the formula')
    await drag(e, 'E33', 'F33')
    await press(e, 'ControlOrMeta+c', 400)
    await e.click('I33')
    await press(e, mod === 'Meta' ? 'Control+Meta+v' : 'Control+Alt+v', 500)
    await e.until(() => e.kit.getByTestId('sheet-paste-special').isVisible(), 30)
    assert(await e.kit.getByTestId('sheet-paste-special').isVisible(), 'Paste Special opens')
    await e.kit.getByTestId('sheet-paste-transpose').check()
    await e.kit.getByTestId('sheet-paste-special').getByRole('button', { name: /^OK$|^Paste$/ }).first().click()
    await e.until(async () => (await e.value('I34')) === 3, 30)
    assert.equal(await e.value('I34'), 3, 'transposed: the row went down a column')
    await press(e, 'Escape')
  }],
  // S18. Move a block: drag its border; Cmd+drag copies; cut and paste follows references.
  ['s18-move', async (e) => {
    await fresh(e)
    await set(e, { K34: 'm', K35: '=K34' })
    await e.click('K34')
    const edge = await e.cellPoint('K34', { fx: 0.5, fy: 0.02 })
    const to = await e.cellPoint('M34', { fx: 0.5, fy: 0.02 })
    await drag(e, edge, to)
    await e.until(async () => (await e.value('M34')) === 'm', 30)
    assert.deepEqual([await e.value('K34'), await e.value('M34'), await input(e, 'K35')], [null, 'm', '=M34'], 'moved, and the reference followed')
    const edge2 = await e.cellPoint('M34', { fx: 0.5, fy: 0.02 })
    const to2 = await e.cellPoint('O34', { fx: 0.5, fy: 0.02 })
    await drag(e, edge2, to2, [mod])
    await e.until(async () => (await e.value('O34')) === 'm', 30)
    assert.deepEqual([await e.value('M34'), await e.value('O34')], ['m', 'm'], 'Cmd+drag copies')
  }],
  // S19. Undo a few steps, redo with Cmd+Y and Cmd+Shift+Z.
  ['s19-undo-redo', async (e) => {
    await fresh(e)
    await e.click('Q33')
    for (const value of ['1', '2', '3']) {
      await type(e, value)
      await press(e, 'Enter')
    }
    await press(e, 'ControlOrMeta+z', 400)
    await press(e, 'ControlOrMeta+z', 400)
    await e.until(async () => (await e.value('Q34')) == null, 30)
    assert.deepEqual([await e.value('Q33'), await e.value('Q34')], [1, null], 'two undos')
    await press(e, 'ControlOrMeta+y', 400)
    await press(e, 'ControlOrMeta+Shift+z', 400)
    await e.until(async () => (await e.value('Q35')) === 3, 30)
    assert.deepEqual([await e.value('Q34'), await e.value('Q35')], [2, 3], 'Cmd+Y and Cmd+Shift+Z redo')
  }],
  // S20. A column wider by dragging its heading's edge (a readout while dragging); a double-click fits it.
  ['s20-column-width', async (e) => {
    await fresh(e)
    const right = await e.cellPoint('S1', { fx: 1 })
    const y = (await columnHeading(e, 'S')).y
    await e.page.mouse.move(right.x, y)
    await e.page.mouse.down()
    await e.page.mouse.move(right.x + 60, y, { steps: 6 })
    await e.wait(150)
    const readout = ((await e.marks())?.texts ?? []).some((item) => /\d/.test(item.text))
    await e.page.mouse.up()
    await e.wait(300)
    const wide = (await sheetInfo(e)).colWidths?.S
    assert(wide > 100, `the drag made S wider (${wide})`)
    assert(readout, 'a width readout while dragging')
    await set(e, { S36: 'x' })
    const edge = await e.cellPoint('S1', { fx: 1 })
    await e.page.mouse.dblclick(edge.x, y)
    await e.until(async () => ((await sheetInfo(e)).colWidths?.S ?? 0) < wide, 30)
    assert(((await sheetInfo(e)).colWidths?.S ?? 0) < wide, 'a double-click fits it to its contents')
  }],
  // S21. Insert a row from the row heading's menu (Insert rows above); Cmd+Shift+= with whole rows inserts at once.
  ['s21-insert-delete', async (e) => {
    await fresh(e)
    await set(e, { A38: 'below' })
    await reveal(e, 'A38')
    const r = await rowHeading(e, 37)
    await e.page.mouse.click(r.x, r.y)
    await e.until(async () => /^(A37:|37:37)/.test((await e.details()).selection), 30)
    await e.page.mouse.click(r.x, r.y, { button: 'right' })
    await e.until(() => e.kit.getByTestId('sheet-grid-menu').isVisible(), 30)
    // The two items with a count box: Insert rows above.
    await e.kit.getByTestId('sheet-grid-insert-rows-above').click({ position: { x: 14, y: 10 } })
    await e.until(async () => (await e.value('A39')) === 'below', 30)
    assert.equal(await e.value('A39'), 'below', 'a row went in above')
    await press(e, 'ControlOrMeta+Shift+Equal', 400)
    await e.until(async () => (await e.value('A40')) === 'below', 30)
    assert.equal(await e.value('A40'), 'below', 'Cmd+Shift+= with the row selected inserts at once')
    await press(e, 'ControlOrMeta+Minus', 400)
    await e.until(async () => (await e.value('A39')) === 'below', 30)
    assert.equal(await e.value('A39'), 'below', 'Cmd+- deletes it')
  }],
  // S22. Hide columns and show them again: Cmd+0, Cmd+Shift+0; the heading's menu.
  ['s22-hide', async (e) => {
    await fresh(e)
    await e.click('R23')
    await press(e, 'ControlOrMeta+0', 400)
    await e.until(async () => ((await sheetInfo(e)).hiddenColumns ?? []).includes('R'), 30)
    assert(((await sheetInfo(e)).hiddenColumns ?? []).includes('R'), 'Cmd+0 hides the column')
    await drag(e, 'Q23', 'S23')
    await press(e, 'ControlOrMeta+Shift+0', 400)
    await e.until(async () => !((await sheetInfo(e)).hiddenColumns ?? []).includes('R'), 30)
    assert(!((await sheetInfo(e)).hiddenColumns ?? []).includes('R'), 'Cmd+Shift+0 across it shows it again')
    const c = await columnHeading(e, 'R')
    await e.page.mouse.click(c.x, c.y)
    await e.page.mouse.click(c.x, c.y, { button: 'right' })
    await e.until(() => e.kit.getByTestId('sheet-grid-menu').isVisible(), 30)
    await e.kit.getByTestId('sheet-grid-menu').getByText(/^Hide$/).first().click()
    await e.until(async () => ((await sheetInfo(e)).hiddenColumns ?? []).includes('R'), 30)
    assert(((await sheetInfo(e)).hiddenColumns ?? []).includes('R'), 'the heading\'s menu hides it')
    await press(e, 'ControlOrMeta+z', 400)
  }],
  // S23. A header bold, filled, bordered, centred, from Home's row.
  ['s23-format', async (e) => {
    await fresh(e)
    await set(e, { J23: 'Head', K23: 'Head' })
    await drag(e, 'J23', 'K23')
    await ribbon(e, 'home', 'sheet-cmd-format.bold')
    await ribbon(e, 'home', 'sheet-fill-apply')
    await ribbon(e, 'home', 'sheet-cmd-format.alignCenter')
    await ribbon(e, 'home', 'sheet-borders')
    await menuItem(e, /All Borders/).click()
    await e.wait(300)
    const s = await style(e, 'K23')
    assert.equal(s.font?.bold, true, 'bold')
    assert(s.fill?.color, 'filled')
    assert.match(JSON.stringify(s.alignment ?? s.align ?? s), /[Cc]enter/, 'centred')
    assert.match(JSON.stringify(s.border ?? s.borders ?? {}), /[Tt]hin|style/, 'bordered')
  }],
  // S24. Number formats: the dropdown, more decimals, Cmd+1's Format Cells.
  ['s24-number-format', async (e) => {
    await fresh(e)
    await set(e, { L25: '0.256' })
    await e.click('L25')
    await e.kit.getByTestId('ribbon-tab-home').click()
    await e.kit.getByTestId('sheet-number-format').selectOption({ label: 'Percentage' })
    await e.until(async () => /%/.test(JSON.stringify(await e.ask('cell.get', { cell: 'L25' }))), 30)
    assert.equal((await e.ask('cell.get', { cell: 'L25' })).text, '25.60%', 'shown as a percentage')
    await press(e, 'ControlOrMeta+1', 500)
    await e.until(() => e.kit.getByTestId('fc-ok').isVisible(), 30)
    assert(await e.kit.getByTestId('fc-ok').isVisible(), 'Cmd+1 opens Format Cells')
    await e.kit.getByTestId('fc-cancel').click()
  }],
  // S25. The format painter: one click paints once; Escape puts it down.
  ['s25-painter', async (e) => {
    await fresh(e)
    await set(e, { N25: 'src', N27: 'dst' })
    await e.agent([{ command: 'select.set', params: { range: 'N25' } }, { command: 'format.bold', params: {} }])
    await e.click('N25')
    await ribbon(e, 'home', 'sheet-format-painter')
    await e.until(async () => (await e.details()).formatPainter === 'once', 30)
    await e.click('N27')
    await e.until(async () => (await style(e, 'N27')).font?.bold === true, 30)
    assert.equal((await style(e, 'N27')).font?.bold, true, 'the click painted the format')
    assert.equal((await e.details()).formatPainter ?? null, null, 'and put the painter down')
  }],
  // S26. Merge and centre a heading: with more than one value it asks first.
  ['s26-merge', async (e) => {
    await fresh(e)
    await set(e, { P30: 'a', Q30: 'b' })
    await drag(e, 'P30', 'Q30')
    await ribbon(e, 'home', 'sheet-merge')
    await menuItem(e, /^Merge & Center$/).click()
    await e.until(() => e.kit.getByTestId('sheet-merge-confirm').isVisible(), 30)
    assert(await e.kit.getByTestId('sheet-merge-confirm').isVisible(), 'it asks first')
    await e.kit.getByTestId('sheet-merge-confirm-ok').click()
    await e.until(async () => ((await sheetInfo(e)).merges ?? []).includes('P30:Q30'), 30)
    assert(((await sheetInfo(e)).merges ?? []).includes('P30:Q30'), 'merged')
  }],
  // S27. Freeze the top row: View › Freeze Panes › Freeze Top Row; the menu names rows.
  ['s27-freeze', async (e) => {
    await fresh(e)
    await e.click('C4')
    await ribbon(e, 'view', 'sheet-freeze')
    assert(await e.kit.getByTestId('sheet-freeze-at').isVisible(), 'a choice names the active cell\'s rows and columns')
    await e.kit.getByTestId('sheet-freeze-top-row').click()
    await e.until(async () => (await e.details()).freeze?.[0] === 1, 30)
    assert.deepEqual((await e.details()).freeze, [1, 0], 'the top row is frozen')
    await ribbon(e, 'view', 'sheet-freeze')
    await e.kit.getByTestId('sheet-freeze-off').click()
    await e.until(async () => (await e.details()).freeze?.[0] === 0, 30)
  }],
  // S28. Sort by a click and the Sort button; Cmd+Shift+L filters, a header's button lists the values.
  ['s28-sort-filter', async (e) => {
    await fresh(e)
    await e.agent([{ command: 'range.setValues', params: { range: 'C30:D33', values: [['Name', 'N'], ['c', 3], ['a', 1], ['b', 2]] } }])
    await e.click('D31')
    await ribbon(e, 'home', 'sheet-sort-apply')
    await e.until(async () => (await e.value('C31')) === 'a', 30)
    assert.deepEqual([await e.value('C30'), await e.value('C31'), await e.value('C33')], ['Name', 'a', 'c'], 'sorted by N, the header kept')
    await press(e, 'ControlOrMeta+Shift+l', 500)
    const header = await e.cellPoint('C30', { fx: 1, fy: 1 })
    await e.page.mouse.click(header.x - 8, header.y - 7)
    await e.until(() => e.kit.getByTestId('sheet-filter-menu').isVisible(), 30)
    // The list fills in once the engine answers data.filterValues, after the menu shows.
    assert(await e.until(() => e.kit.getByTestId('sheet-filter-item-b').isVisible(), 30), 'the header\'s button lists the values')
    await press(e, 'Escape')
    await e.click('D31')
    await press(e, 'ControlOrMeta+Shift+l', 500)
  }],
  // S29. Find and replace: Cmd+F, Ctrl+H open the same bar over the grid; the text typed finds the first.
  ['s29-find', async (e) => {
    await fresh(e)
    await set(e, { F30: 'needle', F36: 'needle' })
    await e.click('F22')
    await press(e, 'ControlOrMeta+f', 400)
    await e.until(() => e.kit.getByTestId('sheet-find-bar-input').isVisible(), 30)
    await e.kit.getByTestId('sheet-find-bar-input').fill('needle')
    await e.until(async () => (await e.details()).active === 'F30', 30)
    assert.equal((await e.details()).active, 'F30', 'the text typed finds the first')
    await e.kit.getByTestId('sheet-find-bar-input').fill('')
    await e.click('F22')
    await e.kit.getByTestId('sheet-find-bar-input').fill('needle')
    await press(e, 'Enter', 400)
    assert.equal((await e.details()).active, 'F30', 'Enter after typing finds the first match once')
    await press(e, 'Escape', 300)
    await press(e, REPLACE, 400)
    await e.until(() => e.kit.getByTestId('sheet-find-bar-replace-input').isVisible(), 30)
    await e.kit.getByTestId('sheet-find-bar-input').fill('needle')
    await e.kit.getByTestId('sheet-find-bar-replace-input').fill('pin')
    await e.kit.getByTestId('sheet-find-bar-replace-all').click()
    await e.until(async () => (await e.value('F36')) === 'pin', 30)
    assert.deepEqual([await e.value('F30'), await e.value('F36')], ['pin', 'pin'], 'Replace All')
    await press(e, 'Escape')
  }],
  // S30. A new sheet by +, renamed by a double-click on its tab, moved; Cmd+S saves.
  ['s30-sheets-save', async (e) => {
    await fresh(e)
    const before = (await e.ask('file.inspect')).sheets.map((sheet) => sheet.name)
    await e.kit.getByTestId('sheet-add').click()
    await e.until(async () => (await e.ask('file.inspect')).sheets.length === before.length + 1, 30)
    const added = (await e.ask('file.inspect')).sheets.map((sheet) => sheet.name).find((name) => !before.includes(name))
    assert(added, 'a sheet was added')
    await e.kit.getByTestId(`sheet-tab-${added}`).dblclick()
    await e.until(() => e.kit.getByTestId('sheet-rename').isVisible(), 30)
    await e.kit.getByTestId('sheet-rename').fill('Notes')
    await press(e, 'Enter', 400)
    await e.until(async () => (await e.ask('file.inspect')).sheets.some((sheet) => sheet.name === 'Notes'), 30)
    const first = await e.kit.getByTestId(`sheet-tab-${before[0]}`).boundingBox()
    const notes = await e.kit.getByTestId('sheet-tab-Notes').boundingBox()
    await drag(e, { x: notes.x + notes.width / 2, y: notes.y + notes.height / 2 }, { x: first.x + 4, y: first.y + first.height / 2 })
    await e.until(async () => (await e.ask('file.inspect')).sheets[0].name === 'Notes', 30)
    assert.equal((await e.ask('file.inspect')).sheets[0].name, 'Notes', 'dragged to the front')
    const name = await e.page.evaluate(() => [...window.devHost.files.keys()].find((path) => path.endsWith('.xlsx')))
    const version = await e.page.evaluate((path) => window.devHost.files.get(path)?.version ?? 0, name)
    await press(e, 'ControlOrMeta+s', 400)
    await e.until(async () => (await e.page.evaluate((path) => window.devHost.files.get(path)?.version ?? 0, name)) > version, 60)
    assert((await e.page.evaluate((path) => window.devHost.files.get(path)?.version ?? 0, name)) > version, 'Cmd+S saved')
  }],
]

await segments('first-ten-minutes', list, (which) => open({ which }))
