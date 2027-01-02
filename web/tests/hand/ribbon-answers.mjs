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
/** Chooses a row of a ribbon menu and answers the window it opens. */
const pressRow = async (e, tab, menu, name, window) => {
  await showTab(e, tab)
  await button(e, menu).click()
  await e.kit.getByRole('menuitem', { name: new RegExp(`^${name}…?$`) }).click()
  const shown = e.kit.getByTestId(window)
  await e.until(() => shown.isVisible(), 50)
  assert(await shown.isVisible(), `${name} opens a window (${await e.kit.locator('.kui-toast, [role=dialog]').allInnerTexts()})`)
  return shown
}
const why = async (e, window) => {
  const line = e.kit.getByTestId(`${window}-why`)
  await e.until(async () => (await line.innerText()) !== '', 20)
  return line.innerText()
}
/** What-If Analysis has Scenario Manager among its rows, or a button of its own in a wide window. */
const openScenarios = async (e, row) => {
  await showTab(e, 'data')
  if (!(await button(e, 'Scenario Manager').count())) return row('What-If Analysis', 'Scenario Manager', 'sheet-scenarios')
  return press(e, 'data', 'Scenario Manager', 'sheet-scenarios')
}
/** Waits for a notice and closes it. */
const said = async (e, pattern) => {
  const toast = e.kit.locator('.kui-toast').filter({ hasText: pattern })
  assert(await e.until(async () => (await toast.count()) > 0, 40), `${pattern} is said (${await e.kit.locator('.kui-toast').allInnerTexts()})`)
  await toast.first().locator('.kui-toast-close').click()
  await e.until(async () => (await toast.count()) === 0, 20)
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
  ['function-categories', async (e) => {
    await sheet(e, 'Functions', [['One', 2]])
    await e.click('C1')
    for (const [name, category] of [['Financial', 'financial'], ['Logical', 'logical'], ['Text', 'text'], ['Date & Time', 'dateTime'], ['Lookup & Reference', 'lookup'], ['Math & Trig', 'mathTrig'], ['More Functions', 'statistical']]) {
      await press(e, 'formulas', name, 'sheet-insert-function')
      assert.equal(await e.kit.getByTestId('sheet-insert-function-category').inputValue(), category, `${name} shows its functions`)
      assert((await e.kit.getByTestId('sheet-insert-function').getByRole('option').count()) > 3)
      await e.page.keyboard.press('Escape')
      await gone(e, 'sheet-insert-function')
    }
  }],
  ['define-name', async (e) => {
    await sheet(e, 'Named', [['North', 3], ['South', 4]])
    // Define Name takes the selected cells.
    await choose(e, 'B1', 'B2')
    await press(e, 'formulas', 'Define Name', 'sheet-define-name')
    assert.equal(await e.kit.getByTestId('sheet-define-name-refersTo').inputValue(), '=Named!$B$1:$B$2', 'the cells stay the same wherever the name is used')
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
  ['name-manager', async (e) => {
    await sheet(e, 'Managed', [['East', 3], ['West', 4]])
    await e.click('D4')
    const none = await press(e, 'formulas', 'Name Manager', 'sheet-names')
    if (!(await none.getByTestId('sheet-names-list').count())) assert.match(await none.innerText(), /no names yet/)
    await e.kit.getByTestId('sheet-names-new').click()
    await e.until(() => e.kit.getByTestId('sheet-define-name').isVisible(), 30)
    await e.page.keyboard.press('Escape')
    await gone(e, 'sheet-define-name')
    // It lists the names, and goes to the one chosen.
    await e.agent([{ command: 'name.define', params: { name: 'Sides', refersTo: '=Managed!$B$1:$B$2' } }])
    const row = () => e.kit.getByTestId('sheet-names-list').getByRole('option').filter({ hasText: 'Sides' })
    await press(e, 'formulas', 'Name Manager', 'sheet-names')
    assert.match((await rows(e, 'sheet-names')).find((text) => text.startsWith('Sides')) ?? '', /^Sides =Managed!\$B\$1:\$B\$2 · Workbook/)
    await row().click()
    await e.kit.getByTestId('sheet-names-go').click()
    await gone(e, 'sheet-names')
    await e.until(async () => (await e.details()).selection === 'B1:B2', 30)
    assert.equal((await e.details()).selection, 'B1:B2')
    // Deleted there, it is gone from the list.
    await press(e, 'formulas', 'Name Manager', 'sheet-names')
    await row().click()
    await e.kit.getByTestId('sheet-names-delete').click()
    await e.until(async () => !(await e.ask('name.manage')).some((item) => item.name === 'Sides'), 30)
    assert(!(await e.ask('name.manage')).some((item) => item.name === 'Sides'))
    await e.until(async () => !(await e.kit.getByTestId('sheet-names').innerText()).includes('Sides'), 30)
    await close(e, 'sheet-names')
  }],
  ['name-taken', async (e) => {
    await sheet(e, 'Taken', [['North', 3], ['South', 4]])
    await e.agent([{ command: 'name.define', params: { name: 'Quota', refersTo: '=Taken!$A$1', comment: 'For the year' } }])
    const quota = async () => {
      const { refersTo, comment } = (await e.ask('name.manage')).find((item) => item.name === 'Quota')
      return [refersTo, comment]
    }
    // A name that is there is not replaced.
    await e.click('B2')
    await press(e, 'formulas', 'Define Name', 'sheet-define-name')
    await fill(e, 'sheet-define-name', { name: 'quota' })
    await e.page.keyboard.press('Enter')
    await e.until(async () => (await e.kit.getByTestId('sheet-define-name-why').innerText()) !== '', 20)
    assert.match(await e.kit.getByTestId('sheet-define-name-why').innerText(), /“Quota” stands for =Taken!\$A\$1 already/)
    assert.deepEqual(await quota(), ['=Taken!$A$1', 'For the year'])
    await e.kit.getByTestId('sheet-define-name-cancel').click()
    await gone(e, 'sheet-define-name')
    // Name Manager changes it, and keeps what is not changed.
    await press(e, 'formulas', 'Name Manager', 'sheet-names')
    await e.kit.getByTestId('sheet-names-list').getByRole('option').filter({ hasText: 'Quota' }).click()
    await e.kit.getByTestId('sheet-names-edit').click()
    await e.until(() => e.kit.getByTestId('sheet-edit-name').isVisible(), 30)
    await fill(e, 'sheet-edit-name', { refersTo: '=Taken!$B$2' })
    await e.page.keyboard.press('Enter')
    await gone(e, 'sheet-edit-name')
    await e.until(async () => (await quota())[0] === '=Taken!$B$2', 30)
    assert.deepEqual(await quota(), ['=Taken!$B$2', 'For the year'])
  }],
  ['name-of-a-sheet', async (e) => {
    await sheet(e, 'Far', [[11], [12]])
    await sheet(e, 'Near', [[21], [22]])
    await e.agent([
      { command: 'name.define', params: { name: 'Level', scope: 'Far', refersTo: '=Far!$A$2' } },
      { command: 'name.define', params: { name: 'Level', scope: 'Near', refersTo: '=Near!$A$2' } },
    ])
    const row = (window) => e.kit.getByTestId(`${window}-list`).getByRole('option').filter({ hasText: 'Level' }).filter({ hasText: '· Far' })
    // In a formula it stands with its sheet.
    await e.click('D4')
    await press(e, 'formulas', 'Use in Formula', 'sheet-use-name')
    await row('sheet-use-name').click()
    await e.kit.getByTestId('sheet-use-name-insert').click()
    await gone(e, 'sheet-use-name')
    await e.until(async () => /Level/.test((await e.details()).editText ?? '') || (await e.value('D4')) != null, 30)
    await e.page.keyboard.press('Enter')
    await e.until(async () => (await e.ask('cell.get', { cell: 'Near!D4' })).value === 12, 30)
    const typed = await e.ask('cell.get', { cell: 'Near!D4' })
    assert.deepEqual([typed.value, typed.formula], [12, '=Far!Level'])
    // Go To goes to its own cells.
    await press(e, 'formulas', 'Name Manager', 'sheet-names')
    await row('sheet-names').click()
    await e.kit.getByTestId('sheet-names-go').click()
    await e.until(async () => (await e.details()).sheet === 'Far', 30)
    const at = await e.details()
    assert.deepEqual([at.sheet, at.active], ['Far', 'A2'])
  }],
  ['viewer', async (e) => {
    // One who may only read the workbook sees its names and views, and no button that would be refused.
    const page = await e.page.context().newPage()
    try {
      await page.goto(new URL('/dev.html?locale=en-US&role=viewer', e.page.url()).href)
      await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 90_000 })
      const kit = page.frameLocator('#kit')
      await kit.getByTestId('ribbon-tab-view').click()
      await kit.getByRole('button', { name: /^Custom Views…?$/ }).click()
      await kit.getByTestId('sheet-views').waitFor()
      assert.deepEqual(await kit.getByTestId('sheet-views').locator('.sheet-dialog-actions button').allInnerTexts(), ['Close'])
      await kit.getByTestId('sheet-views-close').click()
      await kit.getByTestId('kit-canvas-surface').click()
      await page.keyboard.press('ControlOrMeta+Shift+p')
      await kit.getByTestId('sheet-palette-field').fill('Name Manager')
      await kit.getByTestId('sheet-palette-item').first().click()
      await kit.getByTestId('sheet-names').waitFor()
      assert.deepEqual(await kit.getByTestId('sheet-names').locator('.sheet-dialog-actions button').allInnerTexts(), ['Close'])
    } finally {
      await page.close()
    }
  }],
  ['trace', async (e) => {
    await sheet(e, 'Traced', [[1, 2], [3, 4]])
    await e.agent([{ command: 'cell.set', params: { cell: 'D1', input: '=SUM(A1:B2)' } }])
    await e.click('D1')
    await press(e, 'formulas', 'Trace Precedents', 'sheet-precedents')
    assert.deepEqual(await rows(e, 'sheet-precedents'), ['A1:B2'])
    await e.kit.getByTestId('sheet-precedents-go').click()
    await e.until(async () => (await e.details()).selection === 'A1:B2', 30)
    assert.equal((await e.details()).selection, 'A1:B2', 'Go To goes there')
    await e.click('A1')
    // Its list has the keyboard: Enter goes to the row.
    await press(e, 'formulas', 'Trace Dependents', 'sheet-dependents')
    assert.deepEqual(await rows(e, 'sheet-dependents'), ['D1'])
    await e.page.keyboard.press('Enter')
    await gone(e, 'sheet-dependents')
    await e.until(async () => (await e.details()).active === 'D1', 30)
    assert.equal((await e.details()).active, 'D1')
    await e.click('F8')
    const none = await press(e, 'formulas', 'Trace Precedents', 'sheet-precedents')
    assert.match(await none.innerText(), /F8 has no formula/)
    await close(e, 'sheet-precedents')
    // A name is followed to its cells, both ways.
    await e.agent([
      { command: 'name.define', params: { name: 'Totals', refersTo: '=Traced!$A$2:$B$2' } },
      { command: 'cell.set', params: { cell: 'D2', input: '=A1+SUM(Totals)' } },
    ])
    await e.click('D2')
    await press(e, 'formulas', 'Trace Precedents', 'sheet-precedents')
    assert.deepEqual(await rows(e, 'sheet-precedents'), ['A1', 'A2:B2'])
    await close(e, 'sheet-precedents')
    await e.click('B2')
    await press(e, 'formulas', 'Trace Dependents', 'sheet-dependents')
    assert.deepEqual(await rows(e, 'sheet-dependents'), ['D1', 'D2'])
    await close(e, 'sheet-dependents')
  }],
  ['long-list', async (e) => {
    await sheet(e, 'Rates', [[2]])
    await e.agent([{ command: 'range.setValues', params: { range: 'C1', values: Array.from({ length: 3000 }, (_, index) => [`=A1*${index + 1}`]) } }])
    await e.click('A1')
    await press(e, 'formulas', 'Trace Dependents', 'sheet-dependents')
    // Only the rows in view are drawn, and the keys reach them all.
    const drawn = await e.kit.getByTestId('sheet-dependents-list').getByRole('option').count()
    assert(drawn > 5 && drawn < 100, `${drawn} rows are drawn`)
    await e.page.keyboard.press('End')
    await e.page.keyboard.press('Enter')
    await gone(e, 'sheet-dependents')
    await e.until(async () => (await e.details()).active === 'C3000', 30)
    assert.equal((await e.details()).active, 'C3000')
  }],
  ['review', async (e) => {
    await sheet(e, 'Checked', [['Item', 5], ['Pens', 6]])
    await e.agent([{ command: 'cell.merge', params: { range: 'D1:E1' } }])
    await e.click('B2')
    await press(e, 'review', 'Workbook Statistics', 'sheet-statistics')
    assert((await rows(e, 'sheet-statistics')).includes('Cells with data 4'), JSON.stringify(await rows(e, 'sheet-statistics')))
    await close(e, 'sheet-statistics')
    await press(e, 'review', 'Check Accessibility', 'sheet-accessibility')
    assert((await rows(e, 'sheet-accessibility')).some((row) => /Merged cells: 1/.test(row)), JSON.stringify(await rows(e, 'sheet-accessibility')))
    await close(e, 'sheet-accessibility')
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
    // Changed, it goes on being shown by itself.
    await e.agent([{ command: 'comment.showNote', params: { cell: 'B1' } }, { command: 'comment.addNote', params: { cell: 'D3', body: 'Ask Ana', author: 'Ana' } }])
    const kept = async (cell) => {
      const note = (await e.ask('comment.list')).find((thread) => thread.note && thread.anchor.label.endsWith(`!${cell}`))
      return [note.comments.length, note.comments[0].body, note.comments[0].name, note.shown]
    }
    const [, , name] = await kept('B1')
    const change = async (cell, body) => {
      await e.click(cell)
      await press(e, 'review', 'New Note', 'sheet-note')
      assert.match(await e.kit.getByTestId('sheet-note').innerText(), /^Edit Note/)
      await fill(e, 'sheet-note', { body })
      await e.kit.getByTestId('sheet-note-ok').click()
    }
    await change('B1', 'Counted once')
    await gone(e, 'sheet-note')
    await e.until(async () => (await kept('B1'))[1] === 'Counted once', 30)
    assert.deepEqual(await kept('B1'), [1, 'Counted once', name, true])
    // Another person's stays as they wrote it.
    await change('D3', 'Ask Ben')
    await e.until(async () => (await e.kit.locator('.kui-toast').count()) > 0, 30)
    assert.match(await e.kit.locator('.kui-toast').first().innerText(), /Only its author may edit/)
    assert.deepEqual(await kept('D3'), [1, 'Ask Ana', 'Ana', false])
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
  ['row-height-far-down', async (e) => {
    await sheet(e, 'Long')
    await e.agent([
      { command: 'row.setHeight', params: { rows: '1:1200', height: 18 } },
      { command: 'row.setHeight', params: { rows: '1201:1201', height: 44 } },
    ])
    await e.kit.getByTestId('sheet-name-box').fill('B1201')
    await e.kit.getByTestId('sheet-name-box').press('Enter')
    await e.until(async () => (await e.details()).active === 'B1201', 30)
    await showTab(e, 'home')
    await body(e).getByRole('button', { name: /^Format$/ }).click()
    await e.kit.getByRole('menuitem', { name: /^Row Height/ }).click()
    await e.until(() => e.kit.getByTestId('sheet-row-height').isVisible(), 30)
    assert.equal(await e.kit.getByTestId('sheet-row-height-size').inputValue(), '44', "the row's own height")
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
  ['pivot-suggestions', async (e) => {
    await sheet(e, 'Sales', [['Region', 'Product', 'Amount'], ['North', 'Pens', 4], ['South', 'Pens', 6], ['North', 'Ink', 3]])
    await e.click('B2')
    await press(e, 'insert', 'Recommended Pivot Tables', 'sheet-pivot-suggestions')
    const first = (await rows(e, 'sheet-pivot-suggestions'))[0]
    assert.match(first, /of Amount by /)
    const sheets = (await e.details()).sheets.length
    await e.kit.getByTestId('sheet-pivot-suggestions-insert').click()
    await gone(e, 'sheet-pivot-suggestions')
    await e.until(async () => (await e.details()).sheets.length === sheets + 1, 40)
    assert.equal((await e.details()).sheets.length, sheets + 1, 'the table is on a new sheet')
  }],
  ['invalid-cells', async (e) => {
    await sheet(e, 'Rules', [[1, 20, 3]])
    await e.click('D1')
    await press(e, 'data', 'Circle Invalid Data', 'sheet-invalid')
    assert.match(await e.kit.getByTestId('sheet-invalid').innerText(), /No cell of Rules breaks/)
    await e.page.keyboard.press('Escape')
    await gone(e, 'sheet-invalid')
    await e.agent([{ command: 'data.validation', params: { range: 'A1:C1', kind: 'whole', operator: 'between', value: '1', secondValue: '10' } }])
    await press(e, 'data', 'Circle Invalid Data', 'sheet-invalid')
    assert.match(await e.kit.getByTestId('sheet-invalid').innerText(), /now selected \(1\): B1/)
    await e.page.keyboard.press('Escape')
    await e.until(async () => (await e.details()).active === 'B1', 30)
    assert.equal((await e.details()).active, 'B1')
    // More than it selects: it says how many that are.
    await e.agent([
      { command: 'range.setValues', params: { range: 'A3', values: Array.from({ length: 250 }, () => [30]) } },
      { command: 'data.validation', params: { range: 'A3:A252', kind: 'whole', operator: 'between', value: '1', secondValue: '10' } },
    ])
    await press(e, 'data', 'Circle Invalid Data', 'sheet-invalid')
    assert.match(await e.kit.getByTestId('sheet-invalid').innerText(), /251 cells break their data validation rule\. The first 200 are now selected: B1, A3, /)
    await e.page.keyboard.press('Escape')
    await gone(e, 'sheet-invalid')
  }],
  ['objects', async (e) => {
    await sheet(e, 'Objects')
    await e.click('H20')
    await showTab(e, 'pageLayout')
    for (const name of ['Bring Forward', 'Send Backward', 'Align', 'Rotate', 'Group']) assert(await button(e, name).isDisabled(), `${name} is grey with no object selected`)
    const none = await press(e, 'pageLayout', 'Selection Pane', 'sheet-objects')
    assert.match(await none.innerText(), /no charts, pictures or shapes/)
    await close(e, 'sheet-objects')
    await e.agent([
      { command: 'shape.insert', params: { kind: 'rectangle', at: 'B2' } },
      { command: 'shape.insert', params: { kind: 'ellipse', at: 'B2' } },
      { command: 'shape.insert', params: { kind: 'rectangle', at: 'E9' } },
      { command: 'select.set', params: { range: 'H20' } },
    ])
    const listed = async () => (await e.ask('arrange.selectionPane')).map((item) => String(item.id))
    const [under, over, other] = await listed()
    // The object under another is chosen in the list, and comes forward.
    await press(e, 'pageLayout', 'Selection Pane', 'sheet-objects')
    assert.equal((await rows(e, 'sheet-objects')).length, 3)
    await e.kit.getByTestId('sheet-objects-list').getByRole('option').last().click()
    await e.kit.getByTestId('sheet-objects-select').click()
    await gone(e, 'sheet-objects')
    await e.until(async () => (await e.details()).shapes?.[0] === under, 30)
    assert.deepEqual((await e.details()).shapes, [under])
    await showTab(e, 'pageLayout')
    assert(await button(e, 'Align').isDisabled(), 'one object is not aligned')
    await button(e, 'Bring Forward').click()
    await e.until(async () => (await listed())[1] === under, 30)
    assert.deepEqual(await listed(), [over, under, other])
    await button(e, 'Send Backward').click()
    await e.until(async () => (await listed())[0] === under, 30)
    assert.deepEqual(await listed(), [under, over, other])
    const object = async (id) => (await e.ask('drawing.describe', { ids: [id] })).objects[0]
    await button(e, 'Rotate').click()
    await e.until(async () => (await object(under)).frame.rotation === 90, 30)
    assert.equal((await object(under)).frame.rotation, 90)
    // Two are aligned.
    await press(e, 'pageLayout', 'Selection Pane', 'sheet-objects')
    await e.kit.getByTestId('sheet-objects-list').getByRole('option').nth(1).click()
    await e.kit.getByTestId('sheet-objects-select').click()
    await gone(e, 'sheet-objects')
    const at = await e.cellPoint('E9', { fx: 0.5, fy: 1.5 })
    await e.page.keyboard.down('Shift')
    await e.page.mouse.click(at.x, at.y)
    await e.page.keyboard.up('Shift')
    await e.until(async () => (await e.details()).shapes?.length === 2, 30)
    assert.deepEqual((await e.details()).shapes, [over, other])
    await press(e, 'pageLayout', 'Align', 'sheet-align-objects')
    await e.kit.getByTestId('sheet-align-objects-edge').selectOption('top')
    await e.kit.getByTestId('sheet-align-objects-ok').click()
    await gone(e, 'sheet-align-objects')
    const top = async (id) => Math.round((await object(id)).frame.y)
    await e.until(async () => (await top(over)) === (await top(other)), 30)
    assert.equal(await top(over), await top(other))
  }],
  ['group-and-picture', async (e) => {
    await sheet(e, 'Grouped', [[null, null], [null, 7]])
    const ids = (await e.agent(['B2', 'B2', 'B8'].map((at) => ({ command: 'shape.insert', params: { kind: 'rectangle', at } })))).map((made) => String(made.id))
    await e.agent([{ command: 'drawing.group', params: { ids: ids.slice(0, 2) } }])
    const listed = async () => (await e.ask('arrange.selectionPane')).filter((item) => !item.group).map((item) => String(item.id))
    await press(e, 'pageLayout', 'Selection Pane', 'sheet-objects')
    const shown = await rows(e, 'sheet-objects')
    assert.equal(shown.length, 2, `a group is one row: ${JSON.stringify(shown)}`)
    assert.match(shown[1], /^Group \d+ at B2/)
    await e.kit.getByTestId('sheet-objects-list').getByRole('option').nth(1).click()
    await e.kit.getByTestId('sheet-objects-select').click()
    await gone(e, 'sheet-objects')
    const [group, other] = await listed()
    await e.until(async () => (await e.details()).shapes?.[0] === group, 30)
    assert.deepEqual((await e.details()).shapes, [group])
    // A group comes forward as one; it is not turned.
    await showTab(e, 'pageLayout')
    assert(await button(e, 'Rotate').isDisabled(), 'a group is not turned')
    await button(e, 'Bring Forward').click()
    await e.until(async () => (await listed())[0] === other, 30)
    assert.deepEqual(await listed(), [other, group])
    // Delete deletes what is selected, not the number under it.
    await e.page.keyboard.press('Delete')
    await e.until(async () => (await listed()).length === 1, 30)
    assert.deepEqual(await listed(), [other])
    assert.equal(await e.value('B2'), 7)
    // A picture passes another picture.
    const PNG = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=='
    const [under, over] = (await e.agent(['E2', 'E9'].map((at) => ({ command: 'image.insert', params: { base64: PNG, at, width: 60, height: 45 } })))).map((made) => String(made.id))
    await press(e, 'pageLayout', 'Selection Pane', 'sheet-objects')
    await e.kit.getByTestId('sheet-objects-list').getByRole('option').filter({ hasText: 'at E2' }).click()
    await e.kit.getByTestId('sheet-objects-select').click()
    await e.until(async () => (await e.details()).shapes?.[0] === under, 30)
    await showTab(e, 'pageLayout')
    await button(e, 'Bring Forward').click()
    await e.until(async () => (await listed()).at(-1) === under, 30)
    assert.deepEqual((await listed()).slice(-2), [over, under])
    await button(e, 'Send Backward').click()
    await e.until(async () => (await listed()).at(-1) === over, 30)
    assert.deepEqual((await listed()).slice(-2), [under, over])
  }],
  ['custom-views', async (e) => {
    await sheet(e, 'Views', [['Kept', 1]])
    await e.click('B1')
    const none = await press(e, 'view', 'Custom Views', 'sheet-views')
    assert.match(await none.innerText(), /No view is saved yet/)
    await e.kit.getByTestId('sheet-views-add').click()
    await e.until(async () => (await e.active()) === 'input.kui-input', 30)
    assert.equal(await e.active(), 'input.kui-input', 'the window it opens has the keyboard')
    await e.page.keyboard.type('Totals')
    await e.page.keyboard.press('Enter')
    await gone(e, 'sheet-view-add')
    await e.click('D6')
    await press(e, 'view', 'Custom Views', 'sheet-views')
    assert.deepEqual(await rows(e, 'sheet-views'), ['Totals'])
    await e.kit.getByTestId('sheet-views-show').click()
    await gone(e, 'sheet-views')
    await e.until(async () => (await e.details()).active === 'B1', 30)
    assert.equal((await e.details()).active, 'B1', 'the view has its selection')
  }],
  ['advanced-filter', async (e) => {
    await sheet(e, 'Listed', [['Region', 'Count', null, null, 'Region'], ['North', 4, null, null, 'North'], ['South', 6], ['North', 9], ['West', 2], ['North', 4]])
    await e.click('B3')
    await press(e, 'data', 'Advanced', 'sheet-advanced-filter')
    await e.kit.getByTestId('sheet-advanced-filter-ok').click()
    assert.equal(await why(e, 'sheet-advanced-filter'), 'Fill in: Conditions')
    await fill(e, 'sheet-advanced-filter', { criteria: 'E1:E2' })
    await e.page.keyboard.press('Enter')
    await gone(e, 'sheet-advanced-filter')
    const hidden = async () => (await e.layout()).sheet.hiddenRows ?? []
    await e.until(async () => (await hidden()).length === 2, 30)
    assert.deepEqual((await hidden()).map(Number), [3, 5], 'the rows of North stay, of the list around the selected cell')
    await e.agent([{ command: 'sheet.activate', params: { sheet: 'Listed' } }, { command: 'data.clearFilter', params: {} }])
    // Copied elsewhere, each row once.
    await press(e, 'data', 'Advanced', 'sheet-advanced-filter')
    await fill(e, 'sheet-advanced-filter', { range: 'A1:B6', criteria: 'E1:E2', copyTo: 'H1' })
    await e.kit.getByTestId('sheet-advanced-filter').getByText('Each row once').click()
    await e.kit.getByTestId('sheet-advanced-filter-ok').click()
    await gone(e, 'sheet-advanced-filter')
    const copied = async () => (await e.ask('sheet.read', { sheet: 'Listed', range: 'H1:I5' })).values
    await e.until(async () => (await copied())[1]?.[0] === 'North', 30)
    assert.deepEqual(await copied(), [['Region', 'Count'], ['North', 4], ['North', 9], [null, null], [null, null]])
    // None that fits is said.
    await e.agent([{ command: 'cell.set', params: { cell: 'Listed!E2', input: 'East' } }])
    await press(e, 'data', 'Advanced', 'sheet-advanced-filter')
    await fill(e, 'sheet-advanced-filter', { criteria: 'E1:E2', copyTo: 'K1' })
    await e.page.keyboard.press('Enter')
    await e.until(() => e.kit.getByTestId('sheet-advanced-filter-none').isVisible(), 30)
    assert.match(await e.kit.getByTestId('sheet-advanced-filter-none').innerText(), /No row of the list meets the conditions/)
    await e.page.keyboard.press('Escape')
    await gone(e, 'sheet-advanced-filter-none')
  }],
  ['consolidate', async (e) => {
    await sheet(e, 'Parts', [['Item', 'Count', null, 'Item', 'Count'], ['Pens', 4, null, 'Ink', 5], ['Ink', 2, null, 'Pens', 1]])
    await e.click('G1')
    await press(e, 'data', 'Consolidate', 'sheet-consolidate')
    assert.equal(await e.kit.getByTestId('sheet-consolidate-destination').inputValue(), 'G1', 'the selected cell')
    await fill(e, 'sheet-consolidate', { sources: 'A1:B3\nParts D1:E3' })
    await e.kit.getByTestId('sheet-consolidate-ok').click()
    assert.match(await why(e, 'sheet-consolidate'), /“Parts D1:E3” is not a range/)
    await fill(e, 'sheet-consolidate', { sources: 'A1:B3\nParts!D1:E3' })
    for (const box of ['names in the top row', 'names in the left column']) await e.kit.getByTestId('sheet-consolidate').getByText(box).click()
    await e.kit.getByTestId('sheet-consolidate-ok').click()
    await gone(e, 'sheet-consolidate')
    await e.until(async () => (await e.ask('cell.get', { cell: 'Parts!H2' })).value === 5, 30)
    assert.deepEqual((await e.ask('sheet.read', { sheet: 'Parts', range: 'G1:H3' })).values.slice(1), [['Pens', 5], ['Ink', 7]])
  }],
  ['scenarios', async (e) => {
    await sheet(e, 'Plan', [['Price', 2], ['Count', 3]])
    await e.agent([{ command: 'cell.set', params: { cell: 'B3', input: '=B1*B2' } }])
    await choose(e, 'B1', 'B2')
    const row = (menuName, name, window) => pressRow(e, 'data', menuName, name, window)
    const none = await openScenarios(e, row)
    assert.match(await none.innerText(), /no scenario yet/)
    for (const [name, values] of [['High', { B1: '5', B2: '10' }], ['Low', { B1: '1' }]]) {
      if (name === 'Low') await openScenarios(e, row)
      await e.kit.getByTestId('sheet-scenarios-add').click()
      await e.until(() => e.kit.getByTestId('sheet-scenario-add').isVisible(), 30)
      assert.equal(await e.kit.getByTestId('sheet-scenario-add-changing').inputValue(), 'B1:B2')
      await fill(e, 'sheet-scenario-add', { name })
      await e.page.keyboard.press('Enter')
      await e.until(() => e.kit.getByTestId('sheet-scenario-values').isVisible(), 30)
      assert.equal(await e.kit.getByTestId('sheet-scenario-values-B2').inputValue(), '3', 'the value there is')
      await fill(e, 'sheet-scenario-values', values)
      await e.page.keyboard.press('Enter')
      await gone(e, 'sheet-scenario-values')
    }
    await openScenarios(e, row)
    assert.deepEqual(await rows(e, 'sheet-scenarios'), ['High B1 = 5, B2 = 10', 'Low B1 = 1, B2 = 3'])
    await e.kit.getByTestId('sheet-scenarios-show').click()
    await gone(e, 'sheet-scenarios')
    await e.until(async () => (await e.ask('cell.get', { cell: 'Plan!B3' })).value === 50, 30)
    assert.equal((await e.ask('cell.get', { cell: 'Plan!B3' })).value, 50)
    // A summary of them on a sheet of its own.
    await e.click('B3')
    await openScenarios(e, row)
    await e.kit.getByTestId('sheet-scenarios-summary').click()
    await e.until(() => e.kit.getByTestId('sheet-scenario-summary').isVisible(), 30)
    assert.equal(await e.kit.getByTestId('sheet-scenario-summary-resultCells').inputValue(), 'B3', 'the formula selected')
    const sheets = (await e.details()).sheets.length
    await e.kit.getByTestId('sheet-scenario-summary-ok').click()
    await gone(e, 'sheet-scenario-summary')
    await e.until(async () => (await e.details()).sheets.length === sheets + 1, 30)
    assert.equal((await e.details()).sheets.length, sheets + 1)
    await e.kit.getByTestId('sheet-tab-Plan').click()
    await e.until(async () => (await e.details()).sheet === 'Plan', 30)
    await openScenarios(e, row)
    await e.kit.getByTestId('sheet-scenarios-delete').click()
    await e.until(async () => (await rows(e, 'sheet-scenarios')).length === 1, 30)
    assert.deepEqual(await rows(e, 'sheet-scenarios'), ['Low B1 = 1, B2 = 3'])
    await close(e, 'sheet-scenarios')
  }],
  ['scenario-keys', async (e) => {
    await sheet(e, 'Typed', [[2], [3]])
    await choose(e, 'A1', 'A2')
    await openScenarios(e, (menuName, name, window) => pressRow(e, 'data', menuName, name, window))
    await e.kit.getByTestId('sheet-scenarios-add').click()
    await e.until(async () => (await e.active()) === 'input.kui-input', 30)
    // From the keyboard alone: the name, then the values, in the window that takes its place.
    await e.page.keyboard.type('Quick')
    await e.page.keyboard.press('Enter')
    await e.until(() => e.kit.getByTestId('sheet-scenario-values').isVisible(), 30)
    await e.until(async () => (await e.active()) === 'input.kui-input', 20)
    await e.page.keyboard.type('8')
    await e.page.keyboard.press('Tab')
    await e.page.keyboard.type('9')
    await e.page.keyboard.press('Enter')
    await gone(e, 'sheet-scenario-values')
    const made = (await e.ask('data.scenarioManager')).scenarios.find((item) => item.name === 'Quick')
    assert.deepEqual(made?.values.map(String), ['8', '9'], 'the values typed')
  }],
  ['rules', async (e) => {
    await sheet(e, 'Coloured', [[5], [15], [25]])
    await pressRow(e, 'home', 'Conditional Formatting', 'Manage Rules', 'sheet-rules')
    assert.match(await e.kit.getByTestId('sheet-rules').innerText(), /Coloured has no conditional formatting rule/)
    await close(e, 'sheet-rules')
    await e.agent([
      { command: 'sheet.activate', params: { sheet: 'Coloured' } },
      { command: 'conditionalFormat.apply', params: { range: 'A1:A3', rule: { kind: 'dataBar' } } },
      { command: 'conditionalFormat.apply', params: { range: 'A1:A2', rule: { kind: 'cellValue', operator: 'greaterThan', value: '10', style: { font: { bold: true } } } } },
    ])
    await pressRow(e, 'home', 'Conditional Formatting', 'Manage Rules', 'sheet-rules')
    const first = await rows(e, 'sheet-rules')
    assert.deepEqual([...first].sort(), ['Data bars on A1:A3', 'Greater than 10 on A1:A2'])
    assert(await e.kit.getByTestId('sheet-rules-up').isDisabled(), 'the first is not moved up')
    await e.kit.getByTestId('sheet-rules-down').click()
    await e.until(async () => (await rows(e, 'sheet-rules'))[1] === first[0], 30)
    assert.deepEqual(await rows(e, 'sheet-rules'), [first[1], first[0]])
    assert(await e.kit.getByTestId('sheet-rules-down').isDisabled(), 'it stays chosen, and is the last now')
    await e.kit.getByTestId('sheet-rules-delete').click()
    await e.until(async () => (await rows(e, 'sheet-rules')).length === 1, 30)
    assert.deepEqual(await rows(e, 'sheet-rules'), [first[1]])
    await e.kit.getByTestId('sheet-rules-select').click()
    const range = first[1].split(' on ')[1]
    await e.until(async () => (await e.details()).selection === range, 30)
    assert.equal((await e.details()).selection, range)
  }],
  ['rules-order', async (e) => {
    await sheet(e, 'Ranked', [[5], [15], [25]])
    const rule = (range, value) => ({ command: 'conditionalFormat.apply', params: { range: `Ranked!${range}`, rule: { kind: 'cellValue', operator: 'greaterThan', value, style: { font: { bold: true } } } } })
    await e.agent([rule('A1:A3', '1'), rule('A1:A2', '2'), rule('A1', '3')])
    const named = { one: 'Greater than 1 on A1:A3', two: 'Greater than 2 on A1:A2', three: 'Greater than 3 on A1', late: 'Greater than 4 on A2:A3' }
    const shows = async (wanted, what) => {
      await e.until(async () => JSON.stringify(await rows(e, 'sheet-rules')) === JSON.stringify(wanted), 30)
      assert.deepEqual(await rows(e, 'sheet-rules'), wanted, what)
    }
    const row = (text) => e.kit.getByTestId('sheet-rules-list').getByRole('option').filter({ hasText: text })
    await pressRow(e, 'home', 'Conditional Formatting', 'Manage Rules', 'sheet-rules')
    await shows([named.three, named.two, named.one], 'the newest rule wins, so it is the first')
    // Another rule is added while the window is open: the chosen one is deleted, not the one in its place by now.
    await row('Greater than 2').click()
    await e.agent([rule('A2:A3', '4')])
    await e.kit.getByTestId('sheet-rules-delete').click()
    await shows([named.late, named.three, named.one], 'only the rule chosen is deleted')
    // The chosen one is deleted by someone else: nothing is done, and the window says so.
    await row('Greater than 3').click()
    await e.agent([{ command: 'conditionalFormat.manageRules', params: { sheet: 'Ranked', delete: 1 } }])
    await e.kit.getByTestId('sheet-rules-delete').click()
    await shows([named.late, named.one], 'no other rule is deleted in its place')
    assert.match(await e.kit.getByTestId('sheet-rules').innerText(), /That rule was changed or deleted in the meantime, so nothing was done/)
    await row('Greater than 1').click()
    await e.kit.getByTestId('sheet-rules-up').click()
    await shows([named.one, named.late], 'the list is worked on as before')
    await close(e, 'sheet-rules')
  }],
  ['errors', async (e) => {
    await sheet(e, 'Broken', [['Rate', 4]])
    const found = async () => (await e.ask('formula.errorChecking'))
    if ((await found()).errors.length + (await found()).circular.length === 0) {
      const none = await press(e, 'formulas', 'Error Checking', 'sheet-errors')
      assert.match(await none.innerText(), /No cell of this workbook has an error/)
      await close(e, 'sheet-errors')
    }
    await e.agent([{ command: 'cell.set', params: { cell: 'Broken!C7', input: '=B1/0' } }, { command: 'cell.set', params: { cell: 'Broken!D7', input: '=D7+1' } }])
    await press(e, 'formulas', 'Error Checking', 'sheet-errors')
    const shown = await rows(e, 'sheet-errors')
    assert(shown.includes('C7 =B1/0 #DIV/0!') && shown.includes('D7 The formula refers to its own cell'), JSON.stringify(shown))
    await e.kit.getByTestId('sheet-errors-list').getByRole('option').filter({ hasText: 'C7' }).click()
    await e.kit.getByTestId('sheet-errors-go').click()
    await e.until(async () => (await e.details()).active === 'C7', 30)
    assert.equal((await e.details()).active, 'C7')
  }],
  ['no-comments', async (e) => {
    await sheet(e, 'Quiet')
    for (const thread of await e.ask('comment.list')) await e.agent([{ command: 'comment.delete', params: { id: thread.id } }])
    for (const name of ['Next Comment', 'Previous Comment']) {
      const told = await press(e, 'review', name, 'sheet-no-comments')
      assert.match(await told.innerText(), /This workbook has no comments/)
      await e.page.keyboard.press('Escape')
      await gone(e, 'sheet-no-comments')
    }
    const told = await press(e, 'review', 'Show All Notes', 'sheet-no-notes')
    assert.match(await told.innerText(), /This workbook has no notes/)
    await e.page.keyboard.press('Escape')
    await gone(e, 'sheet-no-notes')
    // With one, they do what they say.
    await e.agent([{ command: 'comment.addNote', params: { cell: 'Quiet!C4', body: 'Ask' } }])
    await showTab(e, 'review')
    await button(e, 'Next Comment').click()
    await e.until(async () => (await e.details()).active === 'C4', 30)
    assert.equal((await e.details()).active, 'C4')
    await button(e, 'Show All Notes').click()
    await e.until(async () => (await e.details()).notesShown === true, 30)
    assert.equal((await e.details()).notesShown, true)
    await button(e, 'Show All Notes').click()
    await e.until(async () => (await e.details()).notesShown !== true, 30)
  }],
  ['nothing-to-act-on', async (e) => {
    await sheet(e, 'Plain', [[1], [2], [3], [4]])
    await showTab(e, 'data')
    const off = async (name) => button(e, name).isDisabled()
    await e.until(() => off('Hide Detail'), 30)
    assert.deepEqual([await off('Show Detail'), await off('Hide Detail')], [true, true], 'the sheet has no group')
    await e.agent([{ command: 'data.group', params: { rows: '2:3' } }])
    await e.until(async () => !(await off('Hide Detail')), 30)
    await e.click('A2')
    await button(e, 'Hide Detail').click()
    await e.until(async () => ((await e.layout()).sheet.hiddenRows ?? []).length === 2, 30)
    assert.deepEqual((await e.layout()).sheet.hiddenRows.map(Number), [2, 3])
    await e.click('A5')
    await button(e, 'Show Detail').click()
    await e.until(async () => (await e.kit.locator('.kui-toast').count()) > 0, 30)
    assert.match(await e.kit.locator('.kui-toast').first().innerText(), /are in no group\. Select some of a group/)
    await showTab(e, 'draw')
    assert(await button(e, 'Ink to Shape').isDisabled(), 'the sheet has no ink')
  }],
  ['link', async (e) => {
    await sheet(e, 'Linked', [['Prices', 12.5]])
    await e.click('B1')
    await press(e, 'insert', 'Link', 'sheet-link')
    assert.equal(await e.kit.getByTestId('sheet-link-text').inputValue(), '12.5')
    await fill(e, 'sheet-link', { target: 'https://example.com/prices' })
    await e.page.keyboard.press('Enter')
    await gone(e, 'sheet-link')
    const cell = async () => e.ask('cell.get', { cell: 'Linked!B1' })
    await e.until(async () => (await cell()).hyperlink?.target === 'https://example.com/prices', 30)
    assert.deepEqual([(await cell()).hyperlink.target, (await cell()).value], ['https://example.com/prices', 12.5], 'the number stays a number')
    await press(e, 'insert', 'Link', 'sheet-link')
    assert.equal(await e.kit.getByTestId('sheet-link-target').inputValue(), 'https://example.com/prices')
    await e.kit.getByTestId('sheet-link-remove').click()
    await gone(e, 'sheet-link')
    await e.until(async () => (await cell()).hyperlink == null, 30)
    assert.equal((await cell()).hyperlink ?? null, null)
  }],
  ['picture', async (e) => {
    await sheet(e, 'Pictured')
    await e.click('C3')
    await e.page.evaluate(() => {
      const bytes = Uint8Array.from(atob('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=='), (letter) => letter.charCodeAt(0))
      window.devHost.files.set('Logo.png', { bytes: bytes.buffer, version: 1 })
    })
    await showTab(e, 'insert')
    await button(e, 'Picture').click()
    const pictures = async () => (await e.ask('arrange.selectionPane')).filter((item) => item.kind === 'image')
    await e.until(async () => (await pictures()).length === 1, 40)
    assert.deepEqual((await pictures()).map((item) => item.at), ['C3'], 'the picture chosen is at the selected cell')
  }],
  ['special-and-series', async (e) => {
    await sheet(e, 'Filled', [[3, 'a'], [null, null], [null, 'b']])
    await choose(e, 'A1', 'B3')
    await pressRow(e, 'home', 'Find & Select', 'Go To Special', 'sheet-go-to-special')
    await e.kit.getByTestId('sheet-go-to-special-kind').selectOption('text')
    await e.kit.getByTestId('sheet-go-to-special-ok').click()
    await gone(e, 'sheet-go-to-special')
    await e.until(async () => (await e.details()).selection === 'B1,B3', 30)
    assert.equal((await e.details()).selection, 'B1,B3')
    await choose(e, 'A1', 'A3')
    await pressRow(e, 'home', 'Fill', 'Series', 'sheet-series')
    assert.deepEqual([await e.kit.getByTestId('sheet-series-range').inputValue(), await e.kit.getByTestId('sheet-series-direction').inputValue()], ['A1:A3', 'columns'])
    assert.equal(await e.kit.getByTestId('sheet-series-dateUnit').count(), 0, 'a date unit is asked for dates')
    await fill(e, 'sheet-series', { step: '4' })
    await e.page.keyboard.press('Enter')
    await gone(e, 'sheet-series')
    await e.until(async () => (await e.ask('cell.get', { cell: 'Filled!A3' })).value === 11, 30)
    assert.deepEqual((await e.ask('sheet.read', { sheet: 'Filled', range: 'A1:A3' })).values, [[3], [7], [11]])
    await choose(e, 'D1', 'D3')
    await pressRow(e, 'home', 'Fill', 'Series', 'sheet-series')
    await e.kit.getByTestId('sheet-series-ok').click()
    assert.match(await why(e, 'sheet-series'), /D1 holds no number to go on from/)
    await e.kit.getByTestId('sheet-series-cancel').click()
  }],
  ['series-end', async (e) => {
    await sheet(e, 'Ends', [[3], [null], [5]])
    const open = async (range, direction) => {
      await pressRow(e, 'home', 'Fill', 'Series', 'sheet-series')
      assert.deepEqual([await e.kit.getByTestId('sheet-series-range').inputValue(), await e.kit.getByTestId('sheet-series-direction').inputValue()], [range, direction])
    }
    const read = async (range) => (await e.ask('sheet.read', { sheet: 'Ends', range })).values
    const ok = () => e.kit.getByTestId('sheet-series-ok').click()
    // A whole column has no last cell: a stop value or the cells are asked for, and nothing is filled before.
    await e.kit.getByTestId('sheet-name-box').fill('A:A')
    await e.page.keyboard.press('Enter')
    await e.until(async () => (await e.details()).selection === 'A:A', 30)
    await open('A:A', 'columns')
    await ok()
    assert.match(await why(e, 'sheet-series'), /^A:A has no last cell to fill to\. Give a stop value, or the cells to fill, such as A1:A20/)
    assert.deepEqual(await read('A1:A5'), [[3], [null], [5], [null], [null]])
    await fill(e, 'sheet-series', { step: '2', stop: '9' })
    await ok()
    await gone(e, 'sheet-series')
    await e.until(async () => (await read('A4'))[0][0] === 9, 30)
    assert.deepEqual(await read('A1:A6'), [[3], [5], [7], [9], [null], [null]])
    // A whole row, whose first cell is empty: the cell is named, and nothing is filled.
    await e.kit.getByTestId('sheet-name-box').fill('8:8')
    await e.page.keyboard.press('Enter')
    await e.until(async () => (await e.details()).selection === '8:8', 30)
    await open('8:8', 'rows')
    await ok()
    assert.match(await why(e, 'sheet-series'), /A8 holds no number to go on from/)
    await e.kit.getByTestId('sheet-series-cancel').click()
    // Weekdays past the last date there is: a reason, and the window stays.
    await choose(e, 'A1', 'A3')
    await open('A1:A3', 'columns')
    await e.kit.getByTestId('sheet-series-kind').selectOption('date')
    await e.kit.getByTestId('sheet-series-dateUnit').selectOption('weekday')
    await fill(e, 'sheet-series', { step: '3000000' })
    await ok()
    await e.until(async () => (await e.kit.locator('.kui-toast').allInnerTexts()).some((text) => /past the first or the last date/.test(text)), 50)
    assert((await e.kit.locator('.kui-toast').allInnerTexts()).some((text) => /The series goes past the first or the last date there is/.test(text)))
    await e.kit.getByTestId('sheet-series-cancel').click()
    assert.deepEqual(await read('A1:A3'), [[3], [5], [7]])
    // Half a month down a whole column, with a stop value: a reason, and no column full of one date.
    await e.kit.getByTestId('sheet-name-box').fill('A:A')
    await e.page.keyboard.press('Enter')
    await e.until(async () => (await e.details()).selection === 'A:A', 30)
    await open('A:A', 'columns')
    await e.kit.getByTestId('sheet-series-kind').selectOption('date')
    await e.kit.getByTestId('sheet-series-dateUnit').selectOption('month')
    await fill(e, 'sheet-series', { step: '0.5', stop: '50000' })
    await ok()
    await e.until(async () => (await e.kit.locator('.kui-toast').allInnerTexts()).some((text) => /Give a whole number/.test(text)), 50)
    assert((await e.kit.locator('.kui-toast').allInnerTexts()).some((text) => /A step below 1 stays at the same weekday, month or year/.test(text)))
    assert.deepEqual(await read('A1:A5'), [[3], [5], [7], [9], [null]])
    await e.kit.getByTestId('sheet-series-cancel').click()
  }],
  ['keys-for-objects', async (e) => {
    await sheet(e, 'Keys', [[null, null], [null, 7]])
    const made = await e.agent(['D4', 'D12'].map((at) => ({ command: 'shape.insert', params: { kind: 'rectangle', at: `Keys!${at}` } })))
    const [first, second] = made.map((shape) => String(shape.id))
    const left = async () => (await e.ask('arrange.selectionPane')).length
    await e.click('B2')
    for (const [at, shape] of [['D5', first], ['D13', second]]) {
      const point = await e.cellPoint(at)
      if (shape === second) await e.page.keyboard.down('Shift')
      await e.page.mouse.click(point.x, point.y)
      await e.page.keyboard.up('Shift')
      await e.until(async () => (await e.details()).shapes?.includes(shape), 30)
    }
    assert.deepEqual((await e.details()).shapes, [first, second])
    await e.page.keyboard.press('Delete')
    await e.until(async () => (await left()) === 0, 30)
    assert.equal(await left(), 0, 'both are deleted')
    await e.page.keyboard.press('Delete')
    const toast = (words) => e.until(async () => (await e.kit.locator('.kui-toast').allInnerTexts()).some((text) => words.test(text)), 30)
    assert(await toast(/click them first/), 'the person is told')
    assert.equal(await e.value('B2'), 7)
    await e.page.keyboard.press(process.platform === 'darwin' ? 'Meta+z' : 'Control+z')
    await e.until(async () => (await left()) === 2, 30)
    assert.equal(await left(), 2, 'one step brings both back')
    // Someone else deletes the one selected: what is typed on goes to no cell.
    const point = await e.cellPoint('D5')
    await e.page.mouse.click(point.x, point.y)
    await e.until(async () => (await e.details()).shapes?.[0] === first, 30)
    await e.agent([{ command: 'drawing.delete', params: { ids: [first] } }])
    await e.page.keyboard.type('Total', { delay: 30 })
    assert(await toast(/isn't there any more/), 'the person is told')
    await e.page.keyboard.press('Enter')
    assert.deepEqual([(await e.details()).editing, await e.value('B2')], [false, 7])
    await e.click('B2')
    await e.page.keyboard.type('8')
    await e.page.keyboard.press('Enter')
    await e.until(async () => (await e.value('B2')) === 8, 30)
    assert.equal(await e.value('B2'), 8)
  }],
  // B2 is selected all the time, and the keys are for it again once it was used after an object over the sheet went.
  ['keys-after-objects', async (e) => {
    const primary = process.platform === 'darwin' ? 'Meta' : 'Control'
    await sheet(e, 'After', [[9], [null, 7], [null, 5]])
    await e.click('A1')
    await e.page.keyboard.press(`${primary}+c`)
    await e.wait(300)
    const objects = async () => (await e.ask('arrange.selectionPane')).length
    /** B2 with 7 over 5, and a shape selected and deleted, by this person's key or by someone else. */
    const deleted = async (by) => {
      const [{ id }] = await e.agent([
        { command: 'shape.insert', params: { kind: 'rectangle', at: 'After!D4' } },
        { command: 'range.setValues', params: { range: 'After!B2', values: [[7], [5]] } },
      ])
      await e.click('B2')
      const point = await e.cellPoint('D5')
      await e.page.mouse.click(point.x, point.y)
      await e.until(async () => (await e.details()).shapes?.[0] === String(id), 30)
      if (by === 'me') await e.page.keyboard.press('Delete')
      else await e.agent([{ command: 'drawing.delete', params: { ids: [String(id)] } }])
      await e.until(async () => (await objects()) === 0, 30)
      assert.deepEqual([await objects(), (await e.details()).active, await e.value('B2')], [0, 'B2', 7])
    }
    const holds = async (ref, value, what) => {
      await e.until(async () => (await e.value(ref)) === value, 30)
      assert.equal(await e.value(ref), value, what)
    }
    await deleted('me')
    await e.page.keyboard.press(`${primary}+v`)
    await holds('B2', 9, 'pasted')
    await e.page.keyboard.press('Delete')
    await holds('B2', null, 'Delete after a paste')

    await deleted('me')
    await e.kit.getByTestId('sheet-formula').click()
    await e.kit.getByTestId('sheet-formula').fill('12')
    await e.kit.getByTestId('sheet-formula-enter').click()
    await holds('B2', 12, 'entered in the formula bar')
    await e.page.keyboard.press('Delete')
    await holds('B2', null, "Delete after the formula bar's tick")

    if (e.which === 'chromium') {
      await deleted('me')
      const method = await e.page.context().newCDPSession(e.page)
      for (const text of ['t', 'to', 'total']) await method.send('Input.imeSetComposition', { text, selectionStart: text.length, selectionEnd: text.length })
      await method.send('Input.insertText', { text: 'total' })
      await e.until(async () => (await e.details()).editText === 'total', 30)
      await e.page.keyboard.press('Enter')
      await holds('B2', 'total', 'a word from an input method')
      await e.until(async () => (await e.details()).active === 'B3', 30)
      await e.page.keyboard.press('Delete')
      await holds('B3', null, 'Delete in the next cell')
    }

    const goes = {
      'the Name Box': async () => {
        await e.kit.getByTestId('sheet-name-box').click()
        await e.page.keyboard.type('b2')
        await e.page.keyboard.press('Enter')
      },
      'Enter in the Name Box, which shows it': async () => {
        await e.kit.getByTestId('sheet-name-box').click()
        await e.page.keyboard.press('Enter')
      },
      'Go To': async () => {
        await e.page.keyboard.press('F5')
        await e.kit.getByTestId('sheet-goto-reference').fill('B2')
        await e.kit.getByTestId('sheet-goto-ok').click()
        await gone(e, 'sheet-goto')
      },
      'a right click': async () => {
        const at = await e.cellPoint('B2')
        await e.page.mouse.click(at.x, at.y, { button: 'right' })
        await e.until(async () => (await e.kit.getByRole('menu').count()) > 0, 30)
        await e.page.keyboard.press('Escape')
        await e.until(async () => (await e.kit.getByRole('menu').count()) === 0, 30)
      },
    }
    for (const [way, go] of Object.entries(goes)) {
      await deleted('another')
      await go()
      await e.wait(200)
      await e.page.keyboard.type('8')
      await e.page.keyboard.press('Enter')
      await holds('B2', 8, `typing after ${way}`)
    }
  }],
  ['page-setup', async (e) => {
    await sheet(e, 'Pages', [['Region', 'Sales', 'Share'], ['North', 3, 0.4], ['South', 4, 0.6]])
    const page = () => e.ask('page.pageSetup')
    const field = (key) => e.kit.getByTestId(`sheet-page-setup-${key}`)
    const ok = async (window) => {
      await e.kit.getByTestId(`${window}-ok`).click()
      await gone(e, window)
    }
    // Each button asks for its own, with what the sheet has now; asking changes nothing.
    await press(e, 'pageLayout', 'Orientation', 'sheet-page-setup')
    assert.equal(await field('orientation').inputValue(), 'portrait')
    assert.equal(await field('paper').count(), 0)
    await field('orientation').selectOption('landscape')
    await ok('sheet-page-setup')
    await press(e, 'pageLayout', 'Margins', 'sheet-page-setup')
    assert.equal(await field('margins').inputValue(), 'normal')
    await field('margins').selectOption('own')
    await fill(e, 'sheet-page-setup', { top: '90' })
    await e.kit.getByTestId('sheet-page-setup-ok').click()
    assert.match(await why(e, 'sheet-page-setup'), /0 to 50/)
    await fill(e, 'sheet-page-setup', { top: '2.54' })
    await ok('sheet-page-setup')
    await press(e, 'pageLayout', 'Scale to Fit', 'sheet-page-setup')
    await field('fit').selectOption('columns')
    await ok('sheet-page-setup')
    let now = await page()
    assert.deepEqual([now.orientation, Math.round(now.margins.top), Math.round(now.margins.left), now.fitTo], ['landscape', 72, 50, { width: 1, height: 0 }])
    await press(e, 'pageLayout', 'Page Setup', 'sheet-page-setup')
    assert.deepEqual([await field('orientation').inputValue(), await field('paper').inputValue(), await field('margins').inputValue(), await field('fit').inputValue()], ['landscape', 'a4', 'own', 'columns'])
    await field('paper').selectOption('a3')
    await ok('sheet-page-setup')
    assert.deepEqual({ ...(await page()), paper: 'a4' }, now, 'the rest stays as it was')
    // The print area is the selection, and can be taken away.
    await choose(e, 'A1', 'B2')
    await press(e, 'pageLayout', 'Set Print Area', 'sheet-print-area')
    assert.equal(await e.kit.getByTestId('sheet-print-area-range').inputValue(), 'A1:B2')
    await ok('sheet-print-area')
    assert.equal((await page()).printArea, 'A1:B2')
    assert.match(await (await press(e, 'pageLayout', 'Set Print Area', 'sheet-print-area')).innerText(), /Only A1:B2 is printed/)
    await e.kit.getByTestId('sheet-print-area-clear').click()
    await gone(e, 'sheet-print-area')
    await e.until(async () => !(await page()).printArea, 30)
    assert.equal((await page()).printArea ?? null, null)
    await press(e, 'pageLayout', 'Print Titles', 'sheet-print-titles')
    await fill(e, 'sheet-print-titles', { rows: 'top' })
    await e.kit.getByTestId('sheet-print-titles-ok').click()
    assert.match(await why(e, 'sheet-print-titles'), /"top" cannot be used/)
    await fill(e, 'sheet-print-titles', { rows: '1' })
    await ok('sheet-print-titles')
    assert.deepEqual((await page()).titleRows, { first: 1, last: 1 })
    await e.click('B3')
    await press(e, 'pageLayout', 'Breaks', 'sheet-page-breaks')
    await ok('sheet-page-breaks')
    now = await page()
    assert.deepEqual([now.rowBreaks, now.columnBreaks], [[3], ['B']])
    assert.match(await (await press(e, 'pageLayout', 'Breaks', 'sheet-page-breaks')).innerText(), /before row 3, before column B/)
    assert.equal(await e.kit.getByTestId('sheet-page-breaks-breaks').inputValue(), 'remove')
    await ok('sheet-page-breaks')
    now = await page()
    assert.deepEqual([now.rowBreaks, now.columnBreaks], [[], []])
    await press(e, 'insert', 'Header & Footer', 'sheet-header-footer')
    await e.kit.getByTestId('sheet-header-footer-header').selectOption('own')
    await fill(e, 'sheet-header-footer', { headerText: 'For the board' })
    await e.kit.getByTestId('sheet-header-footer-footer').selectOption('pages')
    await ok('sheet-header-footer')
    now = await page()
    assert.deepEqual([now.header, now.footer], ['&CFor the board', '&C&P / &N'])
    await press(e, 'insert', 'Header & Footer', 'sheet-header-footer')
    assert.equal(await e.kit.getByTestId('sheet-header-footer-headerText').inputValue(), 'For the board')
    await e.page.keyboard.press('Escape')
    await gone(e, 'sheet-header-footer')
  }],
  // OK sends what the person changed and no more: a margin is shown in rounded centimetres, and a file may ask for 9999 pages.
  ['page-unchanged', async (e) => {
    await sheet(e, 'Kept', [['Region', 'Sales'], ['North', 3], ['South', 4]])
    await e.ask('page.pageSetup', { margins: { left: 54, top: 40 }, fitTo: { width: 1, height: 9999 }, header: 'Draft' })
    const page = () => e.ask('page.pageSetup')
    const was = await page()
    const ok = async (window) => {
      await e.kit.getByTestId(`${window}-ok`).click()
      await gone(e, window)
    }
    const changes = async () => (await e.ask('history.list')).undo.length
    const before = await changes()
    await press(e, 'pageLayout', 'Page Setup', 'sheet-page-setup')
    await ok('sheet-page-setup')
    await press(e, 'insert', 'Header & Footer', 'sheet-header-footer')
    await ok('sheet-header-footer')
    assert.deepEqual([await page(), await changes()], [was, before], 'nothing changed, nothing done')
    await press(e, 'pageLayout', 'Page Setup', 'sheet-page-setup')
    await e.kit.getByTestId('sheet-page-setup-orientation').selectOption('landscape')
    await ok('sheet-page-setup')
    assert.deepEqual(await page(), { ...was, orientation: 'landscape' })
    await press(e, 'pageLayout', 'Page Setup', 'sheet-page-setup')
    await fill(e, 'sheet-page-setup', { height: '40000' })
    await e.kit.getByTestId('sheet-page-setup-ok').click()
    assert.match(await why(e, 'sheet-page-setup'), /0 to 32767/)
    await e.page.keyboard.press('Escape')
    await gone(e, 'sheet-page-setup')
  }],
  // Cells that hold something are not written over without a question, and one column is split at a time.
  ['split-asks', async (e) => {
    await sheet(e, 'Visitors', [['Ann,Oslo', 555], ['Bo,Bergen', 556]])
    const values = () => Promise.all(['A1', 'B1', 'A2', 'B2'].map(e.value))
    const was = await values()
    await choose(e, 'A1', 'B2')
    await press(e, 'data', 'Text to Columns', 'sheet-text-to-columns')
    await e.kit.getByTestId('sheet-text-to-columns-ok').click()
    assert.match(await why(e, 'sheet-text-to-columns'), /one column/)
    await e.page.keyboard.press('Escape')
    await gone(e, 'sheet-text-to-columns')
    await choose(e, 'A1', 'A2')
    const split = async () => {
      await press(e, 'data', 'Text to Columns', 'sheet-text-to-columns')
      await e.kit.getByTestId('sheet-text-to-columns-ok').click()
      await gone(e, 'sheet-text-to-columns')
      const asks = e.kit.getByTestId('sheet-split-confirm')
      await asks.waitFor()
      assert.match(await asks.innerText(), /2/)
      return asks
    }
    await split()
    await e.page.keyboard.press('Escape')
    await gone(e, 'sheet-split-confirm')
    assert.deepEqual(await values(), was, 'not split')
    await split()
    await e.kit.getByTestId('sheet-split-confirm-ok').click()
    await gone(e, 'sheet-split-confirm')
    await e.until(async () => (await e.value('B2')) === 'Bergen', 30)
    assert.deepEqual(await values(), ['Ann', 'Oslo', 'Bo', 'Bergen'])
  }],
  ['data-asks', async (e) => {
    await sheet(e, 'Split', [['a;b'], ['c;d']])
    await choose(e, 'A1', 'A2')
    await press(e, 'data', 'Text to Columns', 'sheet-text-to-columns')
    assert.equal(await e.kit.getByTestId('sheet-text-to-columns-range').inputValue(), 'A1:A2')
    await e.kit.getByTestId('sheet-text-to-columns-by').selectOption('other')
    await fill(e, 'sheet-text-to-columns', { other: ';;' })
    await e.kit.getByTestId('sheet-text-to-columns-ok').click()
    assert.match(await why(e, 'sheet-text-to-columns'), /one character/)
    await e.kit.getByTestId('sheet-text-to-columns-by').selectOption('semicolon')
    await e.kit.getByTestId('sheet-text-to-columns-ok').click()
    await gone(e, 'sheet-text-to-columns')
    await e.until(async () => (await e.value('B2')) === 'd', 30)
    assert.deepEqual([await e.value('A1'), await e.value('B1'), await e.value('B2')], ['a', 'b', 'd'])
    // A file is chosen in the host's own window; its text goes on a sheet of its own, which is named.
    await e.page.evaluate(() => {
      window.devHost.files.set('Visits.csv', { bytes: new TextEncoder().encode('Day,Visits\nMonday,20\n').buffer, version: 1 })
      window.devHost.scriptHostPick(() => 'Visits.csv', () => null)
    })
    const sheets = async () => (await e.details()).workbook.sheets.map(({ name }) => name)
    const before = await sheets()
    await showTab(e, 'data')
    await button(e, 'From Text/CSV').click()
    await said(e, /The data are on the new sheet/)
    const made = (await sheets()).filter((name) => !before.includes(name))
    assert.equal(made.length, 1)
    assert.equal((await e.ask('cell.get', { cell: `${made[0]}!B2` })).value, 20)
    await button(e, 'From Text/CSV').click()
    await e.wait(500)
    assert.equal((await sheets()).length, before.length + 1, 'no file chosen, nothing read')
    await press(e, 'formulas', 'Calculation Options', 'sheet-calculation')
    assert.equal(await e.kit.getByTestId('sheet-calculation-mode').inputValue(), 'automatic')
    await e.kit.getByTestId('sheet-calculation-mode').selectOption('manual')
    await e.kit.getByTestId('sheet-calculation-ok').click()
    await gone(e, 'sheet-calculation')
    assert.equal((await e.ask('file.inspect')).calcMode.toLowerCase(), 'manual')
    await e.ask('formula.calculationOptions', { mode: 'automatic' })
  }],
  ['chart-asks', async (e) => {
    await sheet(e, 'Plotted', [['Region', 'May', 'June'], ['North', 3, 5], ['South', 4, 6]])
    await e.agent([{ command: 'chart.insert', params: { kind: 'column', range: 'A1:C3', at: 'E2' } }])
    const chart = async () => (await e.ask('file.inspect')).sheets.find((one) => one.name === 'Plotted').charts[0]
    await e.click('F5')
    await e.kit.getByTestId('ribbon-tab-chartDesign').waitFor()
    await press(e, 'chartDesign', 'Select Data', 'sheet-chart-cells')
    assert.equal(await e.kit.getByTestId('sheet-chart-cells-range').inputValue(), 'Plotted!A1:C3')
    await fill(e, 'sheet-chart-cells', { range: 'A1:B3' })
    await e.kit.getByTestId('sheet-chart-cells-ok').click()
    await gone(e, 'sheet-chart-cells')
    await e.until(async () => (await chart()).values.length === 1, 30)
    assert.equal((await chart()).values.length, 1, 'the chart shows one series')
    await press(e, 'chartDesign', 'Change Colors', 'sheet-chart-colours')
    await e.kit.getByTestId('sheet-chart-colours-palette').selectOption('accent3')
    await e.kit.getByTestId('sheet-chart-colours-ok').click()
    await gone(e, 'sheet-chart-colours')
    await press(e, 'chartDesign', 'Move Chart', 'sheet-chart-move')
    assert.equal(await e.kit.getByTestId('sheet-chart-move-at').inputValue(), 'E2')
    await fill(e, 'sheet-chart-move', { at: 'D8' })
    await e.kit.getByTestId('sheet-chart-move-ok').click()
    await gone(e, 'sheet-chart-move')
    await e.until(async () => (await chart()).at === 'D8', 30)
    assert.equal((await chart()).at, 'D8')
  }],
  // Select Data as it opens, confirmed, leaves the chart as it is; a longer range keeps its direction and its looks.
  ['select-data', async (e) => {
    await sheet(e, 'Chosen', [['Region', 'May', 'June', 'July'], ['North', 3, 5, 7], ['South', 4, 6, 8], ['East', 5, 7, 9]])
    await e.agent([
      { command: 'chart.insert', params: { kind: 'column', range: 'A1:D3', at: 'F2' } },
      { command: 'chart.switchRowColumn', params: {} },
      { command: 'chart.formatSelection', params: { series: 1, color: { rgb: '#C0392B' } } },
    ])
    await e.click('G5')
    await e.kit.getByTestId('ribbon-tab-chartDesign').waitFor()
    const { chart: id } = await e.details()
    const series = async () => (await e.ask('drawing.describe', { ids: [Number(/\d+$/.exec(id)[0])] })).objects[0].chart.series
    const cells = async () => (await e.ask('file.inspect')).sheets.find((one) => one.name === 'Chosen').charts[0]
    const steps = async () => (await e.ask('history.list')).undo.length
    const was = [await series(), await steps()]
    await press(e, 'chartDesign', 'Select Data', 'sheet-chart-cells')
    assert.equal(await e.kit.getByTestId('sheet-chart-cells-range').inputValue(), 'Chosen!A1:D3')
    await e.kit.getByTestId('sheet-chart-cells-ok').click()
    await gone(e, 'sheet-chart-cells')
    assert.deepEqual([await series(), await steps()], was, 'nothing changed, nothing done')
    await press(e, 'chartDesign', 'Select Data', 'sheet-chart-cells')
    await fill(e, 'sheet-chart-cells', { range: '$A$1:$D$4' })
    await e.kit.getByTestId('sheet-chart-cells-ok').click()
    await gone(e, 'sheet-chart-cells')
    await e.until(async () => (await cells()).series === 3, 30)
    assert.deepEqual([(await cells()).source, (await cells()).byRows, (await cells()).series], ['Chosen!A1:D4', true, 3])
    assert.deepEqual((await series())[1].color, was[0][1].color, 'the second row has its colour')
  }],
  ['one-series', async (e) => {
    await sheet(e, 'Shares', [['Region', 'May', 'June'], ['North', 3, 5], ['South', 4, 6]])
    await e.agent([{ command: 'chart.insert', params: { kind: 'column', range: 'A1:C3', at: 'E2' } }])
    const chart = async () => (await e.ask('file.inspect')).sheets.find((one) => one.name === 'Shares').charts[0]
    const toPie = async (kind, when) => {
      const shown = await e.until(() => e.kit.getByTestId('ribbon-tab-chartDesign').isVisible(), 50)
      const { chart: held, active, selection } = await e.details()
      assert(shown, `${when}, the chart is selected: ${JSON.stringify({ held, active, selection })}, the keyboard on ${await e.active()}, notices ${await e.kit.locator('.kui-toast').allInnerTexts()}`)
      await showTab(e, 'chartDesign')
      await e.kit.getByTestId('sheet-chart-type').click()
      await e.kit.getByTestId(`sheet-chart-type-${kind}`).click()
    }
    await e.click('F5')
    await e.kit.getByTestId('ribbon-tab-chartDesign').waitFor()
    await toPie('pie', 'once it is clicked')
    const asks = e.kit.getByTestId('sheet-chart-series')
    await asks.waitFor()
    assert.match(await asks.innerText(), /has 2\. The others leave the chart; Undo brings them back/)
    await e.page.keyboard.press('Escape')
    await gone(e, 'sheet-chart-series')
    assert.equal((await chart()).values.length, 2, 'nothing has changed')
    await toPie('pie', 'after Escape closed the window')
    await asks.waitFor()
    await e.kit.getByTestId('sheet-chart-series-series').selectOption({ label: 'June' })
    await e.kit.getByTestId('sheet-chart-series-ok').click()
    await gone(e, 'sheet-chart-series')
    await e.until(async () => (await chart()).values.length === 1, 30)
    assert.match((await chart()).values[0].ref, /\$?C\$?2:\$?C\$?3$/, 'the series chosen')
    // With one series left there is nothing to ask.
    await toPie('doughnut', 'after the window did its work')
    await e.until(async () => /doughnut/i.test((await chart()).kind), 30)
    assert.equal(await asks.count(), 0)
    await e.ask('edit.undo', { scope: 'person' })
    await e.ask('edit.undo', { scope: 'person' })
    assert.equal((await chart()).values.length, 2, 'both are back')
  }],
  // A window's keys are the window's, wherever the keyboard is: also before the window has it, for a frame (long on a
  // machine at work), on its buttons, and once the focus is lost. None lets go of the chart or changes a cell.
  ['window-keys', async (e) => {
    await sheet(e, 'Behind', [['Region', 'May'], ['North', 3], ['South', 4]])
    await e.agent([{ command: 'chart.insert', params: { kind: 'column', range: 'A1:B3', at: 'D2' } }])
    const state = async () => {
      const { chart, active, selection } = await e.details()
      const { charts } = (await e.ask('file.inspect')).sheets.find((one) => one.name === 'Behind')
      return { chart, active, selection, charts: charts.length, values: [await e.value('B2'), await e.value('B3')] }
    }
    /** Holds the page's frames, as a machine at work does, or gives those held free. */
    const hold = (held) =>
      e.frame().evaluate((on) => {
        window.__frame ??= window.requestAnimationFrame.bind(window)
        window.__waiting ??= []
        window.requestAnimationFrame = on ? (draw) => window.__waiting.push(draw) : window.__frame
        if (!on) for (const draw of window.__waiting.splice(0)) window.__frame(draw)
      }, held)
    const blur = () => e.frame().evaluate(() => document.activeElement?.blur())
    const check = async (tab, name, window) => {
      const before = await state()
      const shown = e.kit.getByTestId(window)
      const open = () => shown.isVisible().catch(() => false)
      for (const [place, key, closes] of [
        ['at once', 'Escape', true],
        ['at once', 'Delete', false],
        ['at once', 'ArrowDown', false],
        ['lost at once', 'Escape', true],
        ['lost at once', 'Delete', false],
        ['lost', 'Delete', false],
        ['lost', 'Escape', true],
        ['its button', 'Delete', false],
        ['its button', 'ArrowDown', false],
        ['its button', 'Escape', true],
      ]) {
        await showTab(e, tab)
        const early = place.endsWith('at once')
        if (early) await hold(true)
        await button(e, name).click()
        await shown.waitFor()
        if (place.startsWith('lost')) await blur()
        if (place === 'its button') await e.kit.getByTestId(`${window}-ok`).focus()
        const holder = await e.active()
        if (early) assert.equal(await shown.evaluate((element) => element.contains(document.activeElement)), false, `the window has no keyboard yet (${holder})`)
        await e.page.keyboard.press(key)
        if (closes) await e.until(async () => !(await open()), 30)
        else await e.wait(300)
        const now = { ...(await state()), open: await open() }
        if (early) await hold(false)
        assert.deepEqual(now, { ...before, open: !closes }, `${name}: ${key} with the keyboard on ${holder} (${place}): ${JSON.stringify(now)}`)
        if (!closes) {
          await e.kit.getByTestId(`${window}-cancel`).click()
          await gone(e, window)
        }
        await e.wait(50)
      }
    }
    await e.click('B2')
    await check('formulas', 'Define Name', 'sheet-define-name')
    await e.click('E5')
    await e.kit.getByTestId('ribbon-tab-chartDesign').waitFor()
    await check('chartDesign', 'Select Data', 'sheet-chart-cells')
    // Enter is its OK.
    await showTab(e, 'chartDesign')
    await hold(true)
    const before = await state()
    await button(e, 'Select Data').click()
    await e.kit.getByTestId('sheet-chart-cells').waitFor()
    await e.page.keyboard.press('Enter')
    await gone(e, 'sheet-chart-cells')
    await hold(false)
    assert.deepEqual(await state(), before, 'the cells it shows are no change')
  }],
  ['quiet-work', async (e) => {
    await sheet(e, 'Rows', [['Name', 'Count'], ['North', 3], ['South', 4], ['South', 4]])
    const click = async (tab, name) => {
      await showTab(e, tab)
      await button(e, name).click()
    }
    await choose(e, 'A1', 'B4')
    await click('data', 'Remove Duplicates')
    await said(e, /Repeated rows deleted: 1\./)
    await click('data', 'Remove Duplicates')
    await said(e, /No row repeats another/)
    await click('data', 'Refresh All')
    // (Another segment may have made one.)
    await said(e, /no PivotTables|PivotTables refreshed: \d/)
    for (const name of ['Clear', 'Reapply']) {
      await click('data', name)
      await said(e, /No filter hides rows/)
    }
    await choose(e, 'A1', 'B3')
    await click('formulas', 'Create from Selection')
    await said(e, /Names made: \d/)
    await click('formulas', 'Create from Selection')
    await said(e, /are there already/)
    for (const [name, on, off] of [['Print Gridlines', /prints with gridlines/, /prints without gridlines/], ['Print Headings', /prints with its row numbers/, /prints without row numbers/]]) {
      await click('pageLayout', name)
      await said(e, on)
      await click('pageLayout', name)
      await said(e, off)
    }
    await click('review', 'Convert to Comments')
    await said(e, /no notes/)
    await click('review', 'Show/Hide Note')
    await said(e, /has no note/)
    await e.agent([{ command: 'comment.addNote', params: { cell: 'Rows!B2', body: 'Counted by hand' } }])
    await click('review', 'Convert to Comments')
    await said(e, /are comments now: 1\./)
  }],
  // What changes nothing on the sheet says what it did, and what had nothing to do is no step to undo.
  ['review-says', async (e) => {
    await sheet(e, 'Guarded', [['Name', 'Count'], ['North', 3]])
    await e.click('A2')
    const steps = async () => (await e.ask('history.list')).undo.length
    const before = await steps()
    const click = async (name, words, more) => {
      await showTab(e, 'review')
      await button(e, name).click()
      await said(e, words)
      assert.equal((await steps()) - before, more, name)
    }
    await click('Delete Comment', /no comments or notes/, 0)
    await click('Unprotect Sheet', /Guarded is not protected/, 0)
    await click('Protect Sheet', /Guarded is protected now/, 1)
    await click('Unprotect Sheet', /Guarded is no longer protected/, 2)
    await click('Protect Workbook', /The workbook is protected now/, 3)
    await click('Protect Workbook', /The workbook is no longer protected/, 4)
    await e.agent([{ command: 'comment.add', params: { cell: 'Guarded!A2', body: 'Counted twice' } }])
    await showTab(e, 'review')
    await button(e, 'Delete Comment').click()
    await e.until(async () => (await e.ask('comment.list')).length === 0, 30)
    assert.deepEqual(await e.kit.locator('.kui-toast').allInnerTexts().then((all) => all.filter((text) => /no comments/.test(text))), [])
  }],
  // Protecting a sheet once more would take its password and what is allowed on it away.
  ['protected-already', async (e) => {
    await sheet(e, 'Locked', [['Name', 'Count'], ['North', 3]])
    await e.agent([{ command: 'sheet.protect', params: { password: 'open', sort: true } }])
    await e.until(async () => (await e.details()).tabs.find((tab) => tab.name === 'Locked').protected, 30)
    const steps = async () => (await e.ask('history.list')).undo.length
    const before = await steps()
    await showTab(e, 'review')
    await button(e, 'Protect Sheet').click()
    await said(e, /Locked is protected already/)
    assert.equal(await steps(), before, 'nothing was done')
    await assert.rejects(e.ask('sheet.unprotect'), /password/, 'its password is still asked for')
    await e.ask('sheet.unprotect', { password: 'open' })
    // Protect Workbook names all that is refused.
    await button(e, 'Protect Workbook').click()
    await said(e, /no sheet can be added, deleted, renamed, moved, hidden or shown/)
    await button(e, 'Protect Workbook').click()
    await said(e, /The workbook is no longer protected/)
  }],
  // Data Validation as it opens, confirmed, leaves the cells' rule as it is; given to other cells, it is theirs too.
  ['rule-unchanged', async (e) => {
    await sheet(e, 'Ruled', [['Count'], [3], [4], [5], [6]])
    await e.agent([{ command: 'data.validation', params: { range: 'A2:A4', kind: 'whole', operator: 'between', value: 1, secondValue: 10, errorTitle: 'Count' } }])
    const steps = async () => (await e.ask('history.list')).undo.length
    const before = await steps()
    const confirm = async (what) => {
      await showTab(e, 'data')
      await button(e, 'Data Validation').click()
      await e.kit.getByTestId('sheet-validation-dialog').waitFor()
      if (what) await e.kit.getByTestId('sheet-validation-type').selectOption(what)
      if (what) await e.kit.getByTestId('sheet-validation-source').fill('3,4,5')
      await e.kit.getByTestId('sheet-validation-ok').click()
      await gone(e, 'sheet-validation-dialog')
      await e.wait(300)
    }
    const rule = async () => (await e.details()).validation.rule
    await e.click('A3')
    const was = await rule()
    await confirm()
    assert.deepEqual([await rule(), await steps()], [was, before], 'one cell of it')
    await choose(e, 'A2', 'A4')
    await confirm()
    assert.deepEqual([await rule(), await steps()], [was, before], 'all its cells')
    await choose(e, 'A4', 'A5')
    await confirm()
    assert.equal(await steps(), before + 1, 'A5 had none')
    await e.click('A5')
    assert.equal((await rule()).kind, 'whole')
    await confirm('list')
    assert.deepEqual([(await rule()).kind, await steps()], ['list', before + 2], 'another rule')
  }],
  // The windows of a filter's list save the workbook as every other window does.
  ['filter-save', async (e) => {
    await sheet(e, 'Sifted', [['Region', 'Count'], ['East', 1], ['West', 2]])
    await e.agent([{ command: 'data.filter', params: { range: 'A1:B3' } }])
    const saves = () => e.page.evaluate(() => [...window.devHost.files.values()].reduce((all, { version }) => all + version, 0))
    const at = await e.cellPoint('B1', { fx: 1, fy: 1 })
    for (const [row, window] of [['filterGreater', 'sheet-filter-custom'], ['top', 'sheet-filter-top']]) {
      await e.agent([{ command: 'cell.set', params: { cell: 'Sifted!D1', input: row } }])
      await e.page.mouse.click(at.x - 9, at.y - 8)
      await e.kit.getByTestId('sheet-filter-conditions').click()
      await e.kit.getByTestId(`sheet-filter-cond-${row}`).click()
      await e.kit.getByTestId(window).waitFor()
      const before = await saves()
      await e.page.keyboard.press('ControlOrMeta+s')
      await e.until(async () => (await saves()) > before, 30)
      assert((await saves()) > before, `${window}: saved`)
      assert(await e.kit.getByTestId(window).isVisible(), `${window} stays open`)
      await e.page.keyboard.press('Escape')
      await gone(e, window)
      await e.page.keyboard.press('Escape')
      await e.until(async () => (await e.kit.getByTestId('sheet-filter-menu').count()) === 0, 20)
    }
  }],
  ['off-the-ribbon', async (e) => {
    for (const [tab, names] of [['formulas', ['Watch Window', 'Remove Arrows']], ['review', ['Thesaurus']], ['data', ['Queries & Connections']], ['view', ['Hide', 'Unhide…']]]) {
      await showTab(e, tab)
      assert((await body(e).getByRole('button').count()) > 3)
      for (const name of names) assert.equal(await body(e).getByRole('button').filter({ hasText: name.replace('…', '') }).count(), 0, `${name} is not on ${tab}`)
    }
    // An agent still has them.
    assert(Array.isArray(await e.ask('formula.watchWindow')))
  }],
  ['not-drawn', async (e) => {
    for (const [tab, names] of [['review', ['Spelling']], ['pageLayout', ['Background']], ['view', ['Normal', 'Page Layout', 'Page Break Preview', 'New Window', 'Switch Windows', 'Arrange All']]]) {
      await showTab(e, tab)
      assert((await body(e).getByRole('button').count()) > 3)
      for (const name of names) assert.equal(await button(e, name).count(), 0, `${name} is not on ${tab}`)
    }
    await e.click('A1')
    await e.page.keyboard.press(process.platform === 'darwin' ? 'Meta+Shift+P' : 'Control+Shift+P')
    await e.until(() => e.kit.getByTestId('sheet-palette-field').isVisible(), 30)
    const field = e.kit.getByTestId('sheet-palette-field')
    const offers = async (word) => {
      await field.fill(word)
      await e.wait(300)
      return e.kit.getByTestId('sheet-palette-item').allInnerTexts()
    }
    assert((await offers('Freeze')).length > 0, 'the palette offers what the editor shows')
    for (const word of ['Page Break Preview', 'New Window', 'Spelling']) assert(!(await offers(word)).some((text) => text.includes(word)), `${word} is not in the palette`)
    await e.page.keyboard.press('Escape')
    await e.page.keyboard.press('Escape')
    // An agent still has them.
    assert(Array.isArray((await e.ask('view.switchWindows')).windows ?? (await e.ask('view.switchWindows'))))
  }],
  // A text file's fields are shown as they are written there, also those of a file saved in an older encoding.
  ['csv-fields', async (e) => {
    await e.page.evaluate(() => {
      const bytes = Uint8Array.from('Day,At,Share,Account,Part,Place\n2026-03-04,10:30,12%,00123,1-2,Caf\u00e9\n', (letter) => letter.charCodeAt(0))
      window.devHost.files.set('Fields.csv', { bytes: bytes.buffer, version: 1 })
      window.devHost.scriptHostPick(() => 'Fields.csv')
    })
    const sheets = async () => (await e.details()).workbook.sheets.map(({ name }) => name)
    const before = await sheets()
    await showTab(e, 'data')
    await button(e, 'From Text/CSV').click()
    await said(e, /The data are on the new sheet/)
    const made = (await sheets()).find((name) => !before.includes(name))
    const shown = await Promise.all([...'ABCDEF'].map(async (column) => (await e.ask('cell.get', { cell: `${made}!${column}2` })).text))
    assert.deepEqual(shown, ['2026-03-04', '10:30', '12%', '00123', '1-2', 'Caf\u00e9'])
  }],
  // Clear and Reapply work on every filter of the sheet, wherever the cell is, and say so when no row changes.
  ['filters', async (e) => {
    await sheet(e, 'Filters', [['Region', 'Count', '', 'Region'], ['East', 1, '', 'East'], ['West', 2], ['East', 3], ['North', 4]])
    const hidden = async () => (await e.ask('file.inspect')).sheets.find((one) => one.name === 'Filters').hiddenRows
    const click = async (name) => {
      await showTab(e, 'data')
      await button(e, name).click()
    }
    const shows = async (rows) => {
      await e.until(async () => String(await hidden()) === String(rows), 30)
      assert.deepEqual(await hidden(), rows)
      await e.wait(200)
      assert.deepEqual(await e.kit.locator('.kui-toast').allInnerTexts(), [], 'rows that changed need no words')
    }
    // An Advanced Filter in place has no buttons, and its conditions are in cells.
    await e.agent([{ command: 'data.advancedFilter', params: { range: 'Filters!A1:B5', criteria: 'Filters!D1:D2' } }])
    await shows([3, 5])
    await e.click('B2')
    await click('Clear')
    await shows([])
    // A table's filter, from a cell beside it.
    await e.agent([
      { command: 'table.insert', params: { range: 'Filters!A1:B5' } },
      { command: 'data.filterBy', params: { cell: 'Filters!A1', column: 'A', values: ['East'] } },
      { command: 'cell.set', params: { cell: 'Filters!A4', input: 'South' } },
    ])
    await shows([3, 5])
    await e.click('F2')
    await click('Reapply')
    await shows([3, 4, 5])
    await click('Reapply')
    await said(e, /same rows show as before/)
    await click('Clear')
    await said(e, /No row came back.*select one of its cells first/)
    await e.click('B2')
    await click('Clear')
    await shows([])
  }],
  // The grid is drawn from left to right: nothing offers the other way.
  ['right-to-left', async (e) => {
    const name = 'Sheet Right-to-Left'
    await showTab(e, 'pageLayout')
    assert.equal(await button(e, 'Print Headings').count(), 1)
    assert.equal(await button(e, name).count(), 0, 'no button')
    await e.click('A1')
    await e.page.keyboard.press(process.platform === 'darwin' ? 'Meta+Shift+P' : 'Control+Shift+P')
    await e.until(() => e.kit.getByTestId('sheet-palette-field').isVisible(), 30)
    const offers = async (word) => {
      await e.kit.getByTestId('sheet-palette-field').fill(word)
      await e.wait(300)
      return e.kit.getByTestId('sheet-palette-item').allInnerTexts()
    }
    assert((await offers('Print Headings')).length > 0, 'the palette offers its neighbour')
    assert(!(await offers('Right-to-Left')).some((text) => text.includes(name)), 'not in the palette')
    await e.page.keyboard.press('Escape')
    await e.page.keyboard.press('Escape')
    // An agent still has it, and the sheet keeps what it says: the second call turns it back.
    assert.deepEqual([await e.ask('view.rightToLeft'), await e.ask('view.rightToLeft')], [{ rightToLeft: true }, { rightToLeft: false }])
  }],
]

// Wide enough for every group of every tab to be drawn in full.
await segments('ribbon-answers', list, (which) => open({ which, width: 2200 }))
