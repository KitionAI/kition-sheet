// A ribbon button whose command needs a value asks for it in a window of named fields, filled with what is there; one
// whose command finds something shows it, or says that there is nothing; one that arranges objects is grey until they
// are selected; one the editor has nothing behind is not on the ribbon.
// A person's clicks and keys; the engine's state read back.
// node tests/hand/ribbon-answers.mjs [chromium|webkit] [segment…]
import assert from 'node:assert/strict'
import { open, segments } from './harness.mjs'

const body = (e) => e.kit.locator('.kui-ribbon-body')
const showTab = async (e, tab) => {
  await e.kit.getByTestId(`ribbon-tab-${tab}`).click()
  await e.wait(250)
}
const button = (e, name) => body(e).getByRole('button', { name: new RegExp(`^${name.replace(/[&.]/g, '\\$&')}…?$`) })
/** Presses a button of a ribbon tab and answers the window it opens. */
const press = async (e, tab, name, window) => {
  await showTab(e, tab)
  await button(e, name).click()
  const shown = e.kit.getByTestId(window)
  await e.until(() => shown.isVisible(), 50)
  assert(await shown.isVisible(), `${name} opens a window (${await e.kit.locator('.kui-toast, [role=dialog]').allInnerTexts()})`)
  return shown
}
const gone = async (e, window) => {
  await e.until(async () => (await e.kit.getByTestId(window).count()) === 0, 40)
  assert.equal(await e.kit.getByTestId(window).count(), 0, `${window} closes (${await e.kit.getByTestId(window).allInnerTexts()})`)
}
const close = async (e, window) => {
  await e.kit.getByTestId(`${window}-close`).click()
  await gone(e, window)
}
const fill = (e, window, values) => Object.entries(values).reduce((before, [key, value]) => before.then(() => e.kit.getByTestId(`${window}-${key}`).fill(value)), Promise.resolve())
const rows = (e, window) => e.kit.getByTestId(`${window}-list`).getByRole('option').allInnerTexts().then((texts) => texts.map((text) => text.trim().replace(/\s+/g, ' ')))
/** A sheet of its own, with these values from A1. */
const sheet = async (e, name, values) => {
  await e.agent([
    { command: 'sheet.insert', params: { name } },
    { command: 'sheet.activate', params: { sheet: name } },
    ...(values ? [{ command: 'range.setValues', params: { range: 'A1', values } }] : []),
  ])
  // The setup's own context ends with it: the person goes to the sheet by its tab.
  await e.kit.getByTestId(`sheet-tab-${name}`).click()
  await e.until(async () => (await e.details()).sheet === name, 30)
  assert.equal((await e.details()).sheet, name)
  await e.home()
}
const choose = async (e, from, to) => {
  await e.click(from)
  await e.page.keyboard.down('Shift')
  await e.click(to, {}).catch(() => undefined)
  await e.page.keyboard.up('Shift')
  await e.until(async () => (await e.details()).selection === `${from}:${to}`, 30)
}

const list = [
  ['define-name', async (e) => {
    await sheet(e, 'Named', [['North', 3], ['South', 4]])
    // Define Name takes the selected cells.
    await choose(e, 'B1', 'B2')
    await press(e, 'formulas', 'Define Name', 'sheet-define-name')
    assert.equal(await e.kit.getByTestId('sheet-define-name-refersTo').inputValue(), '=Named!B1:B2')
    await e.kit.getByTestId('sheet-define-name-ok').click()
    await e.until(async () => (await e.kit.getByTestId('sheet-define-name-why').innerText()) !== '', 20)
    assert.equal(await e.kit.getByTestId('sheet-define-name-why').innerText(), 'Fill in: Name')
    await fill(e, 'sheet-define-name', { name: 'Regions' })
    await e.page.keyboard.press('Enter')
    await gone(e, 'sheet-define-name')
    // Use in Formula types it.
    await e.click('D4')
    await press(e, 'formulas', 'Use in Formula', 'sheet-use-name')
    await e.kit.getByTestId('sheet-use-name-list').getByRole('option').filter({ hasText: 'Regions' }).click()
    await e.kit.getByTestId('sheet-use-name-insert').click()
    await gone(e, 'sheet-use-name')
    await e.until(async () => /Regions/.test((await e.details()).editText ?? '') || /Regions/.test((await e.details()).content ?? ''), 30)
    const shown = await e.details()
    assert.match(`${shown.editText ?? ''}${shown.content ?? ''}`, /Regions/)
    await e.page.keyboard.press('Escape')
    await e.page.keyboard.press('Escape')
  }],
  ['note', async (e) => {
    await sheet(e, 'Noted', [['Item', 5]])
    await e.click('B1')
    // A note: asked for, and there again the next time.
    await press(e, 'review', 'New Note', 'sheet-note')
    await e.page.keyboard.type('Counted twice')
    await e.kit.getByTestId('sheet-note-ok').click()
    await gone(e, 'sheet-note')
    const notes = async () => (await e.ask('comment.list')).filter((thread) => thread.note).map((thread) => thread.comments[0].body)
    await e.until(async () => (await notes()).includes('Counted twice'), 30)
    assert((await notes()).includes('Counted twice'), JSON.stringify(await notes()))
    await e.click('B1')
    await press(e, 'review', 'New Note', 'sheet-note')
    assert.equal(await e.kit.getByTestId('sheet-note-body').inputValue(), 'Counted twice')
    await e.kit.getByTestId('sheet-note-cancel').click()
    await gone(e, 'sheet-note')
  }],
  ['line-sizes', async (e) => {
    await sheet(e, 'Sizes')
    await e.agent([{ command: 'column.setWidth', params: { cols: 'B:C', width: 90 } }])
    await choose(e, 'B2', 'C2')
    const menu = async (row) => {
      await e.click('B2', { button: 'right' })
      await e.page.keyboard.press('Escape')
      const box = await e.surface()
      const at = await e.cellPoint('B2')
      await e.page.mouse.click(row ? box.x + 15 : at.x, row ? at.y : box.y + 8, { button: 'right' })
      await e.kit.getByTestId('sheet-grid-menu').getByRole('menuitem').filter({ hasText: row ? /^Row Height/ : /^Column Width/ }).click()
    }
    await menu(false)
    const window = e.kit.getByTestId('sheet-column-width')
    await e.until(() => window.isVisible(), 30)
    assert.equal(await window.locator('input, select, textarea').count(), 1, 'only the width is asked for')
    assert.equal(await e.kit.getByTestId('sheet-column-width-size').inputValue(), '90', 'with the present one')
    await e.page.keyboard.type('120')
    await e.page.keyboard.press('Enter')
    await gone(e, 'sheet-column-width')
    const width = async () => (await e.ask('file.inspect')).sheets.find((item) => item.name === 'Sizes').colWidths?.B
    await e.until(async () => (await width()) === 120, 30)
    assert.equal(await width(), 120)
    await menu(true)
    await e.until(() => e.kit.getByTestId('sheet-row-height').isVisible(), 30)
    await e.kit.getByTestId('sheet-row-height-size').fill('5000')
    await e.page.keyboard.press('Enter')
    await e.until(async () => (await e.kit.locator('.kui-toast').count()) > 0, 30)
    assert.match(await e.kit.locator('.kui-toast').first().innerText(), /between 0 and 409.5 points/)
    assert(await e.kit.getByTestId('sheet-row-height').isVisible(), 'the window stays with what was typed')
    await e.kit.getByTestId('sheet-row-height-cancel').click()
  }],
  ['what-if', async (e) => {
    await sheet(e, 'Ask', [['Price', 2], ['Count', 3], ['Total', null]])
    await e.agent([{ command: 'cell.set', params: { cell: 'B3', input: '=B1*B2' } }])
    await e.click('B3')
    await press(e, 'data', 'Goal Seek', 'sheet-goal-seek')
    assert.equal(await e.kit.getByTestId('sheet-goal-seek-set').inputValue(), 'B3', 'the formula cell is the selected one')
    await fill(e, 'sheet-goal-seek', { to: '30', changing: 'count' })
    await e.kit.getByTestId('sheet-goal-seek-ok').click()
    await e.until(async () => (await e.kit.getByTestId('sheet-goal-seek-why').innerText()) !== '', 20)
    assert.match(await e.kit.getByTestId('sheet-goal-seek-why').innerText(), /is not a cell/)
    await fill(e, 'sheet-goal-seek', { changing: 'B2' })
    await e.page.keyboard.press('Enter')
    await gone(e, 'sheet-goal-seek')
    const told = e.kit.getByTestId('sheet-goal-seek-result')
    await e.until(() => told.isVisible(), 30)
    assert.match(await told.innerText(), /with 15 in B2, B3 is 30/)
    await e.page.keyboard.press('Escape')
    await gone(e, 'sheet-goal-seek-result')
    assert.equal(await e.value('B2'), 15)

    await e.agent([{ command: 'range.setValues', params: { range: 'D2', values: [[1], [2]] } }, { command: 'cell.set', params: { cell: 'E1', input: '=B1*B2' } }])
    await choose(e, 'D1', 'E3')
    await press(e, 'data', 'Data Table', 'sheet-data-table')
    assert.equal(await e.kit.getByTestId('sheet-data-table-range').inputValue(), 'D1:E3')
    await fill(e, 'sheet-data-table', { columnInput: 'B1' })
    await e.kit.getByTestId('sheet-data-table-ok').click()
    await gone(e, 'sheet-data-table')
    await e.until(async () => (await e.value('E3')) === 30, 30)
    assert.deepEqual([await e.value('E2'), await e.value('E3')], [15, 30])
  }],
  ['sparkline', async (e) => {
    await sheet(e, 'Lines', [[1, 4, 2, 5]])
    await choose(e, 'A1', 'D1')
    await press(e, 'insert', 'Sparklines', 'sheet-sparkline')
    assert.deepEqual([await e.kit.getByTestId('sheet-sparkline-range').inputValue(), await e.kit.getByTestId('sheet-sparkline-location').inputValue()], ['A1:D1', 'E1'])
    await e.kit.getByTestId('sheet-sparkline-ok').click()
    await gone(e, 'sheet-sparkline')
    const made = async () => JSON.stringify((await e.ask('file.inspect')).sheets.find((item) => item.name === 'Lines').sparklines ?? null)
    await e.until(async () => /E1/.test(await made()), 30)
    assert.match(await made(), /E1/)
  }],
]

// Wide enough for every group of every tab to be drawn in full.
await segments('ribbon-answers', list, (which) => open({ which, width: 2200 }))
